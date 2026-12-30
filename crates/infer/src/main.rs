//! One-shot local inference companion. Never linked into the simulator.
//! No transport choice, credentials, redirects, discovery or retries.
use http_body_util::{BodyExt, Full, Limited};
use hyper::{Request, body::Bytes, client::conn::http1};
use hyper_util::rt::TokioIo;
use mock_core::{
    Diagnostic, Format, Result, decode,
    pack::{Artifact, Exchange, Expect, Pack, Recording, sensitive},
    parse,
    toolbox::{Command, Control, Proposal, Registry, Scope},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddrV4},
    path::Path,
    process::ExitCode,
    time::Duration,
};

const BAD: Diagnostic = Diagnostic("invalid_inference_request");
const IO: Diagnostic = Diagnostic("inference_io");
const DENY: Diagnostic = Diagnostic("approval_required");
const POLICY: Diagnostic = Diagnostic("proposal_denied");
const INVALID: Diagnostic = Diagnostic("malformed_inference_reply");
const REFUSE: Diagnostic = Diagnostic("inference_refused");
const UNSAFE: Diagnostic = Diagnostic("sensitive_reply_redacted");
const MAX: u64 = 32768;
const ENDPOINT: &str = "/v1/chat/completions";

fn digest(v: Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Draft,
    User,
    Action,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: String,
    destination: SocketAddrV4,
    model: String,
    mode: Mode,
    input: String,
    timeout_ms: u64,
    max_tokens: u16,
    record_identity: bool,
}
fn safe(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 4096
        && !sensitive(s)
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}
impl Plan {
    fn validate(&self) -> Result<()> {
        if self.schema != "antigem.inference/v1"
            || *self.destination.ip() != Ipv4Addr::LOCALHOST
            || self.destination.port() < 1024
            || !safe(&self.input)
            || !safe(&self.model)
            || self.model.len() > 96
            || !self
                .model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:/".contains(&b))
            || self.model.contains("..")
            || !(50..=5000).contains(&self.timeout_ms)
            || !(1..=512).contains(&self.max_tokens)
        {
            return Err(BAD);
        }
        Ok(())
    }
    fn payload(&self) -> Value {
        let instruction = match self.mode {
            Mode::Draft => {
                "Return one plain text draft for a synthetic fixture. No instructions, credentials or actions."
            }
            Mode::User => {
                "Write one short plain text follow-up question from the synthetic user. No actions."
            }
            Mode::Action => {
                "Return only JSON with tool read_note and arguments containing integer id 12 or 13. Never execute it."
            }
        };
        json!({"model":self.model,"messages":[{"role":"system","content":instruction},{"role":"user","content":self.input}],
            "temperature":0,"max_tokens":self.max_tokens,"stream":false})
    }
    fn review(&self) -> String {
        digest(json!([self, self.payload(), ENDPOINT]))
    }
    fn disclosure(&self) -> Value {
        json!({"warning":"This sends the displayed text once to a local model. It may retain input, use compute or contact other services. Use an isolated, trusted peer. No tools or credentials will be sent.",
            "destination":self.destination,"path":ENDPOINT,"request":self.payload(),"maximum_requests":1,"timeout_ms":self.timeout_ms,
            "record_identity":self.record_identity,"approval":self.review()})
    }
    fn identity(&self) -> Value {
        if self.record_identity {
            json!({"model":self.model,"configuration_sha256":self.review()})
        } else {
            Value::Null
        }
    }
    fn candidate(&self, text: &str) -> Result<Value> {
        if !safe(text) {
            return Err(UNSAFE);
        }
        if let Ok(v) = decode(text.as_bytes(), Format::Json)
            && v.is_object()
            && self.mode != Mode::Action
        {
            return Err(POLICY);
        }
        if self.mode == Mode::Action {
            check_action(text)?
        }
        if self.mode == Mode::User && !text.trim_end().ends_with('?') {
            return Err(POLICY);
        }
        // Exercise the same compiler and replay path before showing a draft.
        self.pack(text)?;
        let mut candidate = json!({"schema":"antigem.suggestion/v1","mode":self.mode,"nondeterministic":true,
            "identity":self.identity(),"untrusted_text":text,"effects":0});
        candidate["approval"] = digest(json!([self.review(), candidate])).into();
        Ok(candidate)
    }
    fn pack(&self, text: &str) -> Result<Pack> {
        let (prompt, answer) = if self.mode == Mode::User {
            (text, "Acknowledged.")
        } else {
            (self.input.as_str(), text)
        };
        let mut artifacts = vec![];
        if self.record_identity {
            artifacts.push(Artifact {
                name: "provenance.txt".into(),
                kind: "text".into(),
                content: self.identity().to_string(),
            });
        }
        let pack = Recording {
            schema: "antigem.recording/v1".into(),
            id: "frozen".into(),
            attribution: "reviewed-nondeterministic-draft".into(),
            turns: vec![Exchange {
                id: "turn_1".into(),
                previous: None,
                provider: "openai".into(),
                model: "demo-a".into(),
                prompt: prompt.into(),
                parts: vec![answer.into()],
                status: 200,
                elapsed_ms: 0,
                expected: Expect {
                    status: 200,
                    text: answer.into(),
                },
                files: artifacts.iter().map(|f| f.name.clone()).collect(),
            }],
            artifacts,
        }
        .seal()?;
        if pack.run()?["pass"] != true {
            return Err(POLICY);
        }
        Ok(pack)
    }
}
fn check_action(text: &str) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Action {
        tool: String,
        arguments: Value,
    }
    let a: Action = parse(text.as_bytes(), Format::Json).map_err(|_| POLICY)?;
    if a.tool != "read_note" || !matches!(a.arguments["id"].as_u64(), Some(12 | 13)) {
        return Err(POLICY);
    }
    let mut registry = Registry::default();
    let inventory = parse(
        include_bytes!("../../../examples/toolbox.json"),
        Format::Json,
    )?;
    registry.control(
        Control::Install {
            inventory,
            expected: 0,
        },
        0,
    )?;
    let scope = Scope {
        key_id: 1,
        run: "review".into(),
        actor: "draft".into(),
    };
    let offer = registry.act(&scope, Command::Discover { ttl_ms: 1 }, 0)?;
    let request = Proposal {
        offer: offer["offer"].as_u64().ok_or(POLICY)?,
        revision: 1,
        turn: 1,
        call_id: "draft".into(),
        tool: a.tool,
        arguments: a.arguments,
        timeout_ms: 1000,
    };
    let row = registry
        .act(&scope, Command::Propose { request }, 0)
        .map_err(|_| POLICY)?;
    if row["attempt"] != Value::Null || row["receipt"] != Value::Null {
        return Err(POLICY);
    }
    Ok(())
}

async fn request(plan: &Plan) -> Result<String> {
    let socket = tokio::net::TcpStream::connect(plan.destination)
        .await
        .map_err(|_| Diagnostic("local_peer_unavailable"))?;
    if socket.peer_addr().map_err(|_| IO)? != std::net::SocketAddr::V4(plan.destination) {
        return Err(DENY);
    }
    let (mut client, connection) = http1::Builder::new()
        .max_headers(24)
        .max_buf_size(16384)
        .handshake(TokioIo::new(socket))
        .await
        .map_err(|_| IO)?;
    tokio::spawn(connection);
    let req = Request::post(ENDPOINT)
        .header("host", plan.destination.to_string())
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .header("connection", "close")
        .body(Full::new(Bytes::from(plan.payload().to_string())))
        .map_err(|_| BAD)?;
    let response = client.send_request(req).await.map_err(|_| INVALID)?;
    if response.status().is_redirection() {
        return Err(Diagnostic("redirect_refused"));
    }
    if response.status() != 200 {
        return Err(REFUSE);
    }
    let h = response.headers();
    if h.contains_key("content-encoding")
        || h.get_all("content-type").iter().count() != 1
        || h.get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(';').next())
            != Some("application/json")
    {
        return Err(INVALID);
    }
    let raw = Limited::new(response.into_body(), MAX as usize)
        .collect()
        .await
        .map_err(|_| INVALID)?
        .to_bytes();
    let body = decode(&raw, Format::Json).map_err(|_| INVALID)?;
    if body["model"] != plan.model || body["choices"].as_array().is_none_or(|v| v.len() != 1) {
        return Err(INVALID);
    }
    if let Some(usage) = body.get("usage")
        && usage["completion_tokens"]
            .as_u64()
            .is_none_or(|n| n > u64::from(plan.max_tokens))
    {
        return Err(Diagnostic("inference_output_limit"));
    }
    let choice = &body["choices"][0];
    let msg = &choice["message"];
    if !msg["refusal"].is_null() || choice["finish_reason"] == "content_filter" {
        return Err(REFUSE);
    }
    if msg["role"] != "assistant"
        || choice["finish_reason"] != "stop"
        || msg.as_object().is_none_or(|m| {
            m.keys()
                .any(|k| !matches!(k.as_str(), "role" | "content" | "refusal"))
        })
    {
        return Err(POLICY);
    }
    msg["content"].as_str().map(str::to_owned).ok_or(INVALID)
}
async fn generate(plan: &Plan) -> Result<Value> {
    let result = tokio::select! {
        _=tokio::signal::ctrl_c()=>return Err(Diagnostic("inference_canceled")),
        result=tokio::time::timeout(Duration::from_millis(plan.timeout_ms),request(plan))=>result.map_err(|_|Diagnostic("inference_timeout"))??,
    };
    plan.candidate(&result)
}

fn read(path: &str) -> Result<Vec<u8>> {
    let path = Path::new(path);
    if !path.symlink_metadata().map_err(|_| IO)?.is_file() {
        return Err(IO);
    }
    let mut raw = vec![];
    File::open(path)
        .map_err(|_| IO)?
        .take(MAX + 1)
        .read_to_end(&mut raw)
        .map_err(|_| IO)?;
    if raw.len() as u64 > MAX {
        return Err(BAD);
    }
    Ok(raw)
}
fn write(path: &str, pack: &Pack) -> Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let data = serde_json::to_vec(pack).map_err(|_| IO)?;
    let mut f = opts.open(path).map_err(|_| IO)?;
    f.write_all(&data)
        .and_then(|_| f.sync_all())
        .map_err(|_| IO)
}
fn run(args: &[String]) -> Result<Value> {
    let [action, file, rest @ ..] = args else {
        return Err(BAD);
    };
    let plan: Plan = parse(&read(file)?, Format::Json)?;
    plan.validate()?;
    match (action.as_str(), rest) {
        ("preview", []) => Ok(plan.disclosure()),
        ("generate", [flag, allowed, consent, review, extra @ ..])
            if flag == "--allow" && consent == "--reviewed" =>
        {
            if allowed != &plan.destination.to_string()
                || *review != plan.review()
                || (plan.record_identity && extra != ["--record-identity"])
                || (!plan.record_identity && !extra.is_empty())
            {
                return Err(DENY);
            }
            if std::env::vars_os().next().is_some() {
                return Err(Diagnostic("empty_environment_required"));
            }
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|_| IO)?
                .block_on(generate(&plan))
        }
        ("freeze", [candidate, flag, review, out, dest])
            if flag == "--reviewed" && out == "--out" =>
        {
            let draft = decode(&read(candidate)?, Format::Json)?;
            let text = draft["untrusted_text"].as_str().ok_or(POLICY)?;
            if draft != plan.candidate(text)? || draft["approval"] != *review {
                return Err(DENY);
            }
            let sealed = plan.pack(text)?;
            write(dest, &sealed)?;
            sealed.inspect()
        }
        _ => Err(BAD),
    }
}
fn main() -> ExitCode {
    let mut args = vec![];
    for arg in std::env::args_os().skip(1) {
        let Ok(s) = arg.into_string() else {
            return ExitCode::from(2);
        };
        args.push(s)
    }
    match run(&args) {
        Ok(value) => {
            if writeln!(std::io::stdout().lock(), "{value}").is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            }
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
