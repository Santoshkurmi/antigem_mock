//! Explicit opt-in disposable workspaces. The HTTP server never dispatches here.
mod files;
mod plan;
mod sandbox;
mod worker;
use mock_core::{Diagnostic, Result};
use plan::{Action, Fault, Plan, Request};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::Write, process::ExitCode};
const BAD: Diagnostic = Diagnostic("invalid_workspace_job");
const HOST: Diagnostic = Diagnostic("workspace_isolation_unavailable");
const IO: Diagnostic = Diagnostic("workspace_io");
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn hash(v: &impl Serialize) -> String {
    digest(json!(v).to_string().as_bytes())
}
fn print_value(value: &Value) -> Result<()> {
    writeln!(std::io::stdout().lock(), "{value}").map_err(|_| IO)
}
fn typed<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| BAD)
}

fn inside(role: &str) -> Result<ExitCode> {
    let boundary = sandbox::guard(role != "supervisor")?;
    let input = sandbox::read()?;
    let result = match role {
        "probe" => Ok(json!({"ready":true})),
        "client" => client(input),
        "supervisor" => worker::supervise(input),
        "perform" | "recover" => worker::perform(input, role == "recover"),
        _ => Err(BAD),
    };
    let value = match result {
        Ok(v) => json!({"boundary":boundary,"value":v}),
        Err(e) => json!({"boundary":boundary,"error":e.0}),
    };
    print_value(&value)?;
    Ok(ExitCode::SUCCESS)
}
fn client(input: Value) -> Result<Value> {
    let p: Plan = typed(input["plan"].clone())?;
    let expected = p.review()?;
    let mut requests = vec![];
    for req in &expected {
        requests.push(json!({"id":req.step.id,"actor":p.actor,"request":hash(req)}))
    }
    if let Some(rows) = input.get("reports") {
        let rows = rows.as_array().ok_or(BAD)?;
        if rows.len() != requests.len() {
            return Err(Diagnostic("missing_execution_receipt"));
        }
        let mut grants = std::collections::BTreeSet::new();
        let run = rows[0]["receipt"]["run"].as_str().ok_or(BAD)?;
        for ((req, res), checked) in requests.iter().zip(rows).zip(expected) {
            if req["request"] != res["receipt"]["request"]
                || req["id"] != res["receipt"]["id"]
                || res["receipt"]["before"] != checked.pre
                || res["receipt"]["after"] != checked.post
                || res["receipt"]["actor"] != p.actor
                || res["receipt"]["path"] != checked.step.path
                || res["receipt"]["revision"]
                    != checked.revision + u64::from(checked.step.action != Action::AssertText)
                || res["receipt"]["run"] != run
                || !grants.insert(res["receipt"]["grant"].as_str().ok_or(BAD)?)
                || res["attempts"] != 1
                || res["verified"] != true
                || res["receipt"]["real_file"] != true
            {
                return Err(Diagnostic("receipt_mismatch"));
            }
        }
        return Ok(json!({"accepted":true,"receipts":rows.len()}));
    }
    Ok(json!({"requests":requests}))
}
fn probe() -> Result<Value> {
    let probe = sandbox::launch("probe", &json!({})).map_err(|_| HOST)?;
    let worker = sandbox::launch("supervisor", &json!({"probe":true})).map_err(|_| HOST)?;
    if probe["value"]["ready"] != true
        || worker["value"]["ready"] != true
        || worker["value"]["boundary"]["seccomp"] != true
    {
        return Err(HOST);
    }
    Ok(
        json!({"available":true,"mode":"disposable","target":"linux-x86_64","client":probe["boundary"],
        "worker":worker["value"]["boundary"],"supervisor":worker["boundary"],"host_mounts_writable":0,"jobs_created":0}),
    )
}
fn execute(p: &Plan, cancel: Option<&str>) -> Result<Value> {
    if cancel.is_some_and(|id| !p.steps.iter().any(|s| s.id == id)) {
        return Err(BAD);
    }
    let _ = probe()?;
    let client = sandbox::launch("client", &json!({"plan":p}))?;
    if !client["value"]["requests"].is_array() {
        return Err(HOST);
    }
    let job = sandbox::launch(
        "supervisor",
        &json!({"plan":p,"requests":client["value"]["requests"],"cancel":cancel}),
    )?;
    if !job["value"]["reports"].is_array() {
        return Err(Diagnostic("workspace_stopped_unverified"));
    }
    let mut result = job["value"].clone();
    let accepted = if result["complete"] == true {
        let checked = sandbox::launch("client", &json!({"plan":p,"reports":result["reports"]}))?;
        checked["value"]["accepted"] == true
    } else {
        false
    };
    result["mode"] = "disposable".into();
    result["client_accepted"] = accepted.into();
    result["job"] = p.id.clone().into();
    result["actor"] = p.actor.clone().into();
    result["review_digest"] = hash(p).into();
    result["supervisor_boundary"] = job["boundary"].clone();
    result["client_boundary"] = client["boundary"].clone();
    result["workspace_closed"] = true.into();
    Ok(result)
}
pub(super) fn run(args: &[String]) -> Result<ExitCode> {
    let result = match args {
        [cmd, role] if cmd == "_inside" => return inside(role),
        [cmd] if cmd == "probe" => probe(),
        [cmd, path] if cmd == "preview" => {
            let plan: Plan = typed(crate::packs::read(path)?)?;
            plan.preview()
        }
        [cmd, path, flag, grant, flags @ ..] if cmd == "run" && flag == "--grant" => {
            let plan: Plan = typed(crate::packs::read(path)?)?;
            plan.review()?;
            if &hash(&plan) != grant {
                return Err(Diagnostic("workspace_grant_mismatch"));
            }
            let cancel = match flags {
                [] => None,
                [key, id] if key == "--cancel-before" => Some(id.as_str()),
                _ => return Err(BAD),
            };
            execute(&plan, cancel)
        }
        _ => return Err(Diagnostic("workspace_usage")),
    };
    match result {
        Ok(value) => {
            print_value(&value)?;
            Ok(ExitCode::from(u8::from(value["client_accepted"] == false)))
        }
        Err(e) => {
            print_value(
                &json!({"available":false,"mode":"virtual","reason":e.0,"effect_confirmed":false}),
            )?;
            Ok(ExitCode::from(2))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        serde_json::from_str(include_str!("../../../../examples/workspace.json")).unwrap()
    }
    #[test]
    fn review_is_qualified_and_deterministic() {
        let mut v = sample();
        let p: Plan = typed(v.clone()).unwrap();
        let preview = p.preview().unwrap();
        assert_eq!(p.preview().unwrap(), preview);
        assert_eq!(
            preview["steps"][2]["after_sha256"],
            preview["steps"][0]["before_sha256"]
        );
        assert_eq!(preview["effects"], 0);
        v["actor"] = "other".into();
        assert_ne!(hash(&p), hash(&typed::<Plan>(v.clone()).unwrap()));
        v["steps"][0]["path"] = "../test".into();
        assert!(typed::<Plan>(v).unwrap().review().is_err());
    }
    #[test]
    fn illegal_grants_and_false_success_fail() {
        let mut v = sample();
        assert!(client(json!({"plan":v,"reports":[]})).is_err());
        assert!(
            client(
                json!({"plan":v,"reports":[{"verified":true},{"verified":true},{"verified":true}]})
            )
            .is_err()
        );
        v["steps"][1]["id"] = "correct".into();
        assert!(typed::<Plan>(v).unwrap().review().is_err());
        for path in [
            "",
            "x/.",
            ".hidden",
            "../../foo",
            "/abs",
            "a\\b",
            "foo//bar",
            "a/b/c/d/e",
            "a\nb",
            "Z:relative",
        ] {
            assert!(!plan::path_ok(path))
        }
    }
    #[test]
    fn file_count_and_size_are_bounded() {
        let mut v = sample();
        for i in 2..16 {
            v["files"][format!("item{i}")] = json!("ok");
        }
        assert!(typed::<Plan>(v.clone()).unwrap().review().is_ok());
        v["files"]["extra"] = json!("");
        assert!(typed::<Plan>(v).unwrap().review().is_err());
        let mut other = sample();
        other["files"]["extra"] = json!("a ".repeat(8192));
        assert!(typed::<Plan>(other.clone()).unwrap().review().is_ok());
        other["files"]["extra"] = json!("a ".repeat(8193));
        assert!(typed::<Plan>(other).unwrap().review().is_err())
    }
}
