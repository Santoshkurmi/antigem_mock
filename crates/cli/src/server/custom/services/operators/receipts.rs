//! In-memory, generation-bound retry records. Never retain operation bodies,
//! tickets, result values or a previous delegate's private job identifiers.
use super::*;
use http_body_util::BodyExt;

#[derive(Default)]
pub(super) struct Log {
    ids: BTreeMap<String, Value>,
    ordered: Vec<String>,
}

impl Access {
    pub(super) fn log(&mut self, name: &str, generation: u64) -> Result<&mut Log> {
        if name == "owner" && generation == 0 {
            return Ok(&mut self.owner);
        }
        self.grants
            .get_mut(name)
            .filter(|g| g.generation == generation && g.until > Instant::now())
            .map(|g| &mut g.log)
            .ok_or(DENY)
    }
}
impl Log {
    pub(super) fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub(super) fn view(&self, id: Option<&str>) -> Value {
        if let Some(id) = id {
            return json!(self.ids.get(id).into_iter().collect::<Vec<_>>());
        }
        json!(
            self.ordered
                .iter()
                .rev()
                .take(32)
                .map(|id| &self.ids[id])
                .collect::<Vec<_>>()
        )
    }
    pub(super) fn check(&self, id: &str, op: &Value) -> Result<Option<Reply>> {
        if !safe(id) || op["action"].as_str().and_then(permission).is_none() {
            return Err(INVALID);
        }
        if let Some(row) = self.ids.get(id) {
            if row["digest"] != hash(op.to_string().as_bytes()) {
                return Err(CONFLICT);
            }
            let Some(status) = row["status"].as_u64() else {
                return Err(Diagnostic("operation_in_progress"));
            };
            let mut reply = json!({"duplicate":true,"receipt":row});
            if status >= 400 {
                reply["error"] = json!({"code":"prior_operation_failed"})
            }
            return Ok(Some(json_reply(status as u16, reply)));
        }
        if self.ids.len() >= 512 {
            return Err(LIMIT);
        }
        Ok(None)
    }
    pub(super) fn reserve(&mut self, id: &str, op: &Value) {
        self.ids.insert(
            id.to_owned(),
            json!({"operation_id":id,"action":op["action"],
            "digest":hash(op.to_string().as_bytes()),"status":null}),
        );
        self.ordered.push(id.to_owned());
    }
    pub(super) fn finish(&mut self, id: &str, status: u16, job: Option<u64>) {
        if let Some(row) = self.ids.get_mut(id) {
            row["status"] = json!(status);
            if let Some(job) = job {
                row["job"] = json!(job)
            }
        }
    }
}

// Only these bounded, non-streaming JSON handlers return a recoverable job ID.
pub(super) async fn job_id(op: &Value, reply: Reply) -> (Reply, Option<u64>) {
    if !reply.status().is_success()
        || !matches!(
            op["action"].as_str(),
            Some(
                "client_suite_run"
                    | "client_collection_run"
                    | "client_collection_rerun"
                    | "client_collection_resume"
            )
        )
    {
        return (reply, None);
    }
    let status = reply.status().as_u16();
    let Ok(body) = reply.into_body().collect().await else {
        return (error(500, "result_unavailable"), None);
    };
    let Ok(value) = serde_json::from_slice::<Value>(&body.to_bytes()) else {
        return (error(500, "result_unavailable"), None);
    };
    let job = value["id"].as_u64();
    (json_reply(status, value), job)
}
