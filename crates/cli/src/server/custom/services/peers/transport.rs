use super::*;
use std::net::SocketAddr;
use tokio::task::JoinSet;
use tokio::time::MissedTickBehavior;

struct Meter {
    log: Log,
    port: u16,
}
impl Drop for Meter {
    fn drop(&mut self) {
        let mut l = self.log.lock().unwrap();
        l.active -= 1;
        l.note(self.port, "closed", 0)
    }
}
async fn connection(mut stream: TcpStream, port: u16, p: Arc<Profile>, log: Log) -> Result<()> {
    let mut prefix = [0u8; TICKET];
    timeout(p.idle(), stream.read_exact(&mut prefix))
        .await
        .map_err(|_| WAIT)?
        .map_err(|_| BAD)?;
    if !log.live() || !log.lock().unwrap().claim(port, &prefix) {
        return Err(DENY);
    }
    let _meter = Meter {
        log: log.clone(),
        port,
    };
    let mut chunk = [0u8; MAX];
    let mut buf = Vec::new();
    let mut sequence = 0;
    loop {
        let n = timeout(p.idle(), stream.read(&mut chunk))
            .await
            .map_err(|_| WAIT)?
            .map_err(|_| BAD)?;
        if n == 0 {
            if !buf.is_empty() {
                return Err(BAD);
            }
            log.lock().unwrap().note(port, "half_close", 0);
            return Ok(());
        }
        buf.extend(&chunk[..n]);
        while let Some(frame) = p.take(&mut buf)? {
            if !log.live() {
                return Err(DENY);
            }
            sequence += 1;
            let response = p.reply(&frame, sequence)?;
            timeout(p.idle(), stream.write_all(&response))
                .await
                .map_err(|_| WAIT)?
                .map_err(|_| BAD)?;
            log.lock().unwrap().note(port, "frame", frame.len());
            if sequence >= 1024 {
                return Ok(());
            }
        }
        if !buf.is_empty() {
            log.lock().unwrap().note(port, "partial", buf.len())
        }
    }
}
pub(super) async fn tcp(
    listener: TcpListener,
    profile: Arc<Profile>,
    log: Log,
    mut done: tokio::sync::oneshot::Receiver<()>,
) {
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
         biased;
         _=&mut done=>break,
         Some(_)=clients.join_next()=>{},
         result=listener.accept()=>{
          let Ok((stream,addr))=result else{break};
          let port=addr.port();
          if addr.ip()!=LOCAL || clients.len()>=profile.capacity{log.lock().unwrap().note(port,"refused",0);continue}
          let (p,ledger)=(profile.clone(),log.clone());
          clients.spawn(async move{
           if let Err(e)=connection(stream,port,p,ledger.clone()).await{
            ledger.lock().unwrap().note(port,match e{WAIT=>"timeout",DENY=>"refused",_=>"invalid"},0)
           }
          });
         }
        }
    }
    clients.shutdown().await
}
struct Sender {
    ticket: [u8; TICKET],
    last: Instant,
    sequence: u32,
    held: Option<Vec<u8>>,
}
fn expire(slots: &mut BTreeMap<SocketAddr, Sender>, log: &Log, p: &Profile) {
    slots.retain(|addr, s| {
        let keep = s.last.elapsed() < p.idle() && s.sequence < 1024;
        if !keep {
            let mut l = log.lock().unwrap();
            l.active -= 1;
            l.note(addr.port(), "timeout", 0)
        }
        keep
    })
}
pub(super) async fn udp(
    socket: UdpSocket,
    p: Arc<Profile>,
    log: Log,
    mut done: tokio::sync::oneshot::Receiver<()>,
) {
    let mut slots = BTreeMap::new();
    let mut buf = [0u8; MAX + TICKET + 1];
    let mut timer = tokio::time::interval(Duration::from_millis(50));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        let (len, addr) = tokio::select! {
         biased;
         _=&mut done=>break,
         _=timer.tick()=>{expire(&mut slots,&log,&p);continue},
         result=socket.recv_from(&mut buf)=>match result{Ok(pair)=>pair,Err(_)=>break}
        };
        if !log.live() {
            break;
        }
        let port = addr.port();
        if addr.ip() != LOCAL || !(TICKET..=TICKET + MAX).contains(&len) {
            log.lock().unwrap().note(port, "invalid", len);
            continue;
        }
        expire(&mut slots, &log, &p);
        let ticket = *buf.first_chunk::<TICKET>().unwrap();
        if !slots.contains_key(&addr) {
            if slots.len() >= p.capacity || !log.lock().unwrap().claim(port, &ticket) {
                log.lock().unwrap().note(port, "refused", 0);
                continue;
            }
            slots.insert(
                addr,
                Sender {
                    ticket,
                    last: Instant::now(),
                    sequence: 0,
                    held: None,
                },
            );
        }
        let sender = slots.get_mut(&addr).unwrap();
        if sender.ticket != ticket {
            log.lock().unwrap().note(port, "refused", 0);
            continue;
        }
        let bytes = &buf[TICKET..len];
        let Ok(data) = p.reply(bytes, sender.sequence + 1) else {
            log.lock().unwrap().note(port, "invalid", bytes.len());
            continue;
        };
        sender.last = Instant::now();
        sender.sequence += 1;
        if p.lose_every != 0 && sender.sequence.is_multiple_of(p.lose_every) {
            log.lock().unwrap().note(port, "loss", bytes.len());
            continue;
        }
        if p.reverse_pairs && sender.held.is_none() {
            sender.held = Some(data);
            log.lock().unwrap().note(port, "held", bytes.len());
            continue;
        }
        // Each retained reply belongs only to this endpoint and consumes its original packet budget.
        for (kind, msg) in [("frame", Some(data)), ("reordered", sender.held.take())] {
            if let Some(v) = msg {
                let sent = matches!(timeout(p.idle(), socket.send_to(&v, addr)).await, Ok(Ok(_)));
                log.lock()
                    .unwrap()
                    .note(port, if sent { kind } else { "loss" }, v.len());
            }
        }
    }
}
