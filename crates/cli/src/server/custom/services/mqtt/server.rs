use super::*;
use tokio::{sync::mpsc, task::JoinSet};
use wire::{Login, read, write};

pub(super) async fn listen(
    listener: TcpListener,
    shared: Shared,
    mut done: tokio::sync::oneshot::Receiver<()>,
) {
    let mut clients = JoinSet::new();
    let mut epoch = 0u64;
    loop {
        tokio::select! {
            biased;
            _=&mut done=>break,
            Some(_)=clients.join_next()=>{},
            accepted=listener.accept()=>{
                let Ok((stream,remote))=accepted else {break};
                if !remote.ip().is_loopback()||clients.len()>=24{continue}
                epoch+=1;
                let s=shared.clone();
                clients.spawn(async move {let _=connect(stream,s,epoch).await;});
            }
        }
    }
    clients.shutdown().await;
}
fn grant(
    s: &Shared,
    user: &Login,
    tx: mpsc::Sender<book::Out>,
    epoch: u64,
) -> Result<(bool, VecDeque<book::Out>)> {
    let rule = s.profile.rule(&user.tenant, &user.device)?;
    if user
        .will
        .as_ref()
        .is_some_and(|m| !rule.permits(&m.topic, true))
    {
        return Err(DENY);
    }
    s.ledger
        .lock()
        .unwrap()
        .get_mut(&user.tenant)
        .ok_or(DENY)?
        .login(user, tx, epoch, s.profile.ttl())
}
async fn connect(mut tcp: TcpStream, s: Shared, epoch: u64) -> Result<()> {
    let (tag, buf) = timeout(Duration::from_secs(3), read(&mut tcp))
        .await
        .map_err(|_| OFF)??;
    if tag != 0x10 || !s.live() {
        return Err(BAD);
    }
    let (tx, mut rx) = mpsc::channel(16);
    let (user, resumed, mut replay) = match Login::decode(&buf).and_then(|login| {
        let (resumed, replay) = grant(&s, &login, tx, epoch)?;
        Ok((login, resumed, replay))
    }) {
        Ok(value) => value,
        Err(e) => {
            let code = match e {
                VERSION => 1,
                DENY => 5,
                _ => 2,
            };
            write(&mut tcp, 0x20, &[0, code]).await?;
            return Err(e);
        }
    };
    let rule = s.profile.rule(&user.tenant, &user.device)?;
    let tenant = || s.ledger.lock().unwrap();
    let live = || s.live() && tenant()[&user.tenant].current(&user.device, epoch);
    let sending = |pid| {
        tenant()
            .get_mut(&user.tenant)
            .ok_or(OFF)?
            .sending(&user.device, epoch, pid)
    };
    let exchange = async {
        tcp.set_nodelay(true).map_err(|_| OFF)?;
        write(&mut tcp, 0x20, &[u8::from(resumed), 0]).await?;
        let (mut reader, mut writer) = tcp.into_split();
        while let Some((pid, msg)) = replay.pop_front() {
            if !live() {
                return Err(OFF);
            }
            msg.send(&mut writer, pid, sending(pid)?).await?;
        }
        loop {
            // Keep the same partial read while servicing the outbound queue.
            let packet = timeout(user.idle, read(&mut reader));
            tokio::pin!(packet);
            let (tag, data) = loop {
                tokio::select! {
                    response=&mut packet=>break response.map_err(|_|OFF)??,
                    outbound=rx.recv()=>{
                        let (pid,msg)=outbound.ok_or(OFF)?;
                        if !live(){return Err(OFF)}
                        msg.send(&mut writer,pid,sending(pid)?).await?;
                    }
                }
            };
            if !live() {
                return Err(OFF);
            }
            if tag == 0xe0 && data.is_empty() {
                return Ok(());
            }
            let response = tenant()
                .get_mut(&user.tenant)
                .ok_or(OFF)?
                .apply(rule, epoch, tag, &data)?;
            if let Some((tag, bytes)) = response {
                write(&mut writer, tag, &bytes).await?
            }
        }
    }
    .await;
    let mut all = tenant();
    let channel = all.get_mut(&user.tenant).ok_or(OFF)?;
    channel.depart(&user.device, epoch, exchange.is_ok(), s.profile.ttl());
    exchange
}
