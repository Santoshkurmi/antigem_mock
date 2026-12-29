//! Consume complete SSE records and count the logical text independently
//! of HTTP frames. Large reports keep a hash, line carry and a short prefix.
use super::*;
use http_body_util::{BodyExt, Limited};
use hyper::{Response, body::Incoming};

const WIRE: Diagnostic = Diagnostic("driver_response");
#[derive(Default)]
pub struct Answer {
    pub text: String,
    pub bytes: u64,
    pub chunks: u64,
    pub wire: u64,
    pub id: u64,
    pub reply_id: Option<String>,
    pub message: Option<Value>,
    pub headers: u64,
    pub rows: u64,
    pub markers: u64,
    pub last_marker: String,
    carry: String,
    hash: Sha256,
    done: bool,
    finished: bool,
}
impl Answer {
    pub fn digest(&self) -> String {
        format!("{:x}", self.hash.clone().finalize())
    }
    fn feed(&mut self, s: &str, report: bool) -> Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        self.bytes += s.len() as u64;
        self.chunks += 1;
        self.hash.update(s.as_bytes());
        if self.text.len() < 8192 {
            self.text
                .push_str(&s[..s.floor_char_boundary((8192 - self.text.len()).min(s.len()))])
        }
        if report {
            for line in s.split_inclusive('\n') {
                self.carry.push_str(line);
                if self.carry.len() > 8192 {
                    return Err(Diagnostic("report_line_limit"));
                }
                if line.ends_with('\n') {
                    let text = self.carry.trim_end();
                    if text.starts_with("## Survey ") {
                        self.headers += 1;
                        if text != format!("## Survey {}", self.headers)
                            || self.markers + 1 != self.headers
                        {
                            return Err(Diagnostic("report_header"));
                        }
                    } else if text.starts_with("[END-") {
                        self.markers += 1;
                        if text != format!("[END-{}]", self.markers)
                            || self.rows != self.markers * 8
                        {
                            return Err(Diagnostic("report_marker"));
                        }
                        self.last_marker = text.into();
                    } else {
                        let expected = format!(
                            " / {}.{} — reading {} 🌲",
                            self.headers,
                            (self.rows % 8) + 1,
                            self.headers
                        );
                        if !matches!(
                            text.strip_suffix(&expected),
                            Some("Hill" | "Lake" | "हिमाल")
                        ) {
                            return Err(Diagnostic("report_row"));
                        }
                        self.rows += 1;
                    }
                    self.carry.clear()
                }
            }
        }
        Ok(())
    }
    fn event(&mut self, record: &[u8], report: bool) -> Result<()> {
        if record.starts_with(b":") {
            return Ok(());
        }
        let payload = record.strip_prefix(b"data: ").ok_or(WIRE)?;
        if self.done {
            return Err(WIRE);
        }
        if payload == b"[DONE]" {
            if !self.finished {
                return Err(WIRE);
            }
            self.done = true;
            return Ok(());
        }
        let v: Value = serde_json::from_slice(payload).map_err(|_| WIRE)?;
        let id = v["id"].as_str().ok_or(WIRE)?;
        if self.reply_id.as_ref().is_some_and(|prev| prev != id) {
            return Err(WIRE);
        }
        if self.reply_id.is_none() {
            self.reply_id = Some(id.into())
        }
        let first = &v["choices"][0];
        if !first["finish_reason"].is_null() {
            if self.finished || first["finish_reason"] != "stop" {
                return Err(WIRE);
            }
            self.finished = true;
        }
        let delta = &first["delta"];
        if let Some(text) = delta["content"].as_str() {
            if self.finished && !text.is_empty() {
                return Err(WIRE);
            }
            self.feed(text, report)?;
        }
        Ok(())
    }
    fn plain(&mut self, v: Value, reference: bool) -> Result<()> {
        self.reply_id = Some(v["id"].as_str().ok_or(WIRE)?.into());
        if reference {
            if v["status"] != "completed" {
                return Err(WIRE);
            }
            let text = v["output"]
                .as_array()
                .ok_or(WIRE)?
                .iter()
                .find_map(|o| o["content"][0]["text"].as_str())
                .ok_or(WIRE)?;
            self.feed(text, false)?;
        } else {
            let m = &v["choices"][0]["message"];
            if let Some(text) = m["content"].as_str().or_else(|| m["refusal"].as_str()) {
                self.feed(text, false)?;
            }
            if m["tool_calls"].is_array() {
                self.message = Some(m.clone());
            } else if v["choices"][0]["finish_reason"] != "stop" {
                return Err(WIRE);
            }
        }
        Ok(())
    }
}
pub struct Reader<'a> {
    pub args: &'a Args,
    pub pending: &'a mut Pending,
    pub journal: &'a Journal,
    pub report: bool,
    pub reference: bool,
    pub stream: bool,
}
impl Reader<'_> {
    fn checkpoint(&mut self, out: &Answer, restore: u64) -> Result<()> {
        let n = out.chunks;
        if n == 0 || n < restore {
            return Ok(());
        }
        if n == restore && (out.bytes != self.pending.bytes || out.digest() != self.pending.prefix)
        {
            return Err(Diagnostic("generator_diverged"));
        }
        if n == 1 || n.is_multiple_of(128) {
            self.pending.bytes = out.bytes;
            self.pending.chunks = n;
            self.pending.prefix = out.digest();
            self.journal.mark(self.pending)?;
            if n == 1 {
                self.args.breakpoint(self.pending.turn, "chunk")?;
                if self.args.cancel == Some(self.pending.turn) {
                    return Err(Diagnostic("canceled_turn"));
                }
            }
        }
        Ok(())
    }
    pub async fn read(&mut self, res: Response<Incoming>) -> Result<Answer> {
        if !res.status().is_success() {
            let status = res.status().as_u16();
            let data = Limited::new(res.into_body(), 65536)
                .collect()
                .await
                .map_err(|_| WIRE)?
                .to_bytes();
            let value: Value = serde_json::from_slice(&data).map_err(|_| WIRE)?;
            let code = &value["error"]["code"];
            return Err(if code == "context_length_exceeded" {
                Diagnostic("context_length_exceeded")
            } else if status == 404 && self.reference {
                Diagnostic("missing_reference")
            } else if status == 409 {
                Diagnostic("driver_miss")
            } else {
                Diagnostic("driver_rejected")
            });
        }
        let id = res
            .headers()
            .get("x-mock-request-id")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.parse::<u64>().ok())
            .ok_or(WIRE)?;
        let mut out = Answer {
            id,
            ..Default::default()
        };
        if !self.stream {
            let data = Limited::new(res.into_body(), mock_core::MAX_INPUT)
                .collect()
                .await
                .map_err(|_| WIRE)?
                .to_bytes();
            out.wire = data.len() as u64;
            out.plain(
                serde_json::from_slice(&data).map_err(|_| WIRE)?,
                self.reference,
            )?;
            if self.args.cancel == Some(self.pending.turn) {
                return Err(Diagnostic("canceled_turn"));
            }
            return Ok(out);
        }
        let restore = self.pending.chunks;
        let mut data = res.into_body();
        let mut pending = Vec::new();
        while let Some(frame) = data.frame().await {
            let slice = frame.map_err(|_| WIRE)?.into_data().map_err(|_| WIRE)?;
            out.wire += slice.len() as u64;
            pending.extend_from_slice(&slice);
            let mut start = 0;
            while let Some(end) = pending[start..].windows(2).position(|w| w == b"\n\n") {
                let before = out.chunks;
                out.event(&pending[start..start + end], self.report)?;
                if out.chunks != before {
                    self.checkpoint(&out, restore)?
                }
                start += end + 2;
            }
            if start > 0 {
                pending.drain(..start);
            }
            if pending.len() > 512 * 1024 {
                return Err(WIRE);
            }
        }
        if !pending.is_empty() || !out.done || out.chunks < restore || !out.carry.is_empty() {
            return Err(WIRE);
        }
        Ok(out)
    }
}
