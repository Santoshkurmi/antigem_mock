use super::*;
use std::fmt::Write as _;
pub(super) const MAX: usize = 1024;

pub(super) fn unhex(s: &str) -> Result<Vec<u8>> {
    if s.len() > MAX * 2 || !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(BAD);
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| BAD))
        .collect()
}
pub(super) fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(s, "{b:02x}").unwrap()
    }
    s
}
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Frame {
    Delimiter,
    Fixed,
    Prefix,
    Datagram,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Endian {
    Big,
    Little,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    name: String,
    offset: usize,
    size: usize,
    kind: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::server::custom::services) struct Profile {
    schema: String,
    pub(super) transport: String,
    framing: Frame,
    endian: Endian,
    size: Option<usize>,
    delimiter: Option<u8>,
    pub(super) capacity: usize,
    pub(super) idle_ms: u64,
    #[serde(default)]
    pub(super) lose_every: u32,
    #[serde(default)]
    pub(super) reverse_pairs: bool,
    #[serde(default)]
    fields: Vec<Field>,
    response: String,
    reply_hex: Option<String>,
}
impl Profile {
    pub(in crate::server::custom::services) fn compile(v: &Value) -> Result<Self> {
        files::screen(v)?;
        let p: Self = serde_json::from_value(v.clone()).map_err(|_| BAD)?;
        let datagram = p.framing == Frame::Datagram;
        if p.schema != "antigem.peer/v1"
            || p.transport != if datagram { "udp" } else { "tcp" }
            || p.delimiter.is_some() != (p.framing == Frame::Delimiter)
            || p.size.is_some() != (p.framing == Frame::Fixed)
            || p.size.is_some_and(|s| !(1..=MAX).contains(&s))
            || !(1..=16).contains(&p.capacity)
            || !(100..=30000).contains(&p.idle_ms)
            || (!datagram && (p.lose_every != 0 || p.reverse_pairs))
            || !matches!(
                p.response.as_str(),
                "echo" | "upper" | "sequence" | "literal"
            )
            || p.reply_hex.is_some() != (p.response == "literal")
            || p.fields.len() > 16
        {
            return Err(BAD);
        }
        let mut names = BTreeSet::new();
        for f in &p.fields {
            if !safe(&f.name)
                || !names.insert(&f.name)
                || f.offset.saturating_add(f.size) > p.size.unwrap_or(MAX)
                || !(1..=128).contains(&f.size)
                || !matches!(
                    (f.kind.as_str(), f.size),
                    ("u16", 2) | ("u32", 4) | ("utf8" | "hex", _)
                )
            {
                return Err(BAD);
            }
        }
        if let Some(s) = &p.reply_hex {
            let bytes = unhex(s)?;
            if crate::server::client::credentials_in(&String::from_utf8_lossy(&bytes)) {
                return Err(DENY);
            }
            p.pack(&bytes)?;
        }
        if p.response == "sequence" && (p.size.is_some_and(|n| n != 4) || p.delimiter.is_some()) {
            return Err(BAD);
        }
        Ok(p)
    }
    pub(super) fn idle(&self) -> Duration {
        Duration::from_millis(self.idle_ms)
    }
    pub(super) fn udp(&self) -> bool {
        self.framing == Frame::Datagram
    }
    pub(super) fn fields(&self, bytes: &[u8]) -> Result<Value> {
        let mut out = json!({});
        for f in &self.fields {
            let b = bytes.get(f.offset..f.offset + f.size).ok_or(BAD)?;
            out[&f.name] = match f.kind.as_str() {
                "utf8" => json!(std::str::from_utf8(b).map_err(|_| BAD)?),
                "hex" => json!(hex(b)),
                _ => {
                    let mut n = 0u32;
                    for i in 0..b.len() {
                        let index = match self.endian {
                            Endian::Big => i,
                            Endian::Little => b.len() - 1 - i,
                        };
                        n = (n << 8) | u32::from(b[index])
                    }
                    json!(n)
                }
            }
        }
        Ok(out)
    }
    pub(super) fn reply(&self, b: &[u8], sequence: u32) -> Result<Vec<u8>> {
        self.fields(b)?;
        let data = match self.response.as_str() {
            "literal" => unhex(self.reply_hex.as_deref().ok_or(BAD)?)?,
            "sequence" => match self.endian {
                Endian::Big => sequence.to_be_bytes(),
                Endian::Little => sequence.to_le_bytes(),
            }
            .to_vec(),
            "upper" => b.to_ascii_uppercase(),
            _ => b.to_vec(),
        };
        let packet = self.pack(&data)?;
        if packet.len() > b.len() + 8 {
            return Err(BAD);
        }
        Ok(packet)
    }
    pub(super) fn pack(&self, b: &[u8]) -> Result<Vec<u8>> {
        if b.len() > MAX
            || self.size.is_some_and(|s| s != b.len())
            || self.delimiter.is_some_and(|v| b.contains(&v))
        {
            return Err(BAD);
        }
        let mut data = Vec::new();
        if self.framing == Frame::Prefix {
            let len = b.len() as u16;
            data.extend(match self.endian {
                Endian::Little => len.to_le_bytes(),
                Endian::Big => len.to_be_bytes(),
            })
        }
        data.extend_from_slice(b);
        data.extend(self.delimiter);
        Ok(data)
    }
    // Keep an incomplete suffix across reads. A declared length never reserves memory.
    pub(super) fn take(&self, buf: &mut Vec<u8>) -> Result<Option<Vec<u8>>> {
        let (head, n, tail) = match self.framing {
            Frame::Fixed => (0, self.size.ok_or(BAD)?, 0),
            Frame::Prefix => {
                let Some(pair) = buf.first_chunk::<2>() else {
                    return Ok(None);
                };
                let n = match self.endian {
                    Endian::Little => u16::from_le_bytes(*pair),
                    Endian::Big => u16::from_be_bytes(*pair),
                };
                (2, usize::from(n), 0)
            }
            Frame::Delimiter => {
                let marker = self.delimiter.ok_or(BAD)?;
                match buf.iter().position(|v| *v == marker) {
                    Some(n) => (0, n, 1),
                    None if buf.len() <= MAX => return Ok(None),
                    None => return Err(BAD),
                }
            }
            Frame::Datagram => return Err(BAD),
        };
        if n > MAX {
            return Err(BAD);
        }
        if buf.len() < head + n + tail {
            return Ok(None);
        }
        let v = buf[head..head + n].to_vec();
        buf.drain(..head + n + tail);
        Ok(Some(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_splits_and_coalesced() {
        for (mode, size, delimiter) in [
            ("fixed", Some(3), None),
            ("delimiter", None, Some(10)),
            ("prefix", None, None),
        ] {
            for endian in ["big", "little"] {
                let p=Profile::compile(&json!({"schema":"antigem.peer/v1","transport":"tcp","framing":mode,"size":size,"delimiter":delimiter,"endian":endian,"capacity":1,"idle_ms":1000,"response":"echo"})).unwrap();
                let packet = p.pack(b"abc").unwrap();
                for i in 0..packet.len() {
                    let mut b = packet[..i].to_vec();
                    assert!(p.take(&mut b).unwrap().is_none());
                    b.extend(&packet[i..]);
                    b.extend(&packet);
                    for _ in 0..2 {
                        assert_eq!(p.take(&mut b).unwrap().unwrap(), b"abc")
                    }
                    assert!(b.is_empty())
                }
            }
        }
    }
}
