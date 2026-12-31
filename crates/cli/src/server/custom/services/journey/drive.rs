//! Optional one-click local exercise. All three adapters use the same data
//! listener as an independent client. A dropped write is never retried here.
use super::*;
use crate::server::client::journey_post;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::TcpStream,
    time::{Duration, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, client_async,
    tungstenite::{Message, client::IntoClientRequest},
};
type Socket = WebSocketStream<TcpStream>;
async fn read(peer: &mut Socket) -> Result<Value> {
    let frame = peer.next().await.ok_or(FAILED)?.map_err(|_| FAILED)?;
    let Message::Text(data) = frame else {
        return Err(FAILED);
    };
    decode(data.as_bytes(), Format::Json)
}
async fn command(peer: &mut Socket, data: Value, expected: &str) -> Result<Value> {
    peer.send(Message::text(data.to_string()))
        .await
        .map_err(|_| FAILED)?;
    let response = read(peer).await?;
    if response["type"] != expected {
        return Err(FAILED);
    }
    Ok(response)
}
struct Exercise<'a> {
    state: &'a State,
    link: Arc<Link>,
    input: Start,
    revision: u64,
    correlation: String,
    client: std::sync::Mutex<Option<String>>,
}
impl Exercise<'_> {
    fn with<T>(
        &self,
        work: impl FnOnce(&mut Run, &mut socket::Hub, bool) -> Result<T>,
    ) -> Result<T> {
        let mut book = self.state.services.as_ref().ok_or(MISS)?.lock().unwrap();
        if book.revision != self.revision {
            return Err(STALE);
        }
        let Registry {
            journeys, sockets, ..
        } = &mut *book;
        let row = journeys
            .runs
            .get_mut(&self.input.run)
            .filter(|r| r.correlation == self.correlation)
            .ok_or(STALE)?;
        work(row, sockets, journeys.disabled.contains("socket"))
    }
    async fn open(&self) -> Result<(Socket, String)> {
        let base = self
            .state
            .endpoint
            .get()
            .and_then(|url| url.strip_prefix("http://127.0.0.1:"))
            .ok_or(DENIED)?;
        let port = base.parse::<u16>().map_err(|_| DENIED)?;
        let token = self
            .state
            .keys
            .lock()
            .unwrap()
            .token_for_test(self.input.key_id)
            .ok_or(DENIED)?;
        let mut head = format!(
            "ws://127.0.0.1:{port}{PREFIX}{}{}",
            self.link.config.socket, self.link.ws_path
        )
        .into_client_request()
        .map_err(|_| INVALID_LINK)?;
        for (k, v) in [
            ("authorization", format!("Bearer {token}")),
            ("sec-websocket-protocol", self.link.protocol.clone()),
            ("x-mock-run", self.input.run.clone()),
            ("x-mock-actor", self.input.actor.clone()),
        ] {
            head.headers_mut()
                .insert(k, v.parse().map_err(|_| INVALID_LINK)?);
        }
        let stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|_| FAILED)?;
        let (mut socket, _) = client_async(head, stream).await.map_err(|_| FAILED)?;
        let greeting = read(&mut socket).await?;
        let id = greeting["session"].as_str().ok_or(FAILED)?.to_owned();
        *self.client.lock().unwrap() = Some(id.clone());
        command(
            &mut socket,
            json!({"op":"subscribe","room":self.link.config.room}),
            "subscribed",
        )
        .await?;
        self.with(|r, _, _| {
            r.record(self.state.clock.now(), "socket", "subscribed");
            Ok(())
        })?;
        Ok((socket, id))
    }
    async fn post(&self, url: String, body: Value) -> Result<(u16, Value)> {
        journey_post(self.state,json!({"method":"POST","url":url,"key_id":self.input.key_id,
            "headers":[["x-mock-run",self.input.run],["x-mock-actor",self.input.actor],["x-mock-version",self.revision.to_string()],
                ["x-fixture-correlation",self.correlation],["idempotency-key",self.correlation]],
            "body":{"kind":"json","value":body}})).await
    }
    async fn run(&self) -> Result<()> {
        let config = &self.link.config;
        let (committed, offline, chat) =
            self.with(|r, _, disabled| Ok((r.order.is_some(), disabled, r.chat)))?;
        let mut connection = if offline {
            None
        } else {
            Some(self.open().await?)
        };
        let response = if !committed {
            let (status, answer) = self
                .post(
                    format!("{PREFIX}{}/{}", config.source, self.link.endpoint),
                    self.input.order.clone(),
                )
                .await?;
            if status != 201 {
                self.with(|r, _, _| {
                    r.record(self.state.clock.now(), "http", "failed");
                    Ok(())
                })?;
                None
            } else {
                Some(answer)
            }
        } else {
            self.with(|r, hub, disabled| {
                r.publish(&self.link, hub, self.state.clock.now(), disabled);
                Ok(())
            })?;
            None
        };
        let (order, amount, event, recipient, hold) = self.with(|r, _, _| {
            Ok((
                r.order.clone(),
                r.total,
                r.event.clone(),
                connection
                    .as_ref()
                    .is_some_and(|(_, key)| r.notified.contains(key)),
                r.fault == "hold",
            ))
        })?;
        if response.is_some_and(|v| v["id"] != json!(order) || v["total_cents"] != json!(amount)) {
            return Err(FAILED);
        }
        if let Some((mut socket, _)) = connection.take() {
            if recipient {
                let frame = read(&mut socket).await?;
                if frame["type"] != "event"
                    || frame["id"] != json!(event)
                    || frame["data"]["order"] != json!(order)
                    || frame["data"]["total_cents"] != json!(amount)
                    || frame["data"]["correlation"] != self.correlation
                {
                    return Err(FAILED);
                }
                command(
                    &mut socket,
                    json!({"op":"ack","sequence":frame["sequence"]}),
                    "acknowledged",
                )
                .await?;
                self.with(|r, hub, _| {
                    r.observe(hub, self.state.clock.now());
                    Ok(())
                })?;
            }
            command(
                &mut socket,
                json!({"op":"unsubscribe","room":config.room}),
                "unsubscribed",
            )
            .await?;
            let _ = socket.close(None).await;
        }
        if order.is_some() && event.is_some() && !chat && !hold {
            let (status, data) = self
                .post(
                    format!("{PREFIX}{}/chat/completions", config.chat),
                    json!({"model":config.model,"messages":[{"role":"user","content":"status"}]}),
                )
                .await?;
            if status == 200
                && (data["journey"]["order"] != json!(order)
                    || data["journey"]["event_id"] != json!(event)
                    || data["journey"]["total_cents"] != json!(amount))
            {
                return Err(FAILED);
            }
        }
        Ok(())
    }
}
impl Drop for Exercise<'_> {
    fn drop(&mut self) {
        let _ = self.with(|row, hub, _| {
            if let Some(id) = self.client.lock().unwrap().take() {
                hub.end_exercise(&id, self.input.key_id, &self.input.run)
            }
            row.executing = false;
            Ok(())
        });
    }
}

pub(super) async fn execute(s: &Arc<State>, expected: u64, run: String) -> Result<Value> {
    let exercise = {
        let mut book = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
        if book.revision != expected {
            return Err(STALE);
        }
        let link = book
            .active
            .as_ref()
            .and_then(|p| p.link.clone())
            .ok_or(MISS)?;
        let r = book
            .journeys
            .runs
            .get_mut(&run)
            .filter(|r| !r.revoked)
            .ok_or(DENIED)?;
        if r.executing || r.paused || r.pending().is_empty() {
            return Err(STALE);
        }
        r.executing = true;
        Exercise {
            state: s,
            link,
            input: r.start.clone(),
            revision: expected,
            correlation: r.correlation.clone(),
            client: std::sync::Mutex::default(),
        }
    };
    let result = timeout(Duration::from_secs(6), exercise.run())
        .await
        .unwrap_or(Err(FAILED));
    exercise.with(|row, hub, _| {
        row.executing = false;
        if result.is_err() {
            row.record(s.clock.now(), "client", "interrupted");
        }
        row.observe(hub, s.clock.now());
        Ok(row.summary())
    })
}
