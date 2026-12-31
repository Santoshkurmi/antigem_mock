//! A bounded form reader. Delimiters may straddle arbitrary HTTP chunks.
use super::*;
use std::collections::BTreeSet;
const HEAD: usize = 2048;
const COUNT: usize = 16;
const FIELD: usize = 16384;

#[derive(Debug)]
pub(super) struct Part<'a> {
    pub field: String,
    pub filename: Option<String>,
    pub media: String,
    pub data: &'a [u8],
}

fn disposition(value: &str) -> Result<(String, Option<String>)> {
    let mut params = value.split(';').map(str::trim);
    if params.next() != Some("form-data") {
        return Err(BAD);
    }
    let (mut field, mut file) = (None, None);
    for param in params {
        let (name, raw) = param.split_once('=').ok_or(BAD)?;
        let text = raw
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .ok_or(BAD)?;
        match name {
            "name" if field.is_none() && safe(text) => field = Some(text.to_owned()),
            "filename" if file.is_none() && filename(text) => file = Some(text.to_owned()),
            _ => return Err(BAD),
        }
    }
    Ok((field.ok_or(BAD)?, file))
}

fn filename(value: &str) -> bool {
    value.len() <= 96
        && !value.starts_with('.')
        && !value.ends_with('.')
        && !value.contains("..")
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        && !mock_core::pack::sensitive(value)
        && !value.is_empty()
}

fn header(bytes: &[u8]) -> Result<Part<'_>> {
    if bytes.len() > HEAD {
        return Err(LIMIT);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    let (mut data, mut media) = (None, None);
    for line in text.split("\r\n") {
        let (key, value) = line.split_once(':').ok_or(BAD)?;
        match key.to_ascii_lowercase().as_str() {
            "content-disposition" if data.is_none() => data = Some(disposition(value.trim())?),
            "content-type" if media.is_none() => media = Some(value.trim().to_ascii_lowercase()),
            _ => return Err(BAD),
        }
    }
    let (field, filename) = data.ok_or(BAD)?;
    let media = match (filename.is_some(), media) {
        (true, Some(v)) if allowed(&v) => v,
        (false, None) => "text/plain".into(),
        (false, Some(v)) if matches!(v.as_str(), "application/json" | "text/plain") => v,
        _ => return Err(http::MEDIA),
    };
    Ok(Part {
        field,
        filename,
        media,
        data: &[],
    })
}

pub(in crate::server) struct Reader {
    bytes: Vec<u8>,
    marker: Vec<u8>,
    step: Step,
    head: usize,
    start: usize,
    scan: usize,
    max: usize,
    spans: Vec<(usize, usize, usize)>,
}
enum Step {
    Start,
    Head,
    Data,
    Delimiter,
    Done,
}

impl Reader {
    pub(in crate::server) fn new(mime: &str) -> Result<Self> {
        let (kind, param) = mime.split_once(';').ok_or(http::MEDIA)?;
        if !kind.trim().eq_ignore_ascii_case("multipart/form-data") {
            return Err(http::MEDIA);
        }
        let raw = param.trim().strip_prefix("boundary=").ok_or(BAD)?;
        let key = raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(raw);
        if key.is_empty()
            || key.len() > 70
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
        {
            return Err(BAD);
        }
        Ok(Self {
            bytes: vec![],
            marker: format!("\r\n--{key}").into_bytes(),
            step: Step::Start,
            head: 0,
            start: 0,
            scan: 0,
            max: 0,
            spans: vec![],
        })
    }

    pub(in crate::server) fn push(&mut self, chunk: &[u8]) -> Result<()> {
        if chunk.len() > MAX_REQUEST - self.bytes.len() {
            return Err(LIMIT);
        }
        self.bytes.extend_from_slice(chunk);
        let bytes = &self.bytes;
        loop {
            match self.step {
                Step::Start => {
                    let first = &self.marker[2..];
                    if bytes.len() < first.len() {
                        break;
                    }
                    if !bytes.starts_with(first) {
                        return Err(BAD);
                    }
                    self.start = first.len();
                    self.step = Step::Delimiter;
                }
                Step::Delimiter => {
                    let Some(tag) = bytes.get(self.start..self.start + 2) else {
                        break;
                    };
                    self.start += 2;
                    match tag {
                        b"--" => self.step = Step::Done,
                        b"\r\n" => {
                            if self.spans.len() >= COUNT {
                                return Err(LIMIT);
                            }
                            self.scan = self.start;
                            self.head = self.start;
                            self.step = Step::Head;
                        }
                        _ => return Err(BAD),
                    }
                }
                Step::Head => {
                    let Some(at) = bytes[self.scan..].windows(4).position(|v| v == b"\r\n\r\n")
                    else {
                        if bytes.len() - self.head > HEAD + 3 {
                            return Err(LIMIT);
                        }
                        self.scan = self.head.max(bytes.len().saturating_sub(3));
                        break;
                    };
                    self.start = self.scan + at + 4;
                    let part = header(&bytes[self.head..self.start - 4])?;
                    self.max = if part.filename.is_some() {
                        MAX_FILE
                    } else {
                        FIELD
                    };
                    self.scan = self.start;
                    self.step = Step::Data;
                }
                Step::Data => {
                    let Some(at) = bytes[self.scan..]
                        .windows(self.marker.len())
                        .position(|v| v == self.marker)
                    else {
                        if bytes.len() - self.start > self.max + self.marker.len() {
                            return Err(LIMIT);
                        }
                        self.scan = self
                            .start
                            .max(bytes.len().saturating_sub(self.marker.len() - 1));
                        break;
                    };
                    let end = self.scan + at;
                    if end - self.start > self.max {
                        return Err(LIMIT);
                    }
                    let next = end + self.marker.len();
                    let Some(tag) = bytes.get(next..next + 2) else {
                        self.scan = end;
                        break;
                    };
                    if !matches!(tag, b"--" | b"\r\n") {
                        self.scan = end + 1;
                        continue;
                    }
                    self.spans.push((self.head, self.start, end));
                    self.start = next;
                    self.step = Step::Delimiter;
                }
                Step::Done => {
                    if bytes.len() - self.start > 2 {
                        return Err(BAD);
                    }
                    break;
                }
            }
        }
        Ok(())
    }
    fn finish(&self) -> Result<()> {
        if !matches!(self.step, Step::Done)
            || self.spans.is_empty()
            || !matches!(&self.bytes[self.start..], b"" | b"\r\n")
        {
            return Err(BAD);
        }
        Ok(())
    }
    pub(in crate::server) fn into_bytes(self) -> Result<Bytes> {
        self.finish()?;
        Ok(Bytes::from(self.bytes))
    }
    pub(super) fn parts(&self) -> Result<Vec<Part<'_>>> {
        self.finish()?;
        let mut names = BTreeSet::new();
        self.spans
            .iter()
            .map(|&(head, start, end)| {
                let mut part = header(&self.bytes[head..start - 4])?;
                if let Some(name) = &part.filename
                    && !names.insert(name.to_ascii_lowercase())
                {
                    return Err(BAD);
                }
                part.data = &self.bytes[start..end];
                Ok(part)
            })
            .collect()
    }
}
