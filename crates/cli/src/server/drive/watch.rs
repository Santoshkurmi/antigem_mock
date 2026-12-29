//! Optional observer listener for a finite driver run. Publish a short-lived
//! viewer credential only. The data port and management key remain private.
use super::{Diagnostic, Peer, Result};
use crate::server::{self as host, auth::Channel, private::Handoff};
use std::{io::Write, path::Path, time::Duration};
use tokio::task::JoinSet;

pub struct Watch {
    _key: Handoff,
    task: tokio::task::JoinHandle<()>,
}
impl Watch {
    pub async fn start(path: &str, peer: &Peer) -> Result<Self> {
        let invalid = Diagnostic("observer_start");
        let listener = host::bind(0).await?;
        let authority = listener.local_addr().map_err(|_| invalid)?.to_string();
        let access = peer.state.live.lock().unwrap().create(3600)?;
        let info = serde_json::json!({"viewer":access.1,"control":format!("http://{authority}")});
        let key = Handoff::create(Path::new(path), info.to_string().as_bytes())?;
        let state = peer.state.clone();
        let ready = state.live.lock().unwrap().connected.clone();
        let control = format!("http://{authority}");
        let task = tokio::spawn(async move {
            let mut jobs = JoinSet::new();
            loop {
                tokio::select! {
                    result=listener.accept(),if jobs.len()<4=>{
                        let Ok((socket,from))=result else{break};
                        if from.ip().is_loopback(){jobs.spawn(host::connection(socket,state.clone(),Channel::Owner,authority.clone()));}
                    }
                    _=jobs.join_next(),if !jobs.is_empty()=>{}
                }
            }
        });
        let watch = Self { _key: key, task };
        writeln!(
            std::io::stderr(),
            "{}",
            serde_json::json!({"observer":control,"waiting_seconds":30})
        )
        .map_err(|_| invalid)?;
        tokio::time::timeout(Duration::from_secs(30), ready.notified())
            .await
            .map_err(|_| Diagnostic("observer_timeout"))?;
        Ok(watch)
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.task.abort();
    }
}
