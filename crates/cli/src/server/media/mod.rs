//! Volatile synthetic assets. No path extraction, URL requests or callbacks.
mod files;
mod jobs;
use super::{
    State,
    auth::{Grant, Scope},
    routes::{Reply, error, full, json_reply},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use hyper::{Response, body::Bytes, http::request::Parts};
use mock_core::{Diagnostic, Format, Result, decode, session::name};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const CHART: &[u8] = include_bytes!("../../../../../fixtures/media/chart-64x48.png");
const PREVIEW: &[u8] = include_bytes!("../../../../../fixtures/media/chart-16x12.png");
const EDIT: &[u8] = include_bytes!("../../../../../fixtures/media/flipped.png");
const VIDEO: &[u8] = include_bytes!("../../../../../fixtures/media/chart.webm");
const SPEECH: &[u8] = include_bytes!("../../../../../fixtures/media/test.wav");
const BAD: Diagnostic = Diagnostic("invalid_media");
const MIME: Diagnostic = Diagnostic("invalid_media_type");
const MISSING: Diagnostic = Diagnostic("media_not_found");
const CONFLICT: Diagnostic = Diagnostic("media_conflict");
const LIMIT: Diagnostic = Diagnostic("media_limit");
const RANGE: Diagnostic = Diagnostic("invalid_range");
const DENIED: Diagnostic = Diagnostic("media_scope");
const IMAGE: &str = "/openai/v1/images/generations";
const EDITS: &str = "/openai/v1/images/edits";
const TTS: &str = "/openai/v1/audio/speech";
const STT: &str = "/openai/v1/audio/transcriptions";
const FILES: &str = "/openai/v1/files";

#[derive(Default)]
struct Bucket {
    files: BTreeMap<String, files::File>,
    cache: BTreeMap<String, (String, u64)>,
    jobs: BTreeMap<String, jobs::Job>,
    inbox: BTreeMap<String, Value>,
}
#[derive(Default)]
pub(super) struct Hub {
    buckets: BTreeMap<u64, Bucket>,
    seq: u64,
}
impl Hub {
    pub(super) fn for_instance(id: &str) -> Self {
        // A new instance at a reused port must not reissue old artifact URLs.
        let seq = id
            .strip_prefix("instance-")
            .and_then(|v| v.get(..15))
            .and_then(|v| u64::from_str_radix(v, 16).ok())
            .unwrap_or(0);
        Self {
            seq,
            ..Self::default()
        }
    }

    pub(super) fn sweep(&mut self, now: u64, keep: impl Fn(u64) -> bool) {
        self.buckets.retain(|id, b| {
            if !keep(*id) {
                return false;
            }
            b.refresh(now);
            !b.files.is_empty() || !b.jobs.is_empty()
        })
    }
    fn bucket(&mut self, key: u64, now: u64) -> Result<&mut Bucket> {
        if self.buckets.len() >= 8 && !self.buckets.contains_key(&key) {
            return Err(LIMIT);
        }
        let b = self.buckets.entry(key).or_default();
        b.refresh(now);
        Ok(b)
    }
    fn next(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }
}
fn safe(id: &str) -> bool {
    name(id) && !mock_core::pack::sensitive(id)
}
fn one<'a>(h: &'a Parts, k: &str) -> Result<Option<&'a str>> {
    if h.headers.get_all(k).iter().count() > 1 {
        return Err(BAD);
    }
    h.headers
        .get(k)
        .map(|v| v.to_str().map_err(|_| BAD))
        .transpose()
}
fn ttl(v: &Value) -> Result<u64> {
    v.get("ttl_ms")
        .map(|x| x.as_u64().filter(|n| (1..=60000).contains(n)).ok_or(BAD))
        .unwrap_or(Ok(60000))
}
fn fail(e: Diagnostic) -> Reply {
    error(
        match e {
            MISSING => 404,
            DENIED => 403,
            CONFLICT => 409,
            LIMIT => 413,
            MIME => 415,
            RANGE => 416,
            _ => 400,
        },
        e.0,
    )
}
pub(super) fn matches(path: &str) -> bool {
    matches!(path, IMAGE | EDITS | TTS | STT | FILES)
        || path.starts_with("/openai/v1/files/")
        || path.starts_with("/media/v1/")
}
pub(super) fn multipart(head: &Parts) -> bool {
    matches!(head.uri.path(), FILES | EDITS | STT | "/media/v1/files")
        && files::mime(head).is_ok_and(|v| v.starts_with("multipart/form-data;"))
}
fn permitted(g: &Grant) -> bool {
    g.scopes == Some([Scope::Media].into()) && g.provider.is_none() && g.models.is_none()
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Checkpoint { key_id: u64, id: String },
    Restore { key_id: u64, packet: Value },
    Purge { key_id: u64 },
}
pub(super) fn control(s: &State, method: &str, data: &[u8]) -> Reply {
    let now = s.clock.now();
    let response = || -> Result<Value> {
        if method == "GET" {
            let mut hub = s.media.lock().unwrap();
            let mut nodes = vec![];
            for (k, b) in &mut hub.buckets {
                b.refresh(now);
                nodes.push(json!({"key_id":k,"bytes":b.used(),"files":b.files.len(),"jobs":b.jobs.len(),"events":b.inbox.len(),"cache":b.cache.len()}))
            }
            return Ok(
                json!({"buckets":nodes,"disk_bytes":0,"per_key_bytes":1048576,"max_keys":8}),
            );
        }
        let cmd = mock_core::parse::<Command>(data, Format::Json)?;
        let key_id = match &cmd {
            Command::Checkpoint { key_id, .. }
            | Command::Restore { key_id, .. }
            | Command::Purge { key_id } => *key_id,
        };
        if !s
            .keys
            .lock()
            .unwrap()
            .by_id(key_id)
            .is_some_and(|g| permitted(&g))
        {
            return Err(DENIED);
        }
        let mut hub = s.media.lock().unwrap();
        let seq = hub.next();
        match cmd {
            Command::Checkpoint { id, .. } => jobs::checkpoint(hub.bucket(key_id, now)?, &id, now),
            Command::Restore { packet, .. } => {
                jobs::restore(hub.bucket(key_id, now)?, packet, seq, now)
            }
            Command::Purge { .. } => {
                hub.buckets.remove(&key_id);
                Ok(json!({"purged":true}))
            }
        }
    };
    response().map_or_else(fail, |v| json_reply(200, v))
}
struct Request<'a> {
    head: &'a Parts,
    host: &'a str,
    seq: u64,
    now: u64,
    data: &'a [u8],
}
impl Request<'_> {
    fn post(&self) -> bool {
        self.head.method == "POST"
    }
    fn json(&self, keys: &[&str]) -> Result<Value> {
        let v = decode(self.data, Format::Json)
            .map_err(|e| if e.0 == "scalar_limit" { LIMIT } else { e })?;
        if v.as_object()
            .is_none_or(|m| m.keys().any(|k| !keys.contains(&k.as_str())))
        {
            return Err(BAD);
        }
        Ok(v)
    }
    fn image(&self, b: &mut Bucket, edit: bool) -> Result<Reply> {
        let (data, url, stream) = if edit {
            let f = files::multipart(self.head, self.data, "image", &["prompt", "model"])?;
            if f.mime != "image/png"
                || f.file != CHART
                || f.fields.get("prompt") != Some(&"flip")
                || f.fields.get("model") != Some(&"fixture-image")
            {
                return Err(BAD);
            }
            (EDIT, false, false)
        } else {
            let v = self.json(&[
                "model",
                "prompt",
                "response_format",
                "stream",
                "partial_images",
            ])?;
            if v["model"] != "fixture-image" || v["prompt"] != "chart" {
                return Err(BAD);
            }
            let url = match v.get("response_format").and_then(Value::as_str) {
                Some("url") => true,
                Some("b64_json") => false,
                None if v.get("response_format").is_none() => false,
                _ => return Err(BAD),
            };
            let stream = v
                .get("stream")
                .map(|x| x.as_bool().ok_or(BAD))
                .transpose()?
                .unwrap_or(false);
            if stream && (url || v["partial_images"] != 1)
                || !stream && v.get("partial_images").is_some()
            {
                return Err(BAD);
            }
            (CHART, url, stream)
        };
        if stream {
            let mut wire = String::new();
            for (kind, bytes) in [
                ("image_generation.partial_image", PREVIEW),
                ("image_generation.completed", data),
            ] {
                let row = json!({"type":kind,"b64_json":STANDARD.encode(bytes),"created_at":0,"partial_image_index":0});
                wire.push_str(&format!("event: {kind}\ndata: {row}\n\n"));
            }
            return Ok(Response::builder()
                .status(200)
                .header("content-type", "text/event-stream")
                .header("cache-control", "no-store")
                .body(full(Bytes::from(wire)))
                .unwrap());
        }
        let item = if url {
            let id = format!("file-{}", self.seq);
            b.put(
                id.clone(),
                "image/png",
                Bytes::from_static(data),
                self.now + 60000,
            )?;
            b.files[&id].info(&id, self.host)
        } else {
            json!({"b64_json":STANDARD.encode(data)})
        };
        Ok(json_reply(200, json!({"created":0,"data":[item]})))
    }
    fn audio(&self, speech: bool) -> Result<Reply> {
        if speech {
            let v = self.json(&["model", "input", "voice", "response_format"])?;
            if v["model"] != "fixture-speech"
                || v["input"] != "test"
                || v["voice"] != "fixture"
                || v["response_format"] != "wav"
            {
                return Err(BAD);
            }
            return files::download(self.head, "audio/wav", Bytes::from_static(SPEECH));
        }
        let f = files::multipart(self.head, self.data, "file", &["model", "response_format"])?;
        if f.mime != "audio/wav"
            || f.file != SPEECH
            || f.fields.get("model") != Some(&"fixture-transcribe")
        {
            return Err(BAD);
        }
        match f.fields.get("response_format").copied().unwrap_or("json") {
            "json" => Ok(json_reply(200, json!({"text":"test"}))),
            "verbose_json" => Ok(json_reply(
                200,
                json!({"text":"test","language":"english","duration":0.78136,"segments":[{"id":0,"start":0.0,"end":0.781,"text":"test"}]}),
            )),
            "srt" => files::download(
                self.head,
                "application/x-subrip",
                Bytes::from_static(b"1\n00:00:00,000 --> 00:00:00,781\ntest\n\n"),
            ),
            "vtt" => files::download(
                self.head,
                "text/vtt",
                Bytes::from_static(b"WEBVTT\n\n00:00:00.000 --> 00:00:00.781\ntest\n\n"),
            ),
            _ => Err(BAD),
        }
    }
    fn serve(&self, b: &mut Bucket) -> Result<Reply> {
        let path = self.head.uri.path();
        match path {
            IMAGE | EDITS if self.post() => return self.image(b, path == EDITS),
            TTS | STT if self.post() => return self.audio(path == TTS),
            _ => {}
        }
        let tail = path
            .strip_prefix("/media/v1/")
            .or_else(|| path.strip_prefix("/openai/v1/"))
            .ok_or(MISSING)?;
        if tail == "files" || tail.starts_with("files/") {
            return files::handle(b, self, tail);
        }
        if tail.starts_with("models/") || tail.starts_with("operations/") {
            return jobs::predict(b, self, tail);
        }
        if tail == "cache" && self.post() {
            let v = self.json(&["file_id", "ttl_ms"])?;
            let src = v["file_id"].as_str().ok_or(BAD)?;
            let f = b.files.get(src).ok_or(MISSING)?;
            if b.cache.len() >= 32 {
                return Err(LIMIT);
            }
            let id = format!("cache-{}", self.seq);
            let until = (self.now + ttl(&v)?).min(f.expires);
            b.cache.insert(id.clone(), (src.to_owned(), until));
            return Ok(json_reply(200, json!({"id":id,"expires_ms":until})));
        }
        if let Some(id) = tail.strip_prefix("cache/")
            && self.head.method == "GET"
        {
            let (src, _) = b.cache.get(id).ok_or(MISSING)?;
            let f = b.files.get(src).ok_or(MISSING)?;
            return files::download(self.head, f.mime, f.data.clone());
        }
        jobs::handle(b, self, tail)
    }
}
pub(super) fn dispatch(s: &State, g: &Grant, head: &Parts, data: &[u8]) -> Reply {
    if !permitted(g) {
        return fail(DENIED);
    }
    if head.uri.query().is_some() {
        return fail(BAD);
    }
    let now = s.clock.now();
    let mut hub = s.media.lock().unwrap();
    let q = Request {
        head,
        host: s.endpoint.get().expect("bound"),
        seq: hub.next(),
        data,
        now,
    };
    hub.bucket(g.id, now)
        .and_then(|b| q.serve(b))
        .unwrap_or_else(fail)
}
