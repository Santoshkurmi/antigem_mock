//! Single-hop, ticketed requests to a held endpoint. TLS roots never leave memory.
use super::*;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{Request, body::Incoming, client::conn};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Script {
    protocol: String,
    method: String,
    path: String,
    expect_status: u16,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    body: String,
    expect_text: Option<String>,
}
async fn read(reply: Response<Incoming>, c: &Script) -> Result<Value> {
    let (head, body) = reply.into_parts();
    let bytes = Limited::new(body, 65536)
        .collect()
        .await
        .map_err(|_| BAD)?
        .to_bytes();
    let headers = head
        .headers
        .iter()
        .filter_map(|(k, v)| {
            if k.as_str() == "set-cookie" {
                return None;
            }
            Some((k.as_str(), v.to_str().ok()?))
        })
        .collect::<BTreeMap<_, _>>();
    let text = std::str::from_utf8(&bytes).ok();
    let passed = head.status.as_u16() == c.expect_status
        && c.expect_text.as_deref().is_none_or(|t| text == Some(t));
    Ok(
        json!({"status":head.status.as_u16(),"passed":passed,"headers":headers,"text":text.filter(|_|bytes.len()<=8192),
        "bytes":bytes.len(),"tls":"1.3","protocol":c.protocol,"followed":false,"sets_cookie":head.headers.contains_key("set-cookie")}),
    )
}
pub(super) async fn run(s: &Shared, c: Script) -> Result<Value> {
    let protocol = match c.protocol.as_str() {
        "http1" => b"http/1.1".as_slice(),
        "http2" => b"h2",
        _ => return Err(BAD),
    };
    if !s.profile.protocols().iter().any(|v| v == protocol)
        || !PATHS.contains(&c.path.as_str())
        || c.body.len() > 8192
        || c.headers.len() > 8
        || c.method.len() > 20
        || !c
            .method
            .bytes()
            .all(|v| v.is_ascii_uppercase() || v == b'-')
        || matches!(c.method.as_str(), "CONNECT" | "TRACE" | "TRACK" | "PRI")
    {
        return Err(BAD);
    }
    let host = format!("127.0.0.1:{}", s.port);
    let path = if c.protocol == "http1" {
        c.path.clone()
    } else {
        format!("https://{host}{}", c.path)
    };
    let mut request = Request::builder()
        .uri(path)
        .method(c.method.as_str())
        .header("host", &host)
        .header("authorization", format!("Bearer {}", s.ticket));
    for (k, v) in &c.headers {
        if !matches!(
            k.as_str(),
            "if-none-match"
                | "if-match"
                | "if-range"
                | "range"
                | "accept-encoding"
                | "content-type"
        ) || v.len() > 256
            || mock_core::pack::sensitive(v)
        {
            return Err(BAD);
        }
        request = request.header(k, v)
    }
    let req = request
        .body(Full::new(Bytes::from(c.body.clone())))
        .map_err(|_| BAD)?;
    let tcp = TcpStream::connect((LOCAL, s.port)).await.map_err(|_| OFF)?;
    let name = ServerName::IpAddress(std::net::IpAddr::V4(LOCAL).into());
    let tls = tokio_rustls::TlsConnector::from(s.tls.client(protocol)?)
        .connect(name, tcp)
        .await
        .map_err(|_| OFF)?;
    if !s.live() || tls.get_ref().1.alpn_protocol() != Some(protocol) {
        return Err(OFF);
    }
    let io = TokioIo::new(tls);
    if c.protocol == "http1" {
        let (mut tx, connection) = conn::http1::handshake(io).await.map_err(|_| OFF)?;
        let exchange = async { read(tx.send_request(req).await.map_err(|_| OFF)?, &c).await };
        tokio::pin!(exchange);
        tokio::select! {biased; result=&mut exchange=>result,_=connection=>exchange.await}
    } else {
        let (mut tx, connection) = conn::http2::handshake(TokioExecutor::new(), io)
            .await
            .map_err(|_| OFF)?;
        let exchange = async { read(tx.send_request(req).await.map_err(|_| OFF)?, &c).await };
        tokio::pin!(exchange);
        tokio::select! {biased; result=&mut exchange=>result,_=connection=>exchange.await}
    }
}
