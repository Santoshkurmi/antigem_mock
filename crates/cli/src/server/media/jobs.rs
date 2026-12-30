use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Batch,
    Video,
    Predict,
}
#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Fault {
    #[default]
    None,
    Render,
    Delivery,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Spec {
    request: String,
    kind: Kind,
    ttl_ms: u64,
    #[serde(default)]
    fault: Fault,
    #[serde(default)]
    files: Vec<String>,
}
#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Queued,
    Processing,
    Completed,
    Failed,
    Canceled,
}
use Status::*;
pub(super) struct Job {
    spec: Spec,
    start: u64,
    carried: u64,
    expires: u64,
    status: Status,
    output: Option<String>,
    delivered: bool,
    tries: u8,
}
impl Job {
    fn live(&self) -> bool {
        matches!(self.status, Queued | Processing)
    }
    pub fn references(&self, id: &str) -> bool {
        self.live() && self.spec.files.iter().any(|k| k == id)
    }
    fn view(&self, id: &str, b: &Bucket, q: &Request<'_>) -> Value {
        let output = self
            .output
            .as_ref()
            .and_then(|f| b.files.get(f).map(|v| v.info(f, q.host)));
        json!({"id":id,"kind":self.spec.kind,"status":self.status,"attempt":self.tries,"done":!self.live(),
            "expires_ms":self.expires,"delivery":if self.delivered{"delivered"}else if self.live(){"pending"}else{"failed"},
            "output":output,"preview":(self.status==Processing&&self.spec.kind!=Kind::Batch).then(||STANDARD.encode(PREVIEW))})
    }
}
fn notify(inbox: &mut BTreeMap<String, Value>, id: &str, job: &mut Job) {
    let event = format!("event-{id}-{}", job.tries);
    inbox.entry(event.clone()).or_insert_with(
        || json!({"event_id":event,"job_id":id,"attempt":job.tries,"status":job.status}),
    );
    job.delivered = true;
}
impl Bucket {
    pub(super) fn refresh(&mut self, now: u64) {
        self.files.retain(|_, f| f.expires > now);
        self.cache
            .retain(|_, (id, until)| *until > now && self.files.contains_key(id));
        self.jobs.retain(|_, j| j.expires > now);
        self.inbox.retain(|_, event| {
            event["job_id"]
                .as_str()
                .is_some_and(|id| self.jobs.contains_key(id))
        });
        let due: Vec<_> = self
            .jobs
            .iter()
            .filter(|(_, j)| j.live() && now + j.carried >= j.start + 10)
            .map(|(id, _)| id.clone())
            .collect();
        for id in due {
            let mut job = self.jobs.remove(&id).expect("known job");
            job.status = Processing;
            if now + job.carried >= job.start + 100 {
                let output = format!("output-{id}");
                job.status = Failed;
                if (job.spec.fault != Fault::Render || job.tries > 1)
                    && job.spec.files.iter().all(|f| self.files.contains_key(f))
                {
                    let (mime, data) = match job.spec.kind {
                        Kind::Batch => {
                            let mut lines = String::new();
                            for file in &job.spec.files {
                                let content = &self.files[file].data;
                                let row = json!({"file_id":file,"bytes":content.len(),"sha256":format!("{:x}",Sha256::digest(content))});
                                lines.push_str(&row.to_string());
                                lines.push('\n');
                            }
                            ("application/x-ndjson", Bytes::from(lines))
                        }
                        Kind::Video => ("video/webm", Bytes::from_static(VIDEO)),
                        Kind::Predict => ("image/png", Bytes::from_static(CHART)),
                    };
                    if self.put(output.clone(), mime, data, job.expires).is_ok() {
                        job.status = Completed;
                        job.output = Some(output)
                    }
                }
                if job.spec.fault != Fault::Delivery {
                    notify(&mut self.inbox, &id, &mut job)
                }
            }
            self.jobs.insert(id, job);
        }
    }
    pub(super) fn start(&mut self, spec: Spec, seq: u64, now: u64) -> Result<String> {
        if !safe(&spec.request)
            || !(1..=60000).contains(&spec.ttl_ms)
            || spec.files.len() > 8
            || spec.files.is_empty() == (spec.kind == Kind::Batch)
        {
            return Err(BAD);
        }
        if let Some((id, old)) = self
            .jobs
            .iter()
            .find(|(_, j)| j.spec.request == spec.request)
        {
            return if old.spec == spec {
                Ok(id.clone())
            } else {
                Err(CONFLICT)
            };
        }
        if self.jobs.len() >= 32 {
            return Err(LIMIT);
        }
        if spec.files.iter().any(|k| !self.files.contains_key(k)) {
            return Err(MISSING);
        }
        let id = format!("job-{seq}");
        self.jobs.insert(
            id.clone(),
            Job {
                start: now,
                carried: 0,
                expires: now + spec.ttl_ms,
                spec,
                status: Queued,
                output: None,
                delivered: false,
                tries: 1,
            },
        );
        Ok(id)
    }
}
pub(super) fn handle(b: &mut Bucket, q: &Request<'_>, path: &str) -> Result<Reply> {
    if path == "inbox" && q.head.method == "GET" {
        return Ok(json_reply(
            200,
            json!({"events":b.inbox.values().collect::<Vec<_>>()}),
        ));
    }
    if path == "jobs" && q.post() {
        let spec = mock_core::parse(q.data, Format::Json)?;
        let id = b.start(spec, q.seq, q.now)?;
        return Ok(json_reply(200, b.jobs[&id].view(&id, b, q)));
    }
    let path = path.strip_prefix("jobs/").ok_or(MISSING)?;
    let (id, verb) = path.split_once('/').unwrap_or((path, ""));
    let j = b.jobs.get_mut(id).ok_or(MISSING)?;
    if q.post() {
        q.json(&[])?;
    }
    match (q.head.method.as_str(), verb) {
        ("GET", "") => {}
        ("POST", "cancel") if j.live() => {
            j.status = Canceled;
            notify(&mut b.inbox, id, j)
        }
        ("POST", "retry") if j.status == Failed && j.tries == 1 => {
            j.start = q.now;
            j.carried = 0;
            j.tries += 1;
            j.status = Queued;
            j.delivered = false;
        }
        ("POST", "redeliver") if !j.live() => notify(&mut b.inbox, id, j),
        ("POST", "cancel" | "retry" | "redeliver") => return Err(CONFLICT),
        _ => return Err(MISSING),
    }
    Ok(json_reply(200, b.jobs[id].view(id, b, q)))
}
pub(super) fn checkpoint(b: &Bucket, id: &str, now: u64) -> Result<Value> {
    let job = b.jobs.get(id).ok_or(MISSING)?;
    if !job.live() || job.spec.kind == Kind::Batch || job.tries != 1 {
        return Err(CONFLICT);
    }
    let data =
        json!({"schema":"antigem.media-job/v1","age":now+job.carried-job.start,"spec":job.spec});
    Ok(json!({"snapshot":data,"digest":format!("{:x}",Sha256::digest(data.to_string()))}))
}
pub(super) fn restore(b: &mut Bucket, packet: Value, seq: u64, now: u64) -> Result<Value> {
    let v = &packet["snapshot"];
    if v["schema"] != "antigem.media-job/v1"
        || packet["digest"] != format!("{:x}", Sha256::digest(v.to_string()))
    {
        return Err(BAD);
    }
    let spec: Spec = serde_json::from_value(v["spec"].clone()).map_err(|_| BAD)?;
    let age = v["age"]
        .as_u64()
        .filter(|age| *age < 100 && *age < spec.ttl_ms)
        .ok_or(BAD)?;
    if spec.kind == Kind::Batch || b.jobs.values().any(|j| j.spec.request == spec.request) {
        return Err(CONFLICT);
    }
    let id = b.start(spec, seq, now)?;
    let job = b.jobs.get_mut(&id).unwrap();
    job.expires -= age;
    job.carried = age;
    Ok(json!({"id":id,"restored":true}))
}

pub(super) fn predict(b: &mut Bucket, q: &Request<'_>, path: &str) -> Result<Reply> {
    if q.post()
        && matches!(
            path,
            "models/chart:predict" | "models/chart:predictLongRunning"
        )
    {
        let v = q.json(&["instances", "request"])?;
        if v["instances"] != json!([{"prompt":"chart"}]) {
            return Err(BAD);
        }
        if path.ends_with(":predict") {
            if v.get("request").is_some() {
                return Err(BAD);
            }
            return Ok(json_reply(
                200,
                json!({"predictions":[{"bytesBase64Encoded":STANDARD.encode(CHART),"mimeType":"image/png"}]}),
            ));
        }
        let spec = Spec {
            request: v["request"].as_str().ok_or(BAD)?.into(),
            kind: Kind::Predict,
            files: vec![],
            fault: Fault::None,
            ttl_ms: 60000,
        };
        let id = b.start(spec, q.seq, q.now)?;
        return Ok(json_reply(
            200,
            json!({"name":format!("operations/{id}"),"done":!b.jobs[&id].live()}),
        ));
    }
    if q.head.method != "GET" {
        return Err(MISSING);
    }
    let id = path.strip_prefix("operations/").ok_or(MISSING)?;
    let job = b
        .jobs
        .get(id)
        .filter(|j| j.spec.kind == Kind::Predict)
        .ok_or(MISSING)?;
    let mut out = json!({"name":path,"done":!job.live()});
    if !job.live() {
        if job.status == Completed {
            let file = job.output.as_deref().ok_or(MISSING)?;
            out["response"] = b.files.get(file).ok_or(MISSING)?.info(file, q.host);
        } else {
            out["error"] = json!({"code":13,"message":"prediction failed"})
        }
    }
    Ok(json_reply(200, out))
}
