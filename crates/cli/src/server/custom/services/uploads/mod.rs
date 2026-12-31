//! Bounded, synthetic upload fixtures. An accepted response publishes the
//! complete batch. No client filename is used to open a host file.
use super::*;
use hyper::HeaderMap;
mod store;
pub(in crate::server) mod wire;
pub(super) use store::{Owner, Store};

const MAX_REQUEST: usize = 1024 * 1024;
const MAX_FILE: usize = 256 * 1024;
const PIXELS: u64 = 262144;
const INVALID_FILE: Diagnostic = Diagnostic("invalid_attachment");
pub(super) const CONFLICT: Diagnostic = Diagnostic("attachment_conflict");
const CHART: &[u8] = include_bytes!("../../../../../../../fixtures/media/chart-16x12.png");

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Multipart,
    Raw,
    Base64,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fixture {
    source: String,
    sha256: String,
    label: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    mode: Mode,
    ttl_ms: u64,
    #[serde(default)]
    field: Option<String>,
    #[serde(default)]
    media: Option<String>,
    #[serde(default)]
    fixtures: Vec<Fixture>,
}
fn allowed(mime: &str) -> bool {
    matches!(
        mime,
        "application/octet-stream" | "application/pdf" | "image/png" | "image/jpeg" | "text/plain"
    )
}
impl Fixture {
    pub fn data(&self) -> Result<&'static [u8]> {
        if self.source != "synthetic-chart-16x12"
            || self.sha256 != hash(CHART)
            || !safe(&self.label)
        {
            return Err(INVALID_FILE);
        }
        Ok(CHART)
    }
}
impl Policy {
    pub fn validate(&self) -> Result<()> {
        if !(1..=86_400_000).contains(&self.ttl_ms)
            || self.field.is_some() != (self.mode != Mode::Multipart)
            || self.field.as_deref().is_some_and(|s| !safe(s))
            || self.media.is_some() != (self.mode == Mode::Base64)
            || self.media.as_deref().is_some_and(|s| !allowed(s))
            || self.fixtures.len() > 1
        {
            return Err(INVALID);
        }
        for f in &self.fixtures {
            f.data()?;
        }
        Ok(())
    }

    pub fn prepare(
        &self,
        headers: &HeaderMap,
        raw: &[u8],
        scope: Option<(&Store, &Owner)>,
    ) -> Result<Batch> {
        if headers.get_all("content-type").iter().count() != 1
            || headers.contains_key("content-encoding")
        {
            return Err(http::MEDIA);
        }
        let mime = headers["content-type"].to_str().map_err(|_| http::MEDIA)?;
        let mut batch = Batch {
            fields: vec![],
            files: vec![],
            ttl: self.ttl_ms,
            fingerprint: hash(raw),
            operation: String::new(),
        };
        match self.mode {
            Mode::Multipart => {
                let mut reader = wire::Reader::new(mime)?;
                reader.push(raw)?;
                for (i, part) in reader.parts()?.into_iter().enumerate() {
                    if let Some(filename) = part.filename {
                        batch.add(part.field, filename, part.media, part.data, i, self)?;
                    } else {
                        let value = if part.media == "application/json" {
                            decode(part.data, Format::Json)?
                        } else {
                            json!(std::str::from_utf8(part.data).map_err(|_| BAD)?)
                        };
                        batch.fields.push((part.field, value));
                    }
                }
            }
            Mode::Raw => {
                let name = self.field.clone().ok_or(INVALID)?;
                batch.add(name.clone(), name, mime.to_ascii_lowercase(), raw, 0, self)?;
            }
            Mode::Base64 => {
                if mime != "application/json" {
                    return Err(http::MEDIA);
                }
                let name = self.field.clone().ok_or(INVALID)?;
                let mut body = decode(raw, Format::Json)?;
                let fields = body.as_object_mut().ok_or(BAD)?;
                let data = fields.remove(&name).ok_or(MISSING)?;
                let bytes = STANDARD
                    .decode(data.as_str().ok_or(BAD)?)
                    .map_err(|_| INVALID_FILE)?;
                batch.add(
                    name.clone(),
                    name,
                    self.media.clone().ok_or(BAD)?,
                    &bytes,
                    0,
                    self,
                )?;
                batch.fields = std::mem::take(fields).into_iter().collect();
            }
        }
        if batch.files.is_empty() {
            return Err(MISSING);
        }
        let op = headers
            .get("x-mock-operation")
            .map(|v| v.to_str().map_err(|_| BAD))
            .transpose()?
            .map(str::to_owned)
            .unwrap_or_else(|| format!("upload-{}", &batch.fingerprint[..32]));
        if !safe(&op) {
            return Err(BAD);
        }
        batch.operation = op;
        for (n, file) in batch.files.iter_mut().enumerate() {
            file.meta["id"] = if let Some((store, owner)) = scope {
                store.handle(owner, &batch.operation, n)?
            } else {
                json!(format!("preview-{n}"))
            };
        }
        Ok(batch)
    }
}

fn dimensions(width: u32, height: u32) -> Result<u64> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > PIXELS || width > 4096 || height > 4096 {
        return Err(LIMIT);
    }
    Ok(pixels)
}

pub(super) fn inspect(data: &[u8], mime: &str) -> Result<Value> {
    if data.is_empty() {
        return Err(INVALID_FILE);
    }
    if data.len() > MAX_FILE {
        return Err(LIMIT);
    }
    if !allowed(mime) {
        return Err(http::MEDIA);
    }
    let ty = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if data.starts_with(b"\xff\xd8") {
        "image/jpeg"
    } else if data.starts_with(b"%PDF-") {
        "application/pdf"
    } else if mime == "text/plain" && std::str::from_utf8(data).is_ok() {
        "text/plain"
    } else {
        "application/octet-stream"
    };
    if mime != ty {
        return Err(INVALID_FILE);
    }
    let mut metadata = json!({"declared":mime,"detected":ty,"size":data.len(),"sha256":hash(data)});
    let (width, height) = match ty {
        "image/png" => {
            if !data.ends_with(b"\x00\x00\x00\x00IEND\xaeB\x60\x82") {
                return Err(INVALID_FILE);
            }
            let mut reader = png::Decoder::new_with_limits(
                std::io::Cursor::new(data),
                png::Limits {
                    bytes: 4 * 1024 * 1024,
                },
            )
            .read_info()
            .map_err(|_| INVALID_FILE)?;
            let info = reader.info();
            dimensions(info.width, info.height)?;
            if info.animation_control.is_some() {
                return Err(INVALID_FILE);
            }
            let mut buffer = vec![
                0;
                reader
                    .output_buffer_size()
                    .filter(|n| *n <= 2 * 1024 * 1024)
                    .ok_or(LIMIT)?
            ];
            let frame = reader.next_frame(&mut buffer).map_err(|_| INVALID_FILE)?;
            reader.finish().map_err(|_| INVALID_FILE)?;
            (frame.width, frame.height)
        }
        "image/jpeg" => {
            if !data.ends_with(b"\xff\xd9") {
                return Err(INVALID_FILE);
            }
            let mut decoder = jpeg_decoder::Decoder::new(data);
            decoder.set_max_decoding_buffer_size(2 * 1024 * 1024);
            decoder.read_info().map_err(|_| INVALID_FILE)?;
            let info = decoder.info().ok_or(INVALID_FILE)?;
            let size = (u32::from(info.width), u32::from(info.height));
            dimensions(size.0, size.1)?;
            decoder.decode().map_err(|_| INVALID_FILE)?;
            size
        }
        _ => return Ok(metadata),
    };
    metadata["width"] = json!(width);
    metadata["height"] = json!(height);
    metadata["pixels"] = json!(dimensions(width, height)?);
    metadata["format"] = json!(ty.strip_prefix("image/").unwrap());
    Ok(metadata)
}

struct Item {
    meta: Value,
    bytes: Bytes,
}
pub(super) struct Batch {
    fields: Vec<(String, Value)>,
    files: Vec<Item>,
    ttl: u64,
    fingerprint: String,
    operation: String,
}
impl Batch {
    fn add(
        &mut self,
        field: String,
        name: String,
        mime: String,
        data: &[u8],
        index: usize,
        policy: &Policy,
    ) -> Result<()> {
        if self.files.len() >= 8 {
            return Err(LIMIT);
        }
        let mut meta = inspect(data, &mime)?;
        meta["name"] = json!(name);
        meta["index"] = json!(index);
        meta["field"] = json!(field);
        if let Some(f) = policy.fixtures.iter().find(|f| meta["sha256"] == f.sha256) {
            meta["label"] = json!(f.label);
        }
        self.files.push(Item {
            meta,
            bytes: Bytes::copy_from_slice(data),
        });
        Ok(())
    }
    pub fn contract_values(&self) -> (Value, Value) {
        let mut files = json!({});
        for item in &self.files {
            if let Some(field) = item.meta["field"].as_str() {
                if files.get(field).is_none() {
                    files[field] = json!([])
                }
                if let Some(items) = files[field].as_array_mut() {
                    items.push(item.meta.clone())
                }
            }
        }
        let mut fields = json!({});
        for (key, val) in &self.fields {
            if fields.get(key).is_none() {
                fields[key] = json!([])
            }
            if let Some(items) = fields[key].as_array_mut() {
                items.push(val.clone())
            }
        }
        (files, fields)
    }
    pub fn values(&self, source: &str, key: &str) -> Result<Vec<Value>> {
        let (field, attr) = key.split_once('.').unwrap_or((key, ""));
        if source == "file" {
            return self
                .files
                .iter()
                .filter(|f| f.meta["field"] == field)
                .filter_map(|f| f.meta.get(attr).cloned().map(Ok))
                .collect();
        }
        self.fields
            .iter()
            .filter(|(name, _)| name == field)
            .map(|(_, v)| {
                if attr.is_empty() {
                    Ok(v.clone())
                } else {
                    attr.split('.')
                        .try_fold(v, |node, k| node.get(k))
                        .cloned()
                        .ok_or(MISSING)
                }
            })
            .collect()
    }
}
pub(super) fn selector(key: &str, source: &str) -> bool {
    match source {
        "file" => key.split_once('.').is_some_and(|(k, attr)| {
            safe(k)
                && matches!(
                    attr,
                    "name"
                        | "index"
                        | "field"
                        | "declared"
                        | "detected"
                        | "size"
                        | "sha256"
                        | "format"
                        | "pixels"
                        | "width"
                        | "height"
                        | "label"
                        | "id"
                )
        }),
        "part" => key.split('.').all(safe),
        _ => false,
    }
}
pub(in crate::server) async fn read(
    mut body: hyper::body::Incoming,
    mime: &str,
) -> std::result::Result<Bytes, Reply> {
    use http_body_util::BodyExt;
    let mut reader = wire::Reader::new(mime).map_err(failure)?;
    let work = async {
        while let Some(frame) = body.frame().await {
            let data = frame.map_err(|_| BAD)?.into_data().map_err(|_| BAD)?;
            reader.push(&data)?;
        }
        reader.into_bytes()
    };
    tokio::time::timeout(std::time::Duration::from_secs(3), work)
        .await
        .map_err(|_| error(408, "upload_timeout"))?
        .map_err(failure)
}
