//! Local-only convenience client. Never follow redirects, guess a host or use a proxy.
use mock_core::{Diagnostic, Result};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, Read, Write},
    process::ExitCode,
    time::Duration,
};

const BAD: Diagnostic = Diagnostic("invalid_ready_file");
const IO: Diagnostic = Diagnostic("local_request_failed");
const USAGE: Diagnostic = Diagnostic("usage_ask_or_api");
fn bounded(reader: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| IO)?;
    if bytes.len() as u64 > limit {
        return Err(Diagnostic("client_size_limit"));
    }
    Ok(bytes)
}
fn document(path: &str) -> Result<Value> {
    let file = File::open(path).map_err(|_| BAD)?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(BAD);
    }
    serde_json::from_slice(&bounded(file, 4096)?).map_err(|_| BAD)
}
fn endpoint(url: &str) -> bool {
    url.strip_prefix("http://127.0.0.1:")
        .is_some_and(|s| s.parse::<u16>().is_ok_and(|n| n > 0 && n.to_string() == s))
}
fn body(arg: &str) -> Result<Vec<u8>> {
    let bytes = if arg == "-" {
        bounded(io::stdin(), 1 << 20)?
    } else if let Some(file) = arg.strip_prefix('@') {
        bounded(File::open(file).map_err(|_| IO)?, 1 << 20)?
    } else {
        bounded(arg.as_bytes(), 1 << 20)?
    };
    serde_json::from_slice::<Value>(&bytes).map_err(|_| Diagnostic("invalid_json"))?;
    Ok(bytes)
}
pub fn run(args: &[String]) -> Result<ExitCode> {
    let mut expanded;
    let implicit = match args {
        [op, _] if op == "ask" => true,
        [op, _, option] if op == "ask" && option == "--json" => true,
        [op, method, ..] if op == "api" => {
            matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE")
        }
        _ => false,
    };
    let args = if implicit {
        expanded = args.to_vec();
        expanded.insert(1, antigem_mock::local_session::default_ready()?);
        &expanded[..]
    } else {
        args
    };
    let (ready, method, path, bytes, plain) = match args {
        [op, ready, text, rest @ ..] if op == "ask" && (rest.is_empty() || rest == ["--json"]) => (
            ready,
            "POST",
            "/openai/v1/chat/completions",
            json!({"model":"demo-a","messages":[{"role":"user","content":text}]})
                .to_string()
                .into_bytes(),
            rest.is_empty(),
        ),
        [op, ready, method, path, rest @ ..] if op == "api" => {
            let bytes = match (method.as_str(), rest) {
                ("GET" | "DELETE", []) => vec![],
                ("POST" | "PUT" | "PATCH", []) => b"{}".to_vec(),
                ("POST" | "PUT" | "PATCH" | "DELETE", [arg]) => body(arg)?,
                _ => return Err(USAGE),
            };
            (ready, method.as_str(), path.as_str(), bytes, false)
        }
        _ => return Err(USAGE),
    };
    let mut response = request(ready, method, path, &bytes, None)?;
    let status = response.status();
    let mut stdout = io::stdout().lock();
    if plain && status.is_success() {
        let value: Value =
            serde_json::from_slice(&bounded(response.body_mut().as_reader(), 1 << 20)?)
                .map_err(|_| IO)?;
        writeln!(
            stdout,
            "{}",
            value["choices"][0]["message"]["content"]
                .as_str()
                .ok_or(IO)?
        )
        .map_err(|_| IO)?;
    } else {
        io::copy(&mut response.body_mut().as_reader(), &mut stdout).map_err(|_| IO)?;
    }
    Ok(if status.is_success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

#[test]
fn exact_loopback_only() {
    assert!(endpoint("http://127.0.0.1:9090"));
    for s in [
        "http://127.0.0.1:0",
        "http://127.0.0.1:89@remote",
        "http://localhost:123",
        "http://127.0.0.1:1/",
    ] {
        assert!(!endpoint(s));
    }
}

fn request(
    ready: &str,
    method: &str,
    path: &str,
    bytes: &[u8],
    pinned: Option<&str>,
) -> Result<ureq::http::Response<ureq::Body>> {
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains(['#', '\\'])
        || !path.bytes().all(|c| c.is_ascii_graphic())
    {
        return Err(USAGE);
    }
    let info = document(ready)?;
    let data = info["data"].as_str().ok_or(BAD)?;
    let control = info["control"].as_str().ok_or(BAD)?;
    if info["ready"] != true || !endpoint(data) || !endpoint(control) || data == control {
        return Err(BAD);
    }
    let owner = path.starts_with("/control/v1/");
    let (url, key, prefix) = if owner {
        (control, "owner", "mock-owner-")
    } else {
        (data, "test", "mock-test-")
    };
    let keys = document(info["credentials"].as_str().ok_or(BAD)?)?;
    let instance = info["instance"].as_str().ok_or(BAD)?;
    if pinned.is_some_and(|id| id != instance)
        || !instance.starts_with("instance-")
        || keys["instance"] != instance
    {
        return Err(BAD);
    }
    let token = keys[key].as_str().ok_or(BAD)?;
    if !token
        .strip_prefix(prefix)
        .is_some_and(|s| s.len() == 48 && s.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(BAD);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut health = agent.get(format!("{url}/health")).call().map_err(|_| IO)?;
    if health.status() != 200
        || serde_json::from_slice::<Value>(&bounded(health.body_mut().as_reader(), 4096)?)
            .map_err(|_| BAD)?["instance"]
            != instance
    {
        return Err(BAD);
    }
    let address = format!("{url}{path}");
    let auth = format!("Bearer {token}");
    let response = match method {
        "GET" => agent.get(address).header("Authorization", auth).call(),
        "DELETE" if bytes.is_empty() => agent.delete(address).header("Authorization", auth).call(),
        _ => match method {
            "PUT" => agent.put(address),
            "PATCH" => agent.patch(address),
            "DELETE" => agent.delete(address).force_send_body(),
            _ => agent.post(address),
        }
        .header("Authorization", auth)
        .header("Content-Type", "application/json")
        .send(bytes),
    }
    .map_err(|_| IO)?;
    let status = response.status();
    if status.is_redirection() {
        return Err(Diagnostic("unexpected_redirect"));
    }
    Ok(response)
}

pub fn service_instance(ready: &str) -> Result<String> {
    document(ready)?["instance"]
        .as_str()
        .map(str::to_owned)
        .ok_or(BAD)
}

pub fn service_control(ready: &str, pin: &str, command: &Value) -> Result<(bool, Value)> {
    let mut response = request(
        ready,
        "POST",
        if command.get("command").is_some() {
            "/control/v1/service-operators"
        } else if command["action"]
            .as_str()
            .is_some_and(|op| op.starts_with("project_"))
        {
            "/control/v1/service-files"
        } else if command["action"]
            .as_str()
            .is_some_and(|op| op.starts_with("client_"))
        {
            "/control/v1/service-client"
        } else if command["action"]
            .as_str()
            .is_some_and(|op| op.starts_with("journey_"))
        {
            "/control/v1/service-journeys"
        } else if command["action"]
            .as_str()
            .is_some_and(|op| op.starts_with("job_"))
        {
            "/control/v1/service-jobs"
        } else if command["action"]
            .as_str()
            .is_some_and(|op| op.starts_with("script_"))
        {
            "/control/v1/service-scripts"
        } else if command["action"]
            .as_str()
            .is_some_and(|op| matches!(op, "provision" | "revoke" | "revoke_issuer" | "identities"))
        {
            "/control/v1/service-identities"
        } else {
            "/control/v1/services"
        },
        command.to_string().as_bytes(),
        Some(pin),
    )?;
    let ok = response.status().is_success();
    let result = serde_json::from_slice(&bounded(response.body_mut().as_reader(), 1 << 20)?)
        .map_err(|_| IO)?;
    Ok((ok, result))
}
