//! The control console may dial only the listener held by the current project.
use super::*;
use tokio::time::{Instant, sleep_until};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    at_ms: u64,
    message: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Script {
    method: String,
    tag: String,
    steps: Vec<Step>,
    expect: Vec<Value>,
    copies: usize,
    deadline_ms: u64,
    #[serde(default)]
    fail: bool,
}
fn typed(p: &Profile, v: &Value) -> Result<DynamicMessage> {
    if !v.is_object() {
        return Err(BAD);
    }
    files::screen(v)?;
    let msg = DynamicMessage::deserialize(p.sample.clone(), v.clone()).map_err(|_| BAD)?;
    p.decode(&msg.encode_to_vec())
}
pub(super) async fn run(s: &Shared, c: Script) -> Result<Value> {
    let (many, _) = *s.profile.methods.get(&c.method).ok_or(UNSUPPORTED_RPC)?;
    if !safe(&c.tag)
        || !(1..=8).contains(&c.steps.len())
        || c.expect.len() > 8
        || !(1..=8).contains(&c.copies)
        || (c.method != "Watch" && c.copies != 1)
        || (!many && c.steps.len() != 1)
        || !(1..=5000).contains(&c.deadline_ms)
    {
        return Err(BAD);
    }
    let mut last = 0;
    let mut messages = vec![];
    for step in &c.steps {
        if !(last..=3000).contains(&step.at_ms) {
            return Err(BAD);
        }
        last = step.at_ms;
        let bytes = typed(&s.profile, &step.message)?.encode_to_vec();
        if bytes.len() > 2048 {
            return Err(BAD);
        }
        messages.push((Duration::from_millis(last), bytes))
    }
    let expected = c
        .expect
        .iter()
        .map(|v| typed(&s.profile, v))
        .collect::<Result<Vec<_>>>()?;
    let req = hyper::Request::builder()
        .uri(format!(
            "http://127.0.0.1:{}/demo.v1.Station/{}",
            s.port, c.method
        ))
        .method("POST")
        .version(hyper::Version::HTTP_2)
        .header("content-type", "application/grpc+proto")
        .header("te", "trailers")
        .header("authorization", format!("Bearer {}", s.ticket))
        .header("x-station", &c.tag)
        .header("x-copies", c.copies)
        .header("x-final", if c.fail { "unavailable" } else { "ok" })
        .header("grpc-timeout", format!("{}m", c.deadline_ms))
        .body(())
        .map_err(|_| BAD)?;
    let tcp = TcpStream::connect((LOCAL, s.port)).await.map_err(|_| OFF)?;
    if !s.live() {
        return Err(OFF);
    }
    let (sender, connection) = h2::client::handshake(tcp).await.map_err(|_| OFF)?;
    let exchange = async {
        let mut sender = sender.ready().await.map_err(|_| OFF)?;
        let (response, mut tx) = sender.send_request(req, false).map_err(|_| OFF)?;
        let start = Instant::now();
        let writing = async {
            for (at, msg) in messages {
                sleep_until(start + at).await;
                if !s.live() {
                    return Err(OFF);
                }
                wire::send(&mut tx, &msg).await.map_err(|_| OFF)?;
            }
            tx.send_data(Bytes::new(), true).map_err(|_| OFF)
        };
        let reading = async {
            let response = response.await.map_err(|_| OFF)?;
            if response
                .headers()
                .get("x-station")
                .and_then(|v| v.to_str().ok())
                != Some(&c.tag)
            {
                return Err(OFF);
            }
            let mut rx = response.into_body();
            let mut reader = wire::Reader::default();
            let mut replies = vec![];
            while let Some(buf) = reader.next(&mut rx, &s.profile).await.map_err(|_| BAD)? {
                if replies.len() >= 8 {
                    return Err(BAD);
                }
                replies.push(s.profile.decode(&buf)?);
            }
            let trailers = rx.trailers().await.map_err(|_| OFF)?.ok_or(OFF)?;
            let number = |name: &str| {
                trailers
                    .get(name)
                    .and_then(|v| v.to_str().ok()?.parse::<usize>().ok())
                    .ok_or(OFF)
            };
            let status = number("grpc-status")?;
            let received = number("x-received")?;
            let passed = expected == replies && status == if c.fail { 14 } else { 0 };
            Ok(
                json!({"tag":c.tag,"replies":replies,"passed":passed,"status":status,"received":received}),
            )
        };
        tokio::pin!(reading);
        tokio::select! {biased;
            result=&mut reading=>result,
            done=writing=>{done?;reading.await}
        }
    };
    tokio::select! {biased;
        v=exchange=>v,
        _=connection=>Err(OFF),
    }
}
