use super::*;
use hub::Delivery;
use tokio::net::TcpStream;
use tokio_tungstenite::{client_async_with_config, tungstenite::client::IntoClientRequest};
fn main_run() -> String {
    "main".into()
}
fn key() -> u64 {
    1
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Probe {
    service: String,
    namespace: String,
    role: String,
    event: String,
    #[serde(default)]
    data: Value,
    base64: Option<String>,
    equals: Option<Value>,
    #[serde(default = "main_run")]
    run: String,
    #[serde(default = "key")]
    key_id: u64,
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "io_status")]
    Status {},
    #[serde(rename = "io_control")]
    Control {
        expected: u64,
        service: String,
        op: String,
        sid: Option<String>,
    },
    #[serde(rename = "io_ask")]
    Ask {
        expected: u64,
        service: String,
        sid: String,
        namespace: String,
        event: String,
        data: Value,
        equals: Value,
    },
    #[serde(rename = "io_send")]
    Send {
        expected: u64,
        service: String,
        namespace: String,
        room: Option<String>,
        event: String,
        data: Value,
        exclude: Option<String>,
        #[serde(default = "main_run")]
        run: String,
    },
    #[serde(rename = "io_client")]
    Client { expected: u64, probe: Probe },
}
fn profile<'a>(book: &'a Registry, service: &str) -> Result<&'a Profile> {
    book.active
        .as_ref()
        .and_then(|plan| plan.io_profiles.get(service))
        .map(AsRef::as_ref)
        .ok_or(GONE)
}
fn view(book: &Registry) -> Value {
    let mut view = book.io.view();
    view["revision"] = json!(book.revision);
    view["protocol"] = json!({"engine_io":4,"socket_io":5,"max_payload":MAX_PAYLOAD,"transports":["polling","websocket"]});
    view["services"] = json!(
        book.active
            .as_ref()
            .map(|p| p.io_profiles.keys().collect::<Vec<_>>())
            .unwrap_or_default()
    );
    view
}
pub(in crate::server::custom::services) fn workflow(book: &mut Registry, key: u64, commit: Commit) {
    if book.revision != commit.revision {
        return;
    }
    let Some(plan) = &book.active else { return };
    for (id, profile) in &plan.io_profiles {
        if book.io.drained.contains(id) {
            continue;
        }
        for (link, contract) in &profile.links {
            if commit.service != link.service {
                continue;
            }
            for event in &commit.events {
                if event["name"] != link.event {
                    continue;
                }
                let data = &event["data"];
                let sent = contract.validate(data, "", 1).is_ok_and(|v| v.is_empty())
                    && book
                        .io
                        .broadcast(&Delivery {
                            service: id,
                            run: &commit.run,
                            key: Some(key),
                            ns: &link.namespace,
                            room: Some(&link.room),
                            exclude: None,
                            name: &link.output,
                            data,
                        })
                        .is_ok();
                book.io.note(
                    id,
                    if sent { "workflow" } else { "workflow_refused" },
                    &link.namespace,
                    &link.output,
                    data.to_string().len(),
                )
            }
        }
    }
}
fn control(book: &mut Registry, action: Action) -> Result<Value> {
    match action {
        Action::Status {} => (),
        Action::Control {
            service,
            op,
            sid,
            expected,
        } if book.revision == expected => {
            profile(book, &service)?;
            match (op.as_str(), sid) {
                ("drain", None) => book.io.drain(&service),
                ("resume", None) => {
                    book.io.drained.remove(&service);
                }
                ("release", Some(sid)) => book.io.release(&service, &sid)?,
                ("disconnect", Some(sid))
                    if book
                        .io
                        .engines
                        .get(&sid)
                        .is_some_and(|e| e.scope.service == service) =>
                {
                    book.io.close(&sid, true)
                }
                _ => return Err(INVALID),
            }
        }
        Action::Ask {
            expected,
            service,
            sid,
            namespace,
            event,
            data,
            equals,
        } if expected == book.revision => {
            return book
                .io
                .ask(&service, &sid, &namespace, &event, &data, &equals);
        }
        Action::Send {
            service,
            namespace,
            room,
            exclude,
            event,
            data,
            expected,
            run,
        } if expected == book.revision => {
            let space = profile(book, &service)?
                .spaces
                .get(&namespace)
                .ok_or(DENIED)?;
            if !event_name(&event)
                || !safe(&run)
                || room.as_ref().is_some_and(|v| !space.rooms.contains(v))
                || exclude.as_ref().is_some_and(|v| !safe(v))
                || book.io.drained.contains(&service)
            {
                return Err(DENIED);
            }
            let count = book.io.broadcast(&Delivery {
                service: &service,
                run: &run,
                key: None,
                ns: &namespace,
                room: room.as_deref(),
                exclude: exclude.as_deref(),
                name: &event,
                data: &data,
            })?;
            book.io.note(
                &service,
                "out_event",
                &namespace,
                &event,
                data.to_string().len(),
            );
            return Ok(json!({"accepted":count,"event":event}));
        }
        _ => return Err(STALE),
    }
    Ok(view(book))
}
type Client = tokio_tungstenite::WebSocketStream<TcpStream>;
async fn receive(w: &mut Client) -> Result<String> {
    loop {
        match w.next().await {
            Some(Ok(Message::Text(v))) if v == "2" => {
                w.send(Message::text("3")).await.map_err(|_| GONE)?
            }
            Some(Ok(Message::Text(v))) => return Ok(v.to_string()),
            _ => return Err(BAD_PACKET),
        }
    }
}
async fn client(s: &State, expected: u64, p: Probe) -> Result<Value> {
    if !safe(&p.service)
        || !safe(&p.run)
        || !safe(&p.namespace)
        || !safe(&p.role)
        || !event_name(&p.event)
    {
        return Err(INVALID);
    }
    payload(&p.data)?;
    {
        let b = s.services.as_ref().ok_or(GONE)?.lock().unwrap();
        if b.revision != expected {
            return Err(STALE);
        }
        let ns = profile(&b, &p.service)?
            .spaces
            .get(&p.namespace)
            .ok_or(DENIED)?;
        if ns.rules.get(&p.event).is_some_and(|v| v.event.hold_ack) {
            return Err(INVALID);
        }
    }
    let token = s
        .keys
        .lock()
        .unwrap()
        .token_for_test(p.key_id)
        .ok_or(DENIED)?;
    let endpoint = s
        .endpoint
        .get()
        .and_then(|v| v.strip_prefix("http://127.0.0.1:"))
        .ok_or(GONE)?;
    let port = endpoint.parse::<u16>().map_err(|_| GONE)?;
    let url = format!(
        "ws://127.0.0.1:{port}{PREFIX}{}/socket.io/?EIO=4&transport=websocket",
        p.service
    );
    let mut request = url.into_client_request().map_err(|_| INVALID)?;
    let headers = request.headers_mut();
    headers.insert(
        "authorization",
        format!("Bearer {token}").parse().map_err(|_| DENIED)?,
    );
    headers.insert("x-mock-run", p.run.parse().map_err(|_| INVALID)?);
    headers.insert("x-mock-version", expected.into());
    let socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|_| GONE)?;
    let (mut wire, _) = client_async_with_config(request, socket, Some(transport::config()))
        .await
        .map_err(|_| GONE)?;
    if !receive(&mut wire).await?.starts_with("0{") {
        return Err(BAD_PACKET);
    }
    let ns = wire::prefix(&p.namespace);
    wire.send(Message::text(format!("40{ns}{}", json!({"role":p.role}))))
        .await
        .map_err(|_| GONE)?;
    if !receive(&mut wire).await?.starts_with(&format!("40{ns}")) {
        return Err(DENIED);
    }
    if !receive(&mut wire)
        .await?
        .starts_with(&format!("42{ns}[\"ready\""))
    {
        return Err(BAD_PACKET);
    }
    let code = if let Some(bytes) = p.base64 {
        let data = STANDARD.decode(bytes).map_err(|_| INVALID)?;
        if data.len() > MAX_BINARY {
            return Err(INVALID);
        }
        let body = json!([p.event,{"_placeholder":true,"num":0}]);
        wire.send(Message::text(format!("451-{ns}1{body}")))
            .await
            .map_err(|_| GONE)?;
        wire.send(Message::binary(data)).await.map_err(|_| GONE)?;
        "binary_event"
    } else {
        wire.send(Message::text(format!(
            "42{ns}1{}",
            json!([p.event, p.data])
        )))
        .await
        .map_err(|_| GONE)?;
        "event"
    };
    let mut seen = vec![];
    let ack = loop {
        let packet = receive(&mut wire).await?;
        if packet.starts_with(&format!("42{ns}")) && seen.len() < 8 {
            seen.push(json!({"kind":"event","bytes":packet.len()}));
            continue;
        }
        if let Some(raw) = packet.strip_prefix(&format!("43{ns}1")) {
            let values: Vec<Value> = parse(raw.as_bytes(), Format::Json)?;
            break values.into_iter().next().ok_or(BAD_PACKET)?;
        }
        if packet.starts_with(&format!("461-{ns}1"))
            && let Some(Ok(Message::Binary(bin))) = wire.next().await
        {
            if crate::server::client::credentials_in(&String::from_utf8_lossy(&bin)) {
                return Err(DENIED);
            }
            break json!({"base64":STANDARD.encode(&bin),"bytes":bin.len()});
        }
        return Err(BAD_PACKET);
    };
    let _ = wire.send(Message::text(format!("41{ns}"))).await;
    let _ = wire.close(None).await;
    Ok(
        json!({"transport":"websocket","packet":code,"event":p.event,"namespace":p.namespace,
        "acknowledgment":ack,"received":seen,"passed":p.equals.as_ref().map_or_else(||ack.get("error").is_none(),|v|v==&ack)}),
    )
}
pub(in crate::server) async fn manage(s: &State, bytes: &[u8]) -> Reply {
    let Some(book) = &s.services else {
        return reject(GONE);
    };
    let result = match parse(bytes, Format::Json) {
        Ok(Action::Client { probe, expected }) => {
            timeout(Duration::from_secs(4), client(s, expected, probe))
                .await
                .unwrap_or(Err(TIMEOUT))
        }
        Ok(action) => control(&mut book.lock().unwrap(), action),
        Err(_) => Err(INVALID),
    };
    result.map_or_else(reject, |v| json_reply(200, v))
}
