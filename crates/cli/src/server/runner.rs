use super::{
    State,
    auth::{Channel, Options, Scope, random_id},
    routes::{Reply, error, json_reply},
};
use mock_core::{Diagnostic, Format, Result, decode, pack::Pack, rules::Scenario, runner};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::task::{JoinHandle, JoinSet};

#[derive(Default)]
pub(super) struct Desk {
    revision: u64,
    last: Option<Value>,
    active: Option<Arc<AtomicBool>>,
    child: Option<JoinHandle<()>>,
}
impl Desk {
    fn reset(&mut self) {
        if let Some(stop) = self.active.take() {
            stop.store(true, Ordering::Release)
        }
        if let Some(child) = self.child.take() {
            child.abort()
        }
        self.last = None;
        self.revision += 1;
    }
    fn view(&self) -> Value {
        json!({"revision":self.revision,"running":self.active.is_some(),
          "serving":self.child.as_ref().is_some_and(|h|!h.is_finished()),"report":self.last})
    }
}
async fn spawn_child(listener: tokio::net::TcpListener, state: Arc<State>, host: String) {
    let mut clients = JoinSet::new();
    let deadline = tokio::time::sleep(std::time::Duration::from_secs(120));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _=&mut deadline=>break,
            Some(_)=clients.join_next(),if !clients.is_empty()=>{},
            accepted=listener.accept(),if clients.len()<8=>{
                let Ok((stream,addr))=accepted else{break};
                if addr.ip().is_loopback(){clients.spawn(super::connection(stream,state.clone(),Channel::Data,host.clone()));}
            }
        }
    }
}
fn open(desk: &mut Desk, pack: Value) -> Result<Value> {
    let pack = Pack::load(pack)?;
    if desk.child.as_ref().is_some_and(|h| !h.is_finished()) {
        return Err(Diagnostic("runner_busy"));
    }
    let scene = Scenario::compile(pack.rules()?.clone())?;
    let (state, _) = super::initialize(
        &super::Config::default(),
        random_id("ephemeral-")?,
        super::scenario::Active::new(Some(scene)),
        super::catalog::Registry::load(None)?,
        super::clock::Clock::default(),
    )?;
    let (key, _) = state.keys.lock().unwrap().issue(
        Options {
            provider: None,
            label: Some("ephemeral".into()),
            models: None,
            pin_catalog: false,
            ttl_seconds: 120,
            scopes: Some([Scope::Models, Scope::Generate].into()),
        },
        None,
    )?;
    let bad = Diagnostic("bind_failed");
    let socket =
        std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(|_| bad)?;
    socket.set_nonblocking(true).map_err(|_| bad)?;
    let host = socket.local_addr().map_err(|_| bad)?.to_string();
    let url = format!("http://{host}");
    let _ = state.endpoint.set(url.clone());
    let listener = tokio::net::TcpListener::from_std(socket).map_err(|_| bad)?;
    desk.child = Some(tokio::spawn(spawn_child(listener, state, host)));
    desk.revision += 1;
    Ok(json!({"revision":desk.revision,"test":key,"data":url,"ttl_seconds":120}))
}

pub(super) async fn handle(s: &Arc<State>, method: &str, bytes: &[u8]) -> Reply {
    let fail = |d: Diagnostic| error(if d.0 == "runner_busy" { 409 } else { 400 }, d.0);
    if method == "GET" {
        return json_reply(200, s.runner.lock().unwrap().view());
    }
    let Ok(Value::Object(mut body)) = decode(bytes, Format::Json) else {
        return error(400, "runner_request");
    };
    let command = body.remove("command").unwrap_or_default();
    let expected = body.remove("expected").and_then(|x| x.as_u64());
    let pack = body.remove("pack").unwrap_or_default();
    let suite = body.remove("suite").unwrap_or_default();
    if !body.is_empty() {
        return error(400, "runner_request");
    }
    let running = command["action"] == "run";
    let flag = Arc::new(AtomicBool::new(false));
    {
        let mut desk = s.runner.lock().unwrap();
        let valid = expected == Some(desk.revision);
        match command["action"].as_str() {
            Some("open" | "reset" | "cancel" | "run") if !valid => {
                return error(409, "runner_revision");
            }
            Some("open") => return open(&mut desk, pack).map_or_else(fail, |v| json_reply(200, v)),
            Some("reset") => {
                desk.reset();
                return json_reply(200, desk.view());
            }
            Some("cancel") => {
                if let Some(stop) = &desk.active {
                    stop.store(true, Ordering::Release)
                }
                return json_reply(200, desk.view());
            }
            Some("run") => {
                if desk.active.is_some() {
                    return error(409, "runner_busy");
                }
                desk.active = Some(flag.clone());
            }
            Some("example") => {
                return json_reply(
                    200,
                    json!({"suite":serde_json::from_slice::<Value>(include_bytes!("../../../../examples/suite.json")).unwrap(),
                "pack":serde_json::from_slice::<Value>(include_bytes!("../../../../examples/conversation.pack.json")).unwrap()}),
                );
            }
            _ => {}
        }
    }
    // The finisher is independent of the requesting socket so a lost reply
    // leaves a retrievable report. Reset detaches the prior generation.
    let state = s.clone();
    let job = tokio::spawn(async move {
        let check = flag.clone();
        let result = tokio::task::spawn_blocking(move || {
            runner::command(suite, pack, command, |_| check.load(Ordering::Acquire))
        })
        .await
        .unwrap_or(Err(Diagnostic("runner_failed")));
        if running {
            let mut desk = state.runner.lock().unwrap();
            if !desk.active.as_ref().is_some_and(|a| Arc::ptr_eq(a, &flag)) {
                return Err(Diagnostic("runner_reset"));
            }
            desk.active = None;
            if let Ok(report) = &result {
                desk.last = Some(report.clone());
                desk.revision += 1
            }
        }
        result
    });
    job.await
        .unwrap_or(Err(Diagnostic("runner_failed")))
        .map_or_else(fail, |v| json_reply(200, v))
}
