//! Both parsers produce the same bounded JSON tree before typed deserialization.
//! Reject duplicate members before serde_json::Value can replace the old value.
use crate::{Diagnostic, MAX_DEPTH, MAX_INPUT, MAX_NODES, MAX_TEXT, Result};
use serde::de::{self, DeserializeOwned, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug)]
pub enum Format {
    Json,
    Yaml,
}

pub fn parse<T: DeserializeOwned>(input: &[u8], format: Format) -> Result<T> {
    serde_json::from_value(decode(input, format)?).map_err(|_| Diagnostic("invalid_contract"))
}

pub fn decode(input: &[u8], format: Format) -> Result<Value> {
    if input.len() > MAX_INPUT {
        return Err(Diagnostic("input_limit"));
    }
    let text = std::str::from_utf8(input).map_err(|_| Diagnostic("invalid_utf8"))?;
    let mut budget = Budget(MAX_NODES);
    match format {
        Format::Json => {
            let mut reader = serde_json::Deserializer::from_str(text);
            let value = Node {
                budget: &mut budget,
                depth: 0,
            }
            .deserialize(&mut reader)
            .map_err(json_error)?;
            reader.end().map_err(json_error)?;
            Ok(value)
        }
        #[cfg(feature = "yaml")]
        Format::Yaml => crate::yaml::load(text, &mut budget),
        #[cfg(not(feature = "yaml"))]
        Format::Yaml => Err(Diagnostic("yaml_disabled")),
    }
}

pub(crate) struct Budget(usize);
impl Budget {
    pub fn visit(&mut self, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(Diagnostic("depth_limit"));
        }
        self.0 = self.0.checked_sub(1).ok_or(Diagnostic("node_limit"))?;
        Ok(())
    }
    pub fn scalar(s: &str) -> Result<()> {
        if s.len() > MAX_TEXT {
            return Err(Diagnostic("scalar_limit"));
        }
        Ok(())
    }
}

// Return stable codes only. Parser messages can contain private request values.
fn json_error(err: serde_json::Error) -> Diagnostic {
    let message = err.to_string();
    for code in ["depth_limit", "node_limit", "scalar_limit", "duplicate_key"] {
        if message.split_whitespace().next() == Some(code) {
            return Diagnostic(code);
        }
    }
    Diagnostic("invalid_json")
}

struct Node<'a> {
    budget: &'a mut Budget,
    depth: usize,
}

impl<'de> DeserializeSeed<'de> for Node<'_> {
    type Value = Value;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> std::result::Result<Value, D::Error> {
        self.budget.visit(self.depth).map_err(de::Error::custom)?;
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Node<'_> {
    type Value = Value;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("JSON value")
    }
    fn visit_bool<E>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_unit<E>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Value, E> {
        Budget::scalar(v).map_err(E::custom)?;
        Ok(v.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Value, A::Error> {
        let mut items = vec![];
        while let Some(v) = seq.next_element_seed(Node {
            budget: self.budget,
            depth: self.depth + 1,
        })? {
            items.push(v)
        }
        Ok(items.into())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Value, A::Error> {
        let mut items = Map::new();
        while let Some(k) = map.next_key::<String>()? {
            Budget::scalar(&k).map_err(de::Error::custom)?;
            if items.contains_key(&k) {
                return Err(de::Error::custom("duplicate_key"));
            }
            items.insert(
                k,
                map.next_value_seed(Node {
                    budget: self.budget,
                    depth: self.depth + 1,
                })?,
            );
        }
        Ok(items.into())
    }
}
