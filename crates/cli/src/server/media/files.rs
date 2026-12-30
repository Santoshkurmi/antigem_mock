use super::*;
use http_body_util::BodyExt;
use hyper::body::{Body, Frame};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};

const MAX_FILE: usize = 256 * 1024;
const MAX_TOTAL: usize = 1024 * 1024;
pub(super) struct File {
    pub mime: &'static str,
    pub data: Bytes,
    pub expires: u64,
}
impl File {
    pub fn info(&self, id: &str, host: &str) -> Value {
        json!({"id":id,"object":"file","bytes":self.data.len(),"mime":self.mime,
            "expires_ms":self.expires,"url":format!("{host}/media/v1/files/{id}/content")})
    }
}
impl Bucket {
    pub fn used(&self) -> usize {
        self.files.values().map(|f| f.data.len()).sum()
    }
    pub fn put(&mut self, id: String, mime: &'static str, data: Bytes, expires: u64) -> Result<()> {
        if data.len() > MAX_FILE || self.used() + data.len() > MAX_TOTAL || self.files.len() >= 64 {
            return Err(LIMIT);
        }
        if self.files.contains_key(&id) {
            return Err(CONFLICT);
        }
        self.files.insert(
            id,
            File {
                mime,
                data,
                expires,
            },
        );
        Ok(())
    }
}
pub(super) fn mime(head: &Parts) -> Result<&str> {
    if head.headers.get_all("content-type").iter().count() != 1
        || head.headers.contains_key("content-encoding")
    {
        return Err(MIME);
    }
    head.headers["content-type"].to_str().map_err(|_| MIME)
}

pub(super) struct Form<'a> {
    pub fields: BTreeMap<&'a str, &'a str>,
    pub file: &'a [u8],
    pub mime: &'static str,
}
fn split<'a>(data: &'a [u8], marker: &[u8]) -> Result<(&'a [u8], &'a [u8])> {
    let at = data
        .windows(marker.len())
        .position(|w| w == marker)
        .ok_or(BAD)?;
    Ok((&data[..at], &data[at + marker.len()..]))
}
fn media_type(mime: &str, data: &[u8]) -> Result<&'static str> {
    if data.is_empty() || data.len() > MAX_FILE {
        return Err(LIMIT);
    }
    match mime {
        "image/png" if data.starts_with(b"\x89PNG\r\n\x1a\n") && data.len() >= 32 => {
            Ok("image/png")
        }
        "audio/wav"
            if data.starts_with(b"RIFF")
                && data.get(8..12) == Some(b"WAVE")
                && data.len() >= 44 =>
        {
            Ok("audio/wav")
        }
        "text/plain" if std::str::from_utf8(data).is_ok_and(|v| !mock_core::pack::sensitive(v)) => {
            Ok("text/plain")
        }
        _ => Err(MIME),
    }
}
pub(super) fn multipart<'a>(
    head: &Parts,
    data: &'a [u8],
    slot: &str,
    allowed: &[&str],
) -> Result<Form<'a>> {
    let (kind, parameter) = mime(head)?.split_once(';').ok_or(MIME)?;
    if kind != "multipart/form-data" {
        return Err(MIME);
    }
    let raw = parameter.trim().strip_prefix("boundary=").ok_or(MIME)?;
    let boundary = raw
        .strip_prefix('"')
        .and_then(|b| b.strip_suffix('"'))
        .unwrap_or(raw);
    if !safe(boundary) {
        return Err(BAD);
    }
    let mut rest = data
        .strip_prefix(format!("--{boundary}\r\n").as_bytes())
        .ok_or(BAD)?;
    let marker = format!("\r\n--{boundary}");
    let mut file = None;
    let mut fields = BTreeMap::new();
    for _ in 0..=allowed.len() {
        let (headers, body) = split(rest, b"\r\n\r\n")?;
        if headers.len() > 1024 {
            return Err(BAD);
        }
        let mut disposition = None;
        let mut ty = None;
        for row in std::str::from_utf8(headers).map_err(|_| BAD)?.split("\r\n") {
            let (key, value) = row.split_once(':').ok_or(BAD)?;
            match key.to_ascii_lowercase().as_str() {
                "content-type" if ty.is_none() => ty = Some(value.trim()),
                "content-disposition" if disposition.is_none() => disposition = Some(value.trim()),
                _ => return Err(BAD),
            }
        }
        let mut attrs = disposition.ok_or(BAD)?.split(';').map(str::trim);
        if attrs.next() != Some("form-data") {
            return Err(BAD);
        }
        let mut name = None;
        let mut filename = None;
        for attr in attrs {
            let (k, value) = attr.split_once('=').ok_or(BAD)?;
            let value = value
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .ok_or(BAD)?;
            if !super::super::catalog::valid_name(value) || value.contains("..") {
                return Err(BAD);
            }
            match k {
                "name" if name.is_none() => name = Some(value),
                "filename" if filename.is_none() => filename = Some(value),
                _ => return Err(BAD),
            }
        }
        let k = name.ok_or(BAD)?;
        let (value, tail) = split(body, marker.as_bytes())?;
        if k == slot {
            if file.is_some() || filename.is_none() {
                return Err(BAD);
            }
            file = Some((media_type(ty.ok_or(MIME)?, value)?, value));
        } else {
            if filename.is_some() || ty.is_some() || !allowed.contains(&k) || value.len() > 256 {
                return Err(BAD);
            }
            if fields
                .insert(k, std::str::from_utf8(value).map_err(|_| BAD)?)
                .is_some()
            {
                return Err(BAD);
            }
        }
        if tail == b"--\r\n" || tail == b"--" {
            let (mime, file) = file.ok_or(BAD)?;
            return Ok(Form { fields, file, mime });
        }
        rest = tail.strip_prefix(b"\r\n").ok_or(BAD)?;
    }
    Err(BAD)
}
pub(super) fn upload(b: &mut Bucket, q: &Request<'_>) -> Result<Reply> {
    let (ty, data, ttl) = if mime(q.head)?.starts_with("multipart/form-data") {
        let f = multipart(q.head, q.data, "file", &["purpose"])?;
        if !matches!(
            f.fields.get("purpose"),
            Some(&"assistants" | &"batch" | &"user_data")
        ) {
            return Err(BAD);
        }
        (f.mime, Bytes::copy_from_slice(f.file), 60000)
    } else {
        let v = q.json(&["mime", "data", "ttl_ms"])?;
        let encoded = v["data"].as_str().ok_or(BAD)?;
        if encoded.len() > MAX_FILE.div_ceil(3) * 4 {
            return Err(LIMIT);
        }
        let data = STANDARD.decode(encoded).map_err(|_| BAD)?;
        let ty = media_type(v["mime"].as_str().ok_or(MIME)?, &data)?;
        (ty, Bytes::from(data), ttl(&v)?)
    };
    let id = format!("file-{}", q.seq);
    b.put(id.clone(), ty, data, q.now + ttl)?;
    Ok(json_reply(200, b.files[&id].info(&id, q.host)))
}

struct Binary(Bytes);
impl Body for Binary {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let n = self.0.len().min(4096);
        Poll::Ready((n != 0).then(|| Ok(Frame::data(self.0.split_to(n)))))
    }
}
fn range(value: &str, size: usize) -> Result<(usize, usize)> {
    let (a, b) = value
        .strip_prefix("bytes=")
        .and_then(|s| s.split_once('-'))
        .ok_or(RANGE)?;
    let num = |s: &str| {
        s.parse::<usize>()
            .ok()
            .filter(|_| s.bytes().all(|b| b.is_ascii_digit()))
            .ok_or(RANGE)
    };
    let (start, end) = if a.is_empty() {
        (size.saturating_sub(num(b)?), size)
    } else {
        (
            num(a)?,
            if b.is_empty() {
                size
            } else {
                num(b)?.saturating_add(1).min(size)
            },
        )
    };
    if start >= end {
        return Err(RANGE);
    }
    Ok((start, end))
}
pub(super) fn download(head: &Parts, mime: &str, mut data: Bytes) -> Result<Reply> {
    let size = data.len();
    let mut out = Response::builder()
        .status(200)
        .header("content-type", mime)
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("content-disposition", "attachment")
        .header("content-security-policy", "sandbox; default-src 'none'")
        .header("accept-ranges", "bytes");
    if let Some(value) = one(head, "range")? {
        let Ok((start, end)) = range(value, size) else {
            return Ok(out
                .status(416)
                .header("content-range", format!("bytes */{size}"))
                .body(full(Bytes::new()))
                .unwrap());
        };
        data = data.slice(start..end);
        out = out
            .status(206)
            .header("content-range", format!("bytes {start}-{}/{size}", end - 1));
    }
    if let Some(corrupt) = one(head, "x-mock-corrupt")? {
        if corrupt != "truncate" {
            return Err(BAD);
        }
        data.truncate(data.len().min(5))
    }
    Ok(out
        .header("content-length", data.len())
        .body(Binary(data).boxed())
        .unwrap())
}
pub(super) fn handle(b: &mut Bucket, q: &Request<'_>, tail: &str) -> Result<Reply> {
    if tail == "files" && q.post() {
        return upload(b, q);
    }
    let path = tail.strip_prefix("files/").ok_or(MISSING)?;
    if let Some(id) = path.strip_suffix("/content")
        && q.head.method == "GET"
    {
        let file = b.files.get(id).ok_or(MISSING)?;
        return download(q.head, file.mime, file.data.clone());
    }
    let file = b.files.get(path).ok_or(MISSING)?;
    match q.head.method.as_str() {
        "GET" => Ok(json_reply(200, file.info(path, q.host))),
        "DELETE" => {
            if b.jobs.values().any(|j| j.references(path)) {
                return Err(CONFLICT);
            }
            b.files.remove(path);
            b.cache.retain(|_, v| v.0 != path);
            Ok(json_reply(
                200,
                json!({"id":path,"deleted":true,"object":"file"}),
            ))
        }
        _ => Err(MISSING),
    }
}
