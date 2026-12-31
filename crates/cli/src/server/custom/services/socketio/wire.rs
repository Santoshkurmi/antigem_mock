use super::*;
#[derive(Clone)]
pub(super) enum Frame {
    Text(String),
    Binary(Vec<u8>),
}
impl Frame {
    pub fn polling(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Binary(v) => format!("b{}", STANDARD.encode(v)),
        }
    }
    pub fn into_ws(self) -> Message {
        match self {
            Self::Text(s) => Message::text(s),
            Self::Binary(v) => Message::binary(v),
        }
    }
}
pub(super) fn prefix(ns: &str) -> String {
    if ns == "root" {
        String::new()
    } else {
        format!("/{ns},")
    }
}
#[derive(Clone)]
pub(super) struct Packet {
    pub name: String,
    pub frames: Vec<Frame>,
}
impl Packet {
    pub fn single(name: &str, head: String) -> Self {
        Self {
            name: name.into(),
            frames: vec![Frame::Text(head)],
        }
    }
    pub fn simple(name: &str, code: u8, ns: &str, data: Value) -> Self {
        Self::single(name, format!("4{code}{}{data}", prefix(ns)))
    }
    pub fn error(ns: &str, reason: &str) -> Self {
        Self::simple("connect_error", 4, ns, json!({"message":reason}))
    }
    pub fn ack(ns: &str, id: u64, data: Value, bins: Vec<Vec<u8>>) -> Self {
        let kind = if bins.is_empty() {
            "3".into()
        } else {
            format!("6{}-", bins.len())
        };
        let mut packet = Self::single("ack", format!("4{kind}{}{id}{}", prefix(ns), json!([data])));
        packet.frames.extend(bins.into_iter().map(Frame::Binary));
        packet
    }
    pub fn bytes(&self) -> usize {
        self.frames
            .iter()
            .map(|f| match f {
                Frame::Text(v) => v.len(),
                Frame::Binary(v) => v.len(),
            })
            .sum()
    }
}
pub(super) enum Kind {
    Connect(Value),
    Disconnect,
    Ack(u64, Value),
    Event {
        event: String,
        id: Option<u64>,
        data: Value,
        attachments: usize,
    },
}
fn placeholders(v: &Value, expected: usize, used: &mut BTreeSet<usize>, depth: u8) -> Result<()> {
    if depth > 12 {
        return Err(BAD_PACKET);
    }
    if let Some(m) = v.as_object() {
        if m.contains_key("_placeholder") {
            let n = v["num"].as_u64().ok_or(BAD_PACKET)? as usize;
            if m.len() != 2 || v["_placeholder"] != true || n >= expected || !used.insert(n) {
                return Err(BAD_PACKET);
            }
        } else {
            for value in m.values() {
                placeholders(value, expected, used, depth + 1)?
            }
        }
    } else if let Some(values) = v.as_array() {
        for value in values {
            placeholders(value, expected, used, depth + 1)?
        }
    }
    Ok(())
}
pub(super) fn parse_message(text: &str) -> Result<(String, Kind)> {
    if text.len() > MAX_TEXT || text.is_empty() || !text.as_bytes()[0].is_ascii_digit() {
        return Err(BAD_PACKET);
    }
    let (tag, mut rest) = text.split_at(1);
    let attachments = if tag == "5" {
        let (count, body) = rest.split_once('-').ok_or(BAD_PACKET)?;
        if !matches!(count, "1" | "2" | "3" | "4") {
            return Err(BAD_PACKET);
        }
        rest = body;
        count.parse().map_err(|_| BAD_PACKET)?
    } else {
        0
    };
    let namespace = if let Some(value) = rest.strip_prefix('/') {
        let (name, after) = value.split_once(',').ok_or(BAD_PACKET)?;
        if !safe(name) || name == "root" {
            return Err(BAD_PACKET);
        }
        rest = after;
        name
    } else {
        "root"
    };
    let kind = match tag {
        "0" => {
            let auth = if rest.is_empty() {
                json!({})
            } else {
                decode(rest.as_bytes(), Format::Json).map_err(|_| BAD_PACKET)?
            };
            if !auth.is_object()
                || auth
                    .as_object()
                    .unwrap()
                    .keys()
                    .any(|k| !matches!(k.as_str(), "role" | "pid" | "offset"))
            {
                return Err(BAD_PACKET);
            }
            Kind::Connect(auth)
        }
        "1" if rest.is_empty() => Kind::Disconnect,
        "3" => {
            let count = rest.bytes().take_while(u8::is_ascii_digit).count();
            if !(1..=12).contains(&count) {
                return Err(BAD_PACKET);
            }
            let id = rest[..count].parse().map_err(|_| BAD_PACKET)?;
            let data: Vec<Value> =
                parse(&rest.as_bytes()[count..], Format::Json).map_err(|_| BAD_PACKET)?;
            if data.len() != 1 {
                return Err(BAD_PACKET);
            }
            payload(&data[0])?;
            Kind::Ack(id, data.into_iter().next().ok_or(BAD_PACKET)?)
        }
        "2" | "5" => {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 12 {
                return Err(BAD_PACKET);
            }
            let id = if digits == 0 {
                None
            } else {
                Some(rest[..digits].parse().map_err(|_| BAD_PACKET)?)
            };
            let mut values: Vec<Value> =
                parse(&rest.as_bytes()[digits..], Format::Json).map_err(|_| BAD_PACKET)?;
            if !(1..=2).contains(&values.len()) {
                return Err(BAD_PACKET);
            }
            let data = if values.len() == 2 {
                values.pop().unwrap()
            } else {
                Value::Null
            };
            let event = values[0]
                .as_str()
                .filter(|v| event_name(v))
                .ok_or(BAD_PACKET)?
                .to_owned();
            payload(&data)?;
            let mut seen = BTreeSet::new();
            placeholders(&data, attachments, &mut seen, 0)?;
            if seen.len() != attachments {
                return Err(BAD_PACKET);
            }
            Kind::Event {
                event,
                id,
                data,
                attachments,
            }
        }
        _ => return Err(BAD_PACKET),
    };
    Ok((namespace.into(), kind))
}
pub(super) fn polling(raw: &[u8]) -> Result<Vec<Frame>> {
    if raw.is_empty() || raw.len() > MAX_PAYLOAD {
        return Err(BAD_PACKET);
    }
    let mut packets = vec![];
    for text in std::str::from_utf8(raw)
        .map_err(|_| BAD_PACKET)?
        .split('\x1e')
    {
        if packets.len() >= 24 || text.is_empty() {
            return Err(BAD_PACKET);
        }
        if let Some(base64) = text.strip_prefix('b') {
            let bytes = STANDARD.decode(base64).map_err(|_| BAD_PACKET)?;
            if bytes.len() > MAX_BINARY {
                return Err(BAD_PACKET);
            }
            packets.push(Frame::Binary(bytes))
        } else {
            packets.push(Frame::Text(text.to_owned()))
        }
    }
    Ok(packets)
}
