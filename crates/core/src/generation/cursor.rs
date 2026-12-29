use super::{
    Kind, PIECE, Program,
    program::{BAD, Frame, LIMIT, Op, SCOPE},
};
use crate::{Diagnostic, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone)]
pub struct Cursor {
    pub program: Arc<Program>,
    stack: Vec<Frame>,
    pending: String,
    offset: usize,
    closed: bool,
    verified: bool,
    failed: bool,
    pub bytes: u64,
    pub records: u64,
    steps: u64,
    limit: u64,
    words: u64,
    in_word: bool,
    hash: Sha256,
    markers: BTreeMap<String, u64>,
    random: u64,
}

impl Cursor {
    pub(super) fn new(program: Arc<Program>, limit: u64) -> Result<Self> {
        let limit = limit.min(program.limits.payload_bytes_per_reply);
        if program.exact.is_some_and(|n| n > limit) {
            return Err(LIMIT);
        }
        let prefix = if program.kind == Kind::Json {
            "[".to_string()
        } else {
            program
                .fence
                .as_ref()
                .map(|lang| format!("```{lang}\n"))
                .unwrap_or_default()
        };
        Ok(Self {
            stack: vec![Frame::new(program.root.clone())],
            random: program.seed,
            program,
            pending: prefix,
            offset: 0,
            closed: false,
            verified: false,
            failed: false,
            bytes: 0,
            records: 0,
            steps: 0,
            limit,
            words: 0,
            in_word: false,
            hash: Sha256::new(),
            markers: BTreeMap::new(),
        })
    }

    fn tick(&mut self, amount: u64) -> Result<()> {
        self.steps += amount;
        if self.steps > self.program.limits.loop_steps_per_reply {
            return Err(LIMIT);
        }
        Ok(())
    }
    fn variable(&self, name: &str) -> Result<Value> {
        let (id, field) = name
            .split_once('.')
            .map(|(n, k)| (n, Some(k)))
            .unwrap_or((name, None));
        let frame = self
            .stack
            .iter()
            .find(|f| f.body.index == id)
            .ok_or(SCOPE)?;
        match field {
            Some("index") => Ok((frame.iteration + 1).into()),
            Some(key) => frame.value().get(key).cloned().ok_or(SCOPE),
            None => Ok(frame.value()),
        }
    }
    fn expand(&self, s: &str) -> Result<String> {
        let mut rest = s;
        let mut out = String::with_capacity(s.len());
        while let Some((left, tail)) = rest.split_once("${") {
            out.push_str(left);
            let (key, after) = tail.split_once('}').ok_or(SCOPE)?;
            let value = self.variable(key)?;
            match value {
                Value::String(t) => out.push_str(&t),
                v => out.push_str(&v.to_string()),
            }
            if out.len() > PIECE {
                return Err(LIMIT);
            }
            rest = after;
        }
        out.push_str(rest);
        if out.len() > PIECE {
            return Err(LIMIT);
        }
        Ok(out)
    }
    fn fill_record(&self, value: &mut Value, budget: &mut usize) -> Result<()> {
        match value {
            Value::Object(map) if map.contains_key("$index") && map.len() == 1 => {
                *value = self.variable(map["$index"].as_str().ok_or(BAD)?)?;
                *budget = budget.checked_sub(value.to_string().len()).ok_or(LIMIT)?;
            }
            Value::Object(map) => {
                for v in map.values_mut() {
                    self.fill_record(v, budget)?
                }
            }
            Value::Array(items) => {
                for v in items {
                    self.fill_record(v, budget)?
                }
            }
            Value::String(t) => {
                *t = self.expand(t)?;
                *budget = budget.checked_sub(t.len()).ok_or(LIMIT)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn render(&mut self, op: Op, at: u64) -> Result<String> {
        let text = match op {
            Op::Text(t) => self.expand(&t)?,
            Op::Line(line) => {
                let mut prefix = self.expand(&line.prefix)?;
                let suffix = self.expand(&line.suffix)?;
                let fill = line
                    .bytes_including_lf
                    .checked_sub(prefix.len() + suffix.len() + 1)
                    .ok_or(Diagnostic("impossible_padding"))?;
                if prefix.contains(['\r', '\n']) || suffix.contains(['\r', '\n']) {
                    return Err(BAD);
                }
                prefix.reserve(fill + suffix.len() + 1);
                if line.fill == "varied-ascii" {
                    const ALPHABET: &[u8] =
                        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
                    for i in 0..fill {
                        if i % 8 == 0 {
                            self.random = self
                                .random
                                .wrapping_mul(6364136223846793005)
                                .wrapping_add(1442695040888963407)
                        }
                        prefix
                            .push(ALPHABET[((self.random >> (8 * (i % 8))) & 63) as usize] as char)
                    }
                } else {
                    prefix.push_str(&line.fill.repeat(fill));
                }
                prefix.push_str(&suffix);
                prefix.push('\n');
                prefix
            }
            Op::Rotate(list) => {
                self.expand(&list[self.stack.last().ok_or(SCOPE)?.iteration as usize % list.len()])?
            }
            Op::Choose(c) => {
                let sum: u64 = c.options.iter().map(|v| u64::from(v.weight)).sum();
                self.random = self
                    .random
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let mut pick = (self.random >> 16) % sum;
                let option = c
                    .options
                    .iter()
                    .find(|o| {
                        let n = u64::from(o.weight);
                        if pick < n {
                            true
                        } else {
                            pick -= n;
                            false
                        }
                    })
                    .ok_or(BAD)?;
                self.expand(&option.text)?
            }
            Op::Marker(marker) => {
                if self.markers.len() >= 64 {
                    self.markers.pop_first();
                }
                self.markers.insert(marker.name, at);
                self.expand(&marker.text)?
            }
            Op::Record(mut v) => {
                let mut budget = PIECE;
                self.fill_record(&mut v, &mut budget)?;
                let mut out = String::new();
                if self.program.kind == Kind::Json && self.records > 0 {
                    out.push(',')
                }
                out.push_str(&v.to_string());
                if self.program.kind == Kind::JsonLines {
                    out.push('\n')
                }
                out
            }
            Op::Row(fields) => {
                let csv = self.program.kind == Kind::Csv;
                let mut s = String::new();
                for (i, t) in fields.iter().enumerate() {
                    let val = self.expand(t)?;
                    if i > 0 {
                        s.push(if csv { ',' } else { '|' })
                    }
                    if csv {
                        s.push('"');
                        s.push_str(&val.replace('"', "\"\""));
                        s.push('"');
                    } else {
                        s.push_str(&val.replace('|', "\\|").replace('\n', "<br>"))
                    }
                    if s.len() > PIECE {
                        return Err(LIMIT);
                    }
                }
                s.push('\n');
                s
            }
            _ => return Err(BAD),
        };
        if text.len() > PIECE {
            return Err(LIMIT);
        }
        self.records += 1;
        Ok(text)
    }

    /// Advance a bounded number of actions even for all-empty control paths.
    fn next_piece(&mut self, at: u64) -> Result<()> {
        for _ in 0..4096 {
            if self.stack.is_empty() {
                self.closed = true;
                self.pending = match (self.program.kind, &self.program.fence) {
                    (Kind::Json, _) => "]".into(),
                    (Kind::Source, Some(_)) => "\n```\n".into(),
                    _ => String::new(),
                };
                return Ok(());
            }
            let f = self.stack.last_mut().ok_or(SCOPE)?;
            if f.pc == f.body.ops.len() {
                f.iteration += 1;
                f.pc = 0
            }
            if f.iteration >= f.body.times {
                self.stack.pop();
                continue;
            }
            let charge = if f.pc == 0 { 2 } else { 1 };
            let op = f.body.ops[f.pc].clone();
            f.pc += 1;
            self.tick(charge)?;
            match op {
                Op::Enter(body) => self.stack.push(Frame::new(body)),
                Op::Jump(test, stop) => {
                    if test.matches(&self.stack)? {
                        let i = if let Some(label) = &test.target {
                            self.stack
                                .iter()
                                .position(|f| &f.body.index == label)
                                .ok_or(SCOPE)?
                        } else {
                            self.stack.len() - 1
                        };
                        if stop {
                            self.stack.truncate(i)
                        } else {
                            self.stack.truncate(i + 1);
                            self.stack[i].pc = self.stack[i].body.ops.len()
                        }
                    }
                }
                other => {
                    self.pending = self.render(other, at)?;
                    if !self.pending.is_empty() {
                        return Ok(());
                    }
                }
            }
        }
        Err(Diagnostic("no_progress"))
    }

    pub fn chunk(&mut self, want: usize) -> Result<Option<String>> {
        if self.failed {
            return Err(Diagnostic("failed_cursor"));
        }
        if self.verified {
            return Ok(None);
        }
        let r = self.pull(want);
        if r.is_err() {
            self.failed = true;
        }
        r
    }

    fn pull(&mut self, want: usize) -> Result<Option<String>> {
        if !(4..=PIECE).contains(&want) {
            return Err(LIMIT);
        }
        let mut out = String::with_capacity(want);
        let initial = self.steps;
        while out.len() < want && self.steps - initial < 4096 {
            if self.offset >= self.pending.len() {
                if self.closed {
                    break;
                }
                self.offset = 0;
                self.next_piece(self.bytes + out.len() as u64)?;
                if self.bytes + out.len() as u64 + self.pending.len() as u64 > self.limit {
                    return Err(LIMIT);
                }
                if self.pending.is_empty() {
                    break;
                }
            }
            let mut end = (self.offset + want - out.len()).min(self.pending.len());
            while !self.pending.is_char_boundary(end) {
                end -= 1
            }
            if end == self.offset {
                break;
            }
            out.push_str(&self.pending[self.offset..end]);
            self.offset = end;
        }
        self.bytes += out.len() as u64;
        if self.bytes > self.limit {
            return Err(LIMIT);
        }
        if out.is_empty() {
            if !self.closed {
                return Err(Diagnostic("no_progress"));
            }
            if self.program.exact.is_some_and(|x| x != self.bytes)
                || self.program.items.is_some_and(|x| x != self.records)
                || self.program.tokens.is_some_and(|x| x != self.words)
            {
                return Err(Diagnostic("target_mismatch"));
            }
            self.verified = true;
            return Ok(None);
        }
        self.hash.update(out.as_bytes());
        for c in out.chars() {
            let word = !c.is_whitespace();
            if word && !self.in_word {
                self.words += 1
            }
            self.in_word = word;
        }
        Ok(Some(out))
    }
    pub fn digest(&self) -> String {
        format!("{:x}", self.hash.clone().finalize())
    }
    pub fn summary(&self) -> Value {
        json!({"recipe":self.program.fingerprint,"bytes":self.bytes,"items":self.records,"steps":self.steps,
            "approx_tokens":self.bytes.div_ceil(4),"whitespace_tokens":self.words,"markers":self.markers,
            "sha256":self.digest(),"complete":self.verified,"failed":self.failed})
    }
}

impl Program {
    /// Sample three regions with bounded working storage. Independent fixed
    /// lines and static strings permit indexed access. Stateful generators
    /// scan a cursor, without ever collecting the expanded payload.
    pub fn samples(self: &Arc<Self>, stop: impl Fn() -> bool) -> Result<Value> {
        let mut cursor = self.start(self.limits.payload_bytes_per_reply)?;
        let mut regions = Vec::new();
        let mut read = 0u64;
        if self.fence.is_none()
            && self.kind != Kind::Json
            && self.root.times > 0
            && self.root.ops.len() == 1
            && let Some(total) = self.root.exact
            && matches!(&self.root.ops[0],Op::Line(line) if line.fill!="varied-ascii")
        {
            for row in [0, self.root.times / 2, self.root.times - 1] {
                cursor.stack[0].iteration = row;
                let line = cursor.render(self.root.ops[0].clone(), row)?;
                let len = line.len();
                read += len as u64;
                let text = if len > 1024 {
                    format!(
                        "{}…{}",
                        &line[..line.floor_char_boundary(480)],
                        &line[line.ceil_char_boundary(len - 480)..]
                    )
                } else {
                    line
                };
                regions.push(json!({"offset":row*(total/self.root.times),"text":text,"row":row+1,"elided":len>1024}))
            }
            return Ok(
                json!({"method":"indexed_lines","regions":regions,"bytes":total,"read":read}),
            );
        }
        let total = match self.exact {
            Some(n) => n,
            None => {
                while cursor.chunk(PIECE)?.is_some() {
                    if stop() {
                        return Err(Diagnostic("sample_timeout"));
                    }
                }
                let n = cursor.bytes;
                read += n;
                cursor = self.start(self.limits.payload_bytes_per_reply)?;
                n
            }
        };
        let offsets = [
            0,
            (total / 2).saturating_sub(256),
            total.saturating_sub(512),
        ];
        let mut pieces = [String::new(), String::new(), String::new()];
        let mut starts = offsets;
        while let Some(fragment) = cursor.chunk(PIECE)? {
            if stop() {
                return Err(Diagnostic("sample_timeout"));
            }
            let end = cursor.bytes;
            let begin = end - fragment.len() as u64;
            for (i, &offset) in offsets.iter().enumerate() {
                if end <= offset || begin >= offset + 512 {
                    continue;
                }
                let a = fragment.ceil_char_boundary(offset.saturating_sub(begin) as usize);
                let b = fragment
                    .floor_char_boundary(((offset + 512 - begin) as usize).min(fragment.len()));
                if a < b {
                    if pieces[i].is_empty() {
                        starts[i] = begin + a as u64
                    }
                    pieces[i].push_str(&fragment[a..b])
                }
            }
        }
        for (i, piece) in pieces.into_iter().enumerate() {
            regions.push(json!({"offset":starts[i],"text":piece,"elided":false}))
        }
        Ok(
            json!({"method":"cursor_scan","regions":regions,"bytes":total,"read":read+cursor.bytes,"digest":cursor.digest()}),
        )
    }
}
