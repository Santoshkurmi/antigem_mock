use super::super::cloud::bedrock::{crc, frame};
use super::*;
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Bytes, Frame},
};
use hyper_util::rt::TokioIo;
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};
use tokio::sync::mpsc;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        protocol::{Role, WebSocketConfig},
    },
};

type Socket = WebSocketStream<TokioIo<hyper::upgrade::Upgraded>>;
pub(super) enum Peer {
    Ws(Box<Socket>),
    Aws {
        body: Incoming,
        buffer: Vec<u8>,
        tx: mpsc::Sender<Bytes>,
    },
}
struct Receiver(mpsc::Receiver<Bytes>);
impl Body for Receiver {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        self.0.poll_recv(cx).map(|v| v.map(|b| Ok(Frame::data(b))))
    }
}
fn parse_frame(data: &[u8]) -> Result<Value> {
    let headers = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
    let end = data.len() - 4;
    if 12 + headers > end
        || crc(&data[..8]).to_be_bytes() != data[8..12]
        || crc(&data[..end]).to_be_bytes() != data[end..]
    {
        return Err(BAD);
    }
    // This profile accepts the three canonical chunk headers in wire order.
    let sample = frame("chunk", &Value::Null);
    if data[12..12 + headers] != sample[12..sample.len() - 8] {
        return Err(BAD);
    }
    let outer = decode(&data[12 + headers..end], Format::Json)?;
    let raw = STANDARD
        .decode(outer["bytes"].as_str().ok_or(BAD)?)
        .map_err(|_| BAD)?;
    decode(&raw, Format::Json)
}
impl Peer {
    pub async fn socket(io: hyper::upgrade::Upgraded) -> Self {
        let cfg = WebSocketConfig::default()
            .read_buffer_size(8192)
            .write_buffer_size(0)
            .max_write_buffer_size(65536)
            .max_message_size(Some(16384))
            .max_frame_size(Some(16384));
        Self::Ws(Box::new(
            WebSocketStream::from_raw_socket(TokioIo::new(io), Role::Server, Some(cfg)).await,
        ))
    }
    pub fn events(body: Incoming) -> (Self, Reply) {
        let (tx, rx) = mpsc::channel(4);
        let response = Response::builder()
            .status(200)
            .header("content-type", "application/vnd.amazon.eventstream")
            .header("cache-control", "no-store")
            .body(Receiver(rx).boxed())
            .unwrap();
        (
            Self::Aws {
                body,
                buffer: vec![],
                tx,
            },
            response,
        )
    }
    pub async fn send(&mut self, value: Value) -> Result<()> {
        let raw = value.to_string();
        timeout(Duration::from_secs(2), async {
            match self {
                Self::Ws(ws) => ws.send(Message::Text(raw.into())).await.map_err(|_| CLOSED),
                Self::Aws { tx, .. } => tx
                    .send(Bytes::from(frame(
                        "chunk",
                        &json!({"bytes":STANDARD.encode(raw)}),
                    )))
                    .await
                    .map_err(|_| CLOSED),
            }
        })
        .await
        .map_err(|_| CLOSED)?
    }
    pub async fn receive(&mut self) -> Result<Value> {
        match self {
            Self::Ws(ws) => loop {
                match ws.next().await.ok_or(CLOSED)?.map_err(|_| BAD)? {
                    Message::Text(text) => return decode(text.as_bytes(), Format::Json),
                    Message::Ping(_) | Message::Pong(_) => continue,
                    _ => return Err(CLOSED),
                }
            },
            Self::Aws { body, buffer, tx } => loop {
                if buffer.len() >= 4 {
                    let len = u32::from_be_bytes(buffer[..4].try_into().unwrap()) as usize;
                    if !(16..=16384).contains(&len) {
                        return Err(BAD);
                    }
                    if buffer.len() >= len {
                        let value = parse_frame(&buffer[..len])?;
                        buffer.drain(..len);
                        return Ok(value);
                    }
                }
                let incoming = tokio::select! {
                    _=tx.closed()=>return Err(CLOSED),
                    value=body.frame()=>value.ok_or(CLOSED)?.map_err(|_|BAD)?,
                };
                let part = incoming.into_data().map_err(|_| BAD)?;
                if part.len() + buffer.len() > 32768 {
                    return Err(BAD);
                }
                buffer.extend_from_slice(&part)
            },
        }
    }
    pub async fn close(&mut self) {
        if let Self::Ws(ws) = self {
            let _ = timeout(Duration::from_secs(1), Socket::close(ws, None)).await;
        }
    }
}
