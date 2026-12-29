//! Single-document YAML, consumed as events so aliases are never expanded.
use crate::{Diagnostic, Result, decode::Budget};
use serde_json::{Map, Value};
use yaml_rust2::{
    parser::{Event, Parser},
    scanner::TScalarStyle,
};

type Reader<'a> = Parser<std::str::Chars<'a>>;
const INVALID: Diagnostic = Diagnostic("invalid_yaml");

pub fn load(text: &str, budget: &mut Budget) -> Result<Value> {
    if text.contains('\0') || text.lines().any(|s| s.starts_with('%')) {
        return Err(INVALID);
    }
    let mut reader = Parser::new_from_str(text);
    if next(&mut reader)? != Event::StreamStart || next(&mut reader)? != Event::DocumentStart {
        return Err(INVALID);
    }
    let first = next(&mut reader)?;
    let value = read(first, &mut reader, budget, 0)?;
    if next(&mut reader)? != Event::DocumentEnd || next(&mut reader)? != Event::StreamEnd {
        return Err(INVALID);
    }
    Ok(value)
}

fn next(reader: &mut Reader) -> Result<Event> {
    reader.next_token().map(|p| p.0).map_err(|_| INVALID)
}
fn read(event: Event, reader: &mut Reader, budget: &mut Budget, depth: usize) -> Result<Value> {
    budget.visit(depth)?;
    match event {
        Event::MappingStart(0, None) => {
            let mut map = Map::new();
            loop {
                let key = match next(reader)? {
                    Event::MappingEnd => break,
                    Event::Scalar(k, _, 0, None) if !k.is_empty() && k != "<<" => k,
                    _ => return Err(INVALID),
                };
                Budget::scalar(&key)?;
                if map.contains_key(&key) {
                    return Err(Diagnostic("duplicate_key"));
                }
                let value = read(next(reader)?, reader, budget, depth + 1)?;
                map.insert(key, value);
            }
            Ok(map.into())
        }
        Event::SequenceStart(0, None) => {
            let mut array = vec![];
            loop {
                let item = next(reader)?;
                if item == Event::SequenceEnd {
                    break;
                }
                array.push(read(item, reader, budget, depth + 1)?);
            }
            Ok(array.into())
        }
        Event::Scalar(s, style, 0, None) => {
            Budget::scalar(&s)?;
            if style == TScalarStyle::Plain {
                match s.as_str() {
                    "null" => return Ok(Value::Null),
                    "true" => return Ok(true.into()),
                    "false" => return Ok(false.into()),
                    "" | "~" | ".inf" | "-.inf" | ".nan" => return Err(INVALID),
                    _ => {}
                }
                if s.starts_with(|c: char| c == '-' || c.is_ascii_digit())
                    && s.bytes().all(|c| b"0123456789-+.eE".contains(&c))
                {
                    let n: serde_json::Number = serde_json::from_str(&s).map_err(|_| INVALID)?;
                    return Ok(Value::Number(n));
                }
            }
            Ok(s.into())
        }
        _ => Err(INVALID),
    }
}
