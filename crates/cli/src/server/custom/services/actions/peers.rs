//! The host pins one numeric loopback peer. A connection, request, bounded
//! JSON response and close form one exchange. No redirects or discovery.
use super::*;
use http_body_util::{BodyExt, Full};
use hyper::{Request, client::conn::http1};
use hyper_util::rt::TokioIo;
use std::net::Ipv4Addr;
use tokio::net::TcpStream;
const VERSION: &str = "2025-11-25";
struct Driver(tokio::task::JoinHandle<()>);
impl Drop for Driver {
    fn drop(&mut self) {
        self.0.abort()
    }
}
struct Peer<'a> {
    port: u16,
    path: &'a str,
    id: &'a str,
    mcp: bool,
    session: Option<String>,
}
impl Peer<'_> {
    async fn post(&mut self, input: Value, init: bool, notification: bool) -> Result<Value> {
        let socket = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))
            .await
            .map_err(|_| IO)?;
        let (mut sender, connection) = http1::Builder::new()
            .max_headers(32)
            .max_buf_size(16384)
            .handshake(TokioIo::new(socket))
            .await
            .map_err(|_| IO)?;
        let _driver = Driver(tokio::spawn(async move {
            let _ = connection.await;
        }));
        let mut request = Request::post(self.path)
            .header("host", format!("127.0.0.1:{}", self.port))
            .header("content-type", "application/json")
            .header("connection", "close");
        if self.mcp {
            request = request.header("accept", "application/json, text/event-stream");
            if !init {
                request = request.header("mcp-protocol-version", VERSION)
            }
            if let Some(id) = &self.session {
                request = request.header("mcp-session-id", id)
            }
        } else {
            request = request.header("idempotency-key", self.id)
        }
        let request = request
            .body(Full::new(Bytes::from(input.to_string())))
            .map_err(|_| INVALID)?;
        let mut response = sender.send_request(request).await.map_err(|_| IO)?;
        let head = response.headers();
        if head.contains_key("content-encoding") || !response.status().is_success() {
            return Err(IO);
        }
        if init {
            if head.get_all("mcp-session-id").iter().count() > 1 {
                return Err(PARSE);
            }
            if let Some(id) = head.get("mcp-session-id") {
                let s = id.to_str().map_err(|_| PARSE)?;
                if !(1..=128).contains(&s.len()) || !s.bytes().all(|c| c.is_ascii_graphic()) {
                    return Err(PARSE);
                }
                self.session = Some(s.to_owned())
            }
        }
        if notification {
            if response.status() != 202 {
                return Err(PARSE);
            }
        } else if !head
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(';').next() == Some("application/json"))
        {
            return Err(PARSE);
        }
        let mut raw = vec![];
        while let Some(frame) = response.body_mut().frame().await {
            let data = frame.map_err(|_| IO)?.into_data().map_err(|_| PARSE)?;
            if data.len() + raw.len() > 16384 {
                return Err(LIMIT);
            }
            raw.extend_from_slice(&data)
        }
        if notification {
            return if raw.is_empty() {
                Ok(Value::Null)
            } else {
                Err(PARSE)
            };
        }
        decode(&raw, Format::Json).map_err(|_| PARSE)
    }
    async fn rpc(&mut self, id: u8, method: &str, params: Value) -> Result<Value> {
        let mut response = self
            .post(
                json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
                id == 1,
                false,
            )
            .await?;
        if response["jsonrpc"] != "2.0"
            || response["id"] != id
            || response.get("error").is_some()
            || !response["result"].is_object()
        {
            return Err(PARSE);
        }
        Ok(response["result"].take())
    }
}
pub(super) async fn call(adapter: &Adapter, id: &str, input: &Value) -> Result<Vec<u8>> {
    let (port, path, tool) = match adapter {
        Adapter::Http { port, path } => (*port, path, None),
        Adapter::Mcp { port, path, tool } => (*port, path, Some(tool)),
        _ => return Err(INVALID),
    };
    let mut peer = Peer {
        port,
        path,
        id,
        mcp: tool.is_some(),
        session: None,
    };
    let out = if let Some(tool) = tool {
        let hello = peer
            .rpc(
                1,
                "initialize",
                json!({"protocolVersion":VERSION,"capabilities":{},
            "clientInfo":{"name":"antigem-action","version":"1"}}),
            )
            .await?;
        if hello["protocolVersion"] != VERSION || !hello["capabilities"]["tools"].is_object() {
            return Err(PARSE);
        }
        peer.post(
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            false,
            true,
        )
        .await?;
        let mut answer = peer
            .rpc(2, "tools/call", json!({"name":tool,"arguments":input}))
            .await?;
        if answer.get("isError").is_some_and(|v| v != false)
            || !answer["structuredContent"].is_object()
        {
            return Err(PARSE);
        }
        answer["structuredContent"].take()
    } else {
        peer.post(input.clone(), false, false).await?
    };
    Ok(out.to_string().into_bytes())
}
