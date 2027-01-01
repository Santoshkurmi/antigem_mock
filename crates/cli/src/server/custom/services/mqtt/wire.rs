//! MQTT 3.1.1, level 4. Reject non-canonical lengths before allocating.
use super::*;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub(super) struct Cursor<'a>(pub &'a [u8]);
impl<'a> Cursor<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (s, tail) = self.0.split_at_checked(n).ok_or(BAD)?;
        self.0 = tail;
        Ok(s)
    }
    pub fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn number(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn pid(&mut self) -> Result<u16> {
        let n = self.number()?;
        if n == 0 {
            return Err(BAD);
        }
        Ok(n)
    }
    pub fn string(&mut self) -> Result<String> {
        let n = self.number()?;
        text(self.take(n as usize)?)
    }
    pub fn finish(&self) -> Result<()> {
        if self.0.is_empty() { Ok(()) } else { Err(BAD) }
    }
}
fn text(bytes: &[u8]) -> Result<String> {
    let value = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    if bytes.len() > 512
        || value.contains('\0')
        || crate::server::client::credentials_in(value)
        || mock_core::pack::sensitive(value)
    {
        return Err(BAD);
    }
    Ok(value.to_owned())
}
pub fn label(buf: &mut Vec<u8>, s: &str) {
    buf.extend((s.len() as u16).to_be_bytes());
    buf.extend(s.as_bytes());
}
pub async fn read(r: &mut (impl AsyncRead + Unpin)) -> Result<(u8, Vec<u8>)> {
    let head = r.read_u8().await.map_err(|_| OFF)?;
    let a = r.read_u8().await.map_err(|_| BAD)?;
    let mut n = (a & 127) as usize;
    if a > 127 {
        let b = r.read_u8().await.map_err(|_| BAD)?;
        if b == 0 || b >= 128 {
            return Err(BAD);
        }
        n += 128 * b as usize;
    }
    if n > 2048 {
        return Err(BAD);
    }
    let mut data = vec![0; n];
    r.read_exact(&mut data).await.map_err(|_| BAD)?;
    Ok((head, data))
}
pub async fn write(w: &mut (impl AsyncWrite + Unpin), tag: u8, data: &[u8]) -> Result<()> {
    if data.len() > 2048 {
        return Err(BAD);
    }
    let mut out = vec![tag];
    let n = data.len();
    if n < 128 {
        out.push(n as u8)
    } else {
        out.push((n % 128) as u8 | 128);
        out.push((n / 128) as u8)
    }
    out.extend_from_slice(data);
    timeout(Duration::from_secs(1), w.write_all(&out))
        .await
        .map_err(|_| BUSY)?
        .map_err(|_| OFF)
}
#[derive(Clone, Debug)]
pub(super) struct Message {
    pub topic: String,
    pub text: String,
    pub qos: u8,
    pub retain: bool,
}
impl Message {
    pub fn checked(self) -> Result<Self> {
        if !topic(&self.topic, false) || self.qos > 1 {
            return Err(BAD);
        }
        text(self.text.as_bytes())?;
        Ok(self)
    }
    pub fn decode(tag: u8, bytes: &[u8]) -> Result<(Self, Option<u16>)> {
        let qos = (tag >> 1) & 3;
        if tag >> 4 != 3 || qos > 1 || (qos == 0 && tag & 8 != 0) {
            return Err(BAD);
        }
        let mut c = Cursor(bytes);
        let topic = c.string()?;
        let pid = if qos == 1 { Some(c.pid()?) } else { None };
        let m = Self {
            topic,
            text: text(c.0)?,
            qos,
            retain: tag & 1 != 0,
        }
        .checked()?;
        Ok((m, pid))
    }
    pub async fn send(&self, w: &mut (impl AsyncWrite + Unpin), pid: u16, dup: bool) -> Result<()> {
        let mut buf = vec![];
        label(&mut buf, &self.topic);
        if self.qos == 1 {
            buf.extend(pid.to_be_bytes())
        }
        buf.extend(self.text.as_bytes());
        write(
            w,
            0x30 | (self.qos << 1) | u8::from(self.retain) | (u8::from(dup) << 3),
            &buf,
        )
        .await
    }
}
pub(super) struct Login {
    pub tenant: String,
    pub device: String,
    pub pass: String,
    pub clean: bool,
    pub idle: Duration,
    pub will: Option<Message>,
}
impl Login {
    pub fn decode(data: &[u8]) -> Result<Self> {
        let mut c = Cursor(data);
        if c.string()? != "MQTT" || c.byte()? != 4 {
            return Err(VERSION);
        }
        let f = c.byte()?;
        if f & 1 != 0 || f & 4 == 0 && f & 56 != 0 || (f >> 3) & 3 > 1 {
            return Err(BAD);
        }
        if f & 192 != 192 {
            return Err(DENY);
        }
        let seconds = c.number()?;
        if seconds > 120 {
            return Err(BAD);
        }
        let idle = Duration::from_millis(if seconds == 0 {
            180000
        } else {
            u64::from(seconds) * 1500
        });
        let device = c.string()?;
        if device.is_empty() || device.len() > 23 || !safe(&device) {
            return Err(BAD);
        }
        let will = if f & 4 != 0 {
            Some(
                Message {
                    topic: c.string()?,
                    text: c.string()?,
                    qos: (f >> 3) & 3,
                    retain: f & 32 != 0,
                }
                .checked()?,
            )
        } else {
            None
        };
        let tenant = c.string()?;
        let pass = c.string()?;
        c.finish()?;
        Ok(Self {
            tenant,
            device,
            pass,
            clean: f & 2 != 0,
            idle,
            will,
        })
    }
}
pub fn topic(value: &str, filter: bool) -> bool {
    let parts: Vec<_> = value.split('/').collect();
    value.len() <= 128
        && parts.len() <= 8
        && parts.iter().enumerate().all(|(i, p)| {
            (filter && i > 0 && (*p == "+" || (*p == "#" && i + 1 == parts.len())))
                || (!p.is_empty()
                    && p.len() <= 32
                    && p.bytes()
                        .all(|v| v.is_ascii_alphanumeric() || b"_-.".contains(&v)))
        })
}
pub fn matches(filter: &str, name: &str) -> bool {
    let mut parts = name.split('/');
    for token in filter.split('/') {
        if token == "#" {
            return true;
        }
        let Some(v) = parts.next() else { return false };
        if token != "+" && token != v {
            return false;
        }
    }
    parts.next().is_none()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_filters() {
        for f in [
            "#",
            "a/#/c",
            "+/x",
            "a//b",
            "a/x+",
            "a/+b",
            "a/+/#/",
            "$SYS/hello",
        ] {
            assert!(!topic(f, true))
        }
        for f in ["a/#", "a/+/c", "a/b/+"] {
            assert!(topic(f, true));
            assert!(matches(f, "a/b/c"))
        }
        assert!(matches("a/#", "a"));
        assert!(!matches("a/+", "a"));
        assert!(!matches("a/+", "a/b/c"));
        assert!(!matches("a/#", "ab"));
    }
    #[test]
    fn rejects_invalid_flags_and_ids() {
        for h in [0x38, 0x34, 0x36, 0x32] {
            assert!(Message::decode(h, b"\x00\x01a\x00\x00").is_err())
        }
        assert!(Message::decode(0x32, b"\x00\x01a\x00\x01valid").is_ok())
    }
}
