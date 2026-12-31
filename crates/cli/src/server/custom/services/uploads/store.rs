use super::*;

const MAX_SCOPE: usize = 1 << 20;
const MAX_STORE: usize = 16 << 20;

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(in crate::server::custom::services) struct Owner {
    service: String,
    key: u64,
    run: String,
    actor: String,
    subject: Option<String>,
}
impl Owner {
    pub fn in_run(&self, key: u64, run: &str) -> bool {
        self.key == key && self.run == run
    }
    pub fn host(&self) -> u64 {
        self.key
    }
    pub fn new(service: &str, g: &Grant, subject: Option<&str>) -> Self {
        Self {
            service: service.into(),
            key: g.id,
            run: g.hints.run.clone().unwrap_or_default(),
            actor: g.hints.actor.clone().unwrap_or_default(),
            subject: subject.map(String::from),
        }
    }
}

struct Saved {
    expires: u64,
    fingerprint: String,
    files: Vec<Item>,
    modified: bool,
}
#[derive(Default)]
pub(in crate::server::custom::services) struct Store {
    groups: BTreeMap<(Owner, String), Saved>,
}
impl Store {
    pub fn handle(&self, owner: &Owner, operation: &str, index: usize) -> Result<Value> {
        match self.groups.get(&(owner.clone(), operation.into())) {
            Some(saved) => saved
                .files
                .get(index)
                .map(|f| f.meta["id"].clone())
                .ok_or(CONFLICT),
            None => Ok(json!(crate::server::auth::random_id("file-")?)),
        }
    }
    pub fn case_files(&self, key: u64, service: &str, run: &str) -> usize {
        self.groups
            .iter()
            .filter(|((v, _), _)| v.in_run(key, run) && v.service == service)
            .map(|(_, v)| v.files.len())
            .sum()
    }
    pub fn summary(&self) -> Value {
        let files = self.groups.values().map(|g| g.files.len()).sum::<usize>();
        let bytes = self
            .groups
            .values()
            .flat_map(|g| &g.files)
            .map(|f| f.bytes.len())
            .sum::<usize>();
        json!({"receipts":self.groups.len(),"files":files,"bytes":bytes,"per_key_bytes":MAX_SCOPE,"global_bytes":MAX_STORE})
    }
    pub fn purge(&mut self, key: u64, service: &str, run: &str) -> Value {
        let n = self.groups.len();
        self.groups.retain(|(owner, _), _| {
            owner.key != key || owner.service != service || owner.run != run
        });
        json!({"purged":n-self.groups.len()})
    }
    pub fn sweep(&mut self, now: u64, live: &impl Fn(u64) -> bool) {
        self.groups
            .retain(|(owner, _), s| now < s.expires && live(owner.key));
    }
    pub fn expire(&mut self, now: u64) {
        self.groups.retain(|_, s| now < s.expires);
    }
    fn room(&self, owner: &Owner, add: usize, files: usize, remove: usize) -> Result<()> {
        let (mut total, mut bucket, mut count) = (0, 0, 0);
        for ((key, _), saved) in &self.groups {
            let bytes = saved.files.iter().map(|f| f.bytes.len()).sum::<usize>();
            total += bytes;
            if key.key == owner.key {
                bucket += bytes;
                count += saved.files.len();
            }
        }
        if total + add > MAX_STORE + remove
            || bucket + add > MAX_SCOPE + remove
            || count + files > 64
            || files > 0 && self.groups.len() >= 256
        {
            return Err(LIMIT);
        }
        Ok(())
    }
    pub fn publish(
        &mut self,
        owner: Owner,
        request: &Parts,
        batch: Batch,
        now: u64,
    ) -> Result<String> {
        let fingerprint = hash(
            json!([
                request.method.as_str(),
                request.uri.to_string(),
                request
                    .headers
                    .get("content-type")
                    .and_then(|v| v.to_str().ok()),
                batch.fingerprint
            ])
            .to_string()
            .as_bytes(),
        );
        let key = (owner, batch.operation.clone());
        if let Some(saved) = self.groups.get(&key) {
            if saved.fingerprint != fingerprint || saved.modified {
                return Err(CONFLICT);
            }
            return Ok(batch.operation);
        }
        let total = batch.files.iter().map(|item| item.bytes.len()).sum();
        self.room(&key.0, total, batch.files.len(), 0)?;
        self.groups.insert(
            key,
            Saved {
                expires: now.saturating_add(batch.ttl),
                fingerprint,
                files: batch.files,
                modified: false,
            },
        );
        Ok(batch.operation)
    }
    pub fn request(
        &mut self,
        owner: &Owner,
        path: &str,
        head: &Parts,
        bytes: &[u8],
    ) -> Result<Reply> {
        if head.uri.query().is_some()
            || head.headers.contains_key("content-encoding")
            || head.method != "PUT" && !bytes.is_empty()
        {
            return Err(BAD);
        }
        if path.is_empty() && head.method == "DELETE" {
            let n = self.groups.len();
            self.groups.retain(|(peer, _), _| peer != owner);
            return Ok(json_reply(200, json!({"purged":n-self.groups.len()})));
        }
        if let Some(op) = path.strip_prefix("receipts/")
            && head.method == "GET"
        {
            let saved = self.groups.get(&(owner.clone(), op.into())).ok_or(MISS)?;
            return Ok(json_reply(
                200,
                json!({"expires_ms":saved.expires,"modified":saved.modified,
                "files":saved.files.iter().map(|f|&f.meta).collect::<Vec<_>>()}),
            ));
        }
        let (key, index) = self
            .groups
            .iter()
            .filter(|((key, _), _)| key == owner)
            .find_map(|(key, saved)| {
                saved
                    .files
                    .iter()
                    .position(|f| f.meta["id"] == path)
                    .map(|i| (key.clone(), i))
            })
            .ok_or(MISS)?;
        let item = &self.groups[&key].files[index];
        match head.method.as_str() {
            "GET" => Response::builder()
                .status(200)
                .header("content-type", "application/octet-stream")
                .header("content-disposition", "attachment")
                .header("x-content-type-options", "nosniff")
                .header("content-security-policy", "sandbox; default-src 'none'")
                .header("cache-control", "no-store")
                .body(full(item.bytes.clone()))
                .map_err(|_| BAD),
            "PUT" => {
                if head.headers.get_all("content-type").iter().count() != 1 {
                    return Err(http::MEDIA);
                }
                let mime = head.headers["content-type"].to_str().map_err(|_| BAD)?;
                if item.meta["declared"] != mime {
                    return Err(http::MEDIA);
                }
                let mut meta = inspect(bytes, mime)?;
                for k in ["id", "field", "name", "index"] {
                    meta[k] = item.meta[k].clone()
                }
                self.room(owner, bytes.len(), 0, item.bytes.len())?;
                let record = self.groups.get_mut(&key).ok_or(MISS)?;
                record.modified = true;
                record.files[index] = Item {
                    meta: meta.clone(),
                    bytes: Bytes::copy_from_slice(bytes),
                };
                Ok(json_reply(200, meta))
            }
            "DELETE" => {
                let record = self.groups.get_mut(&key).ok_or(MISS)?;
                record.modified = true;
                record.files.remove(index);
                Ok(json_reply(200, json!({"deleted":true})))
            }
            _ => Err(http::METHOD),
        }
    }
}
