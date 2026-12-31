//! Each client socket has exactly one writer and one bounded control channel.
//! Keep the handshake, cursor and in-memory console private to the caller.
use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::{
    client_async_with_config,
    tungstenite::{Message, client::IntoClientRequest, protocol::WebSocketConfig},
};
const CLOSED: Diagnostic = Diagnostic("client_socket_closed");
const MAX_FRAME: usize = 16384;
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    #[serde(rename = "client_ws_preview")]
    Preview {
        request: Box<Spec>,
        protocol: String,
    },
    #[serde(rename = "client_ws_open")]
    Open {
        request: Box<Spec>,
        protocol: String,
    },
    #[serde(rename = "client_ws_state")]
    State {
        id: u64,
        filter: Option<String>,
        direction: Option<String>,
    },
    #[serde(rename = "client_ws_send")]
    Send {
        id: u64,
        text: Option<String>,
        base64: Option<String>,
    },
    #[serde(rename = "client_ws_pause")]
    Pause { id: u64, paused: bool },
    #[serde(rename = "client_ws_close")]
    Close { id: u64 },
    #[serde(rename = "client_ws_reconnect")]
    Reconnect {
        id: u64,
        #[serde(default)]
        resume: bool,
    },
    #[serde(rename = "client_ws_assert")]
    Assert {
        id: u64,
        contains: Option<String>,
        base64: Option<String>,
        equals: Option<Value>,
        after: Option<u64>,
    },
}
enum Instruction {
    Pause(bool),
    Send(Message),
    Close,
}
#[derive(Default)]
pub(super) struct Sessions {
    next: u64,
    rows: BTreeMap<u64, Channel>,
}
impl Sessions {
    pub fn clear(&mut self) {
        self.rows.clear()
    }
    fn get(&self, id: u64) -> Result<&Channel> {
        self.rows.get(&id).ok_or(MISSING)
    }
    fn queue(&self, id: u64, job: Instruction) -> Result<Value> {
        let row = self.get(id)?;
        if row.state != "open" && !matches!(job, Instruction::Close) {
            return Err(CLOSED);
        }
        row.sender.try_send(job).map_err(|e| {
            if matches!(e, mpsc::error::TrySendError::Full(_)) {
                LIMIT
            } else {
                CLOSED
            }
        })?;
        Ok(json!({"id":id,"queued":true}))
    }
}
struct Channel {
    request: Box<Spec>,
    protocol: String,
    session: Option<String>,
    acked: u64,
    sender: mpsc::Sender<Instruction>,
    state: &'static str,
    code: Option<u16>,
    paused: bool,
    start: Instant,
    frames: VecDeque<Value>,
    seq: u64,
    size: usize,
}
impl Channel {
    fn record(&mut self, direction: &str, message: &Message, protected: &[String]) {
        let raw = match message {
            Message::Text(t) => t.as_bytes(),
            Message::Binary(b) => b.as_ref(),
            _ => return,
        };
        self.seq += 1;
        let mut frame = json!({"id":self.seq,"direction":direction,"at_us":micros(self.start),"bytes":raw.len()});
        if !safe_result(raw, protected) {
            frame["redacted"] = json!(true)
        } else if let Message::Text(text) = message {
            frame["text"] = json!(text.as_str());
            if direction == "in"
                && let Ok(json) = serde_json::from_slice::<Value>(raw)
            {
                match json["type"].as_str() {
                    Some("connected") if self.session.is_none() => {
                        self.session = json["session"]
                            .as_str()
                            .filter(|id| {
                                id.starts_with("ws-")
                                    && id.len() < 80
                                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                            })
                            .map(String::from);
                    }
                    Some("acknowledged") => {
                        if let Some(n) = json["sequence"].as_u64() {
                            self.acked = self.acked.max(n)
                        }
                    }
                    _ => (),
                }
            }
        } else {
            frame["base64"] = json!(STANDARD.encode(raw))
        }
        self.size += frame.to_string().len();
        self.frames.push_back(frame);
        while self.frames.len() > 32 || self.size > 196608 {
            self.size -= self.frames.pop_front().unwrap().to_string().len();
        }
    }
}

async fn pump(
    lab: &Lab,
    id: u64,
    prepared: Prepared,
    protocol: String,
    receiver: &mut mpsc::Receiver<Instruction>,
) -> Result<Option<u16>> {
    let mut handshake = format!("ws://{}{}", prepared.address, prepared.target)
        .into_client_request()
        .map_err(|_| INVALID)?;
    handshake.headers_mut().insert(
        "sec-websocket-protocol",
        protocol.parse().map_err(|_| INVALID)?,
    );
    for (name, value) in &prepared.headers {
        handshake.headers_mut().append(name, value.clone());
    }
    let open = async {
        let peer = TcpStream::connect(prepared.address)
            .await
            .map_err(|_| NETWORK)?;
        let config = WebSocketConfig::default()
            .read_buffer_size(8192)
            .max_frame_size(Some(MAX_FRAME))
            .max_message_size(Some(MAX_FRAME));
        let (socket, response) = client_async_with_config(handshake, peer, Some(config))
            .await
            .map_err(|_| NETWORK)?;
        if response
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|v| v.to_str().ok())
            != Some(&protocol)
        {
            return Err(NETWORK);
        }
        Ok(socket)
    };
    let mut socket = tokio::select! {
        biased;
        _=receiver.recv()=>return Ok(None),
        answer=timeout(prepared.deadline,open)=>answer.map_err(|_|Diagnostic("timeout"))??,
    };
    let update = |f: &dyn Fn(&mut Channel)| -> Result<()> {
        let mut sessions = lab.sockets.lock().unwrap();
        let channel = sessions.rows.get_mut(&id).ok_or(CLOSED)?;
        f(channel);
        Ok(())
    };
    update(&|row| row.state = "open")?;
    let mut paused = false;
    loop {
        tokio::select! {
            instruction=receiver.recv()=>match instruction{
                Some(Instruction::Pause(value))=>{paused=value;update(&|row|row.paused=value)?}
                Some(Instruction::Send(message))=>{
                    timeout(prepared.deadline,socket.send(message.clone())).await.map_err(|_|NETWORK)?.map_err(|_|NETWORK)?;
                    update(&|row|row.record("out",&message,&prepared.protected))?;
                }
                Some(Instruction::Close)=>{
                    let _=timeout(Duration::from_millis(300),socket.close(None)).await;
                    return Ok(Some(1000))
                }
                None=>return Ok(None)
            },
            message=socket.next(),if !paused=>match message{
                Some(Ok(Message::Close(frame)))=>return Ok(frame.map(|v|v.code.into())),
                Some(Ok(Message::Ping(_)))=>{timeout(prepared.deadline,socket.flush()).await.map_err(|_|NETWORK)?.map_err(|_|NETWORK)?;}
                Some(Ok(data))=>update(&|row|row.record("in",&data,&prepared.protected))?,
                Some(Err(_))=>return Err(NETWORK),
                None=>return Ok(None)
            }
        }
    }
}
fn check(protocol: &str) -> Result<()> {
    if protocol.is_empty()
        || protocol.len() > 64
        || !protocol
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || mock_core::pack::sensitive(protocol)
    {
        return Err(INVALID);
    }
    Ok(())
}
fn start(
    s: &State,
    lab: &Arc<Lab>,
    book: &mut Sessions,
    request: Box<Spec>,
    protocol: String,
    prior: Option<(u64, bool)>,
) -> Result<Value> {
    check(&protocol)?;
    let mut target = request.prepare(s, true, lab.peer)?;
    let mut session = None;
    let mut acked = 0;
    if let Some((id, resume)) = prior {
        let channel = book.get(id)?;
        if matches!(channel.state, "connecting" | "open") {
            return Err(INVALID);
        }
        if resume {
            if target.preview["local"] != true {
                return Err(DENIED);
            }
            let previous = channel.session.as_deref().ok_or(INVALID)?;
            session = Some(previous.into());
            acked = channel.acked;
            target
                .headers
                .insert("x-mock-resume", previous.parse().map_err(|_| INVALID)?);
            target.headers.insert(
                "x-mock-cursor",
                acked.to_string().parse().map_err(|_| INVALID)?,
            );
        }
        book.rows.remove(&id);
    }
    if book.rows.len() >= 8 {
        let old = book
            .rows
            .iter()
            .find(|(_, row)| !matches!(row.state, "open" | "connecting"))
            .map(|(id, _)| *id)
            .ok_or(LIMIT)?;
        book.rows.remove(&old);
    }
    book.next += 1;
    let id = book.next;
    let (sender, mut receiver) = mpsc::channel(16);
    book.rows.insert(
        id,
        Channel {
            request,
            protocol: protocol.clone(),
            session,
            acked,
            sender,
            state: "connecting",
            code: None,
            paused: false,
            start: Instant::now(),
            frames: VecDeque::new(),
            seq: 0,
            size: 0,
        },
    );
    let holder = lab.clone();
    tokio::spawn(async move {
        let result = timeout(
            Duration::from_secs(3600),
            pump(&holder, id, target, protocol, &mut receiver),
        )
        .await
        .unwrap_or(Err(Diagnostic("timeout")));
        if let Some(row) = holder.sockets.lock().unwrap().rows.get_mut(&id) {
            match result {
                Ok(code) => {
                    row.state = "closed";
                    row.code = code
                }
                Err(error) => row.state = error.0,
            }
        }
    });
    Ok(json!({"id":id,"state":"connecting"}))
}
pub(super) fn command(s: &State, lab: &Arc<Lab>, bytes: &[u8]) -> Result<Value> {
    let mut book = lab.sockets.lock().unwrap();
    match parse(bytes, Format::Json)? {
        Action::Preview { request, protocol } => {
            check(&protocol)?;
            let mut view = request.prepare(s, true, lab.peer)?.preview;
            view["protocol"] = json!(protocol);
            Ok(view)
        }
        Action::Open { request, protocol } => start(s, lab, &mut book, request, protocol, None),
        Action::Reconnect { id, resume } => {
            let old = book.get(id)?;
            let request = old.request.clone();
            let protocol = old.protocol.clone();
            start(s, lab, &mut book, request, protocol, Some((id, resume)))
        }
        Action::Pause { id, paused } => book.queue(id, Instruction::Pause(paused)),
        Action::Send { id, text, base64 } => {
            let message = match (text, base64) {
                (Some(text), None) => Message::Text(text.into()),
                (None, Some(data)) => {
                    Message::Binary(STANDARD.decode(data).map_err(|_| INVALID)?.into())
                }
                _ => return Err(INVALID),
            };
            if message.len() > MAX_FRAME {
                return Err(LIMIT);
            }
            if !safe_result(&message.clone().into_data(), &[]) {
                return Err(DENIED);
            }
            book.queue(id, Instruction::Send(message))
        }
        Action::Close { id } => book.queue(id, Instruction::Close),
        Action::State {
            id,
            filter,
            direction,
        } => {
            let row = book.get(id)?;
            if direction
                .as_ref()
                .is_some_and(|d| !matches!(d.as_str(), "in" | "out"))
                || filter.as_ref().is_some_and(|v| v.len() > 128)
            {
                return Err(INVALID);
            }
            let messages = row
                .frames
                .iter()
                .filter(|f| {
                    direction.as_ref().is_none_or(|d| f["direction"] == *d)
                        && filter.as_ref().is_none_or(|v| {
                            f["text"]
                                .as_str()
                                .or_else(|| f["base64"].as_str())
                                .is_some_and(|s| s.contains(v))
                        })
                })
                .collect::<Vec<_>>();
            Ok(
                json!({"id":id,"state":row.state,"paused":row.paused,"code":row.code,"protocol":row.protocol,"acked":row.acked,
                "resumable":row.session.is_some(),"messages":messages,"total":row.seq}),
            )
        }
        Action::Assert {
            id,
            contains,
            base64,
            equals,
            after,
        } => {
            if [contains.is_some(), base64.is_some(), equals.is_some()]
                .iter()
                .filter(|x| **x)
                .count()
                != 1
                || contains
                    .as_ref()
                    .is_some_and(|v| v.is_empty() || v.len() > MAX_FRAME)
            {
                return Err(INVALID);
            }
            let row = book.get(id)?;
            let found = row
                .frames
                .iter()
                .filter(|f| {
                    f["direction"] == "in" && f["id"].as_u64().unwrap() > after.unwrap_or_default()
                })
                .find(|f| {
                    base64.as_ref().is_some_and(|v| f["base64"] == *v)
                        || f["text"].as_str().is_some_and(|t| {
                            contains.as_ref().is_some_and(|v| t.contains(v))
                                || equals.as_ref().is_some_and(|v| {
                                    serde_json::from_str::<Value>(t).is_ok_and(|x| &x == v)
                                })
                        })
                });
            Ok(
                json!({"passed":found.is_some(),"message_id":found.map(|v|&v["id"]),"total":row.seq}),
            )
        }
    }
}
