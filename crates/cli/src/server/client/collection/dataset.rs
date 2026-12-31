//! Bounded, UTF-8 iteration data. CSV is data and is never evaluated.
use super::*;
pub(super) type Variables = BTreeMap<String, String>;
const BAD: Diagnostic = Diagnostic("collection_dataset");

fn csv(input: &str) -> Result<Vec<Variables>> {
    if input.len() > 65536 {
        return Err(LIMIT);
    }
    let mut chars = input
        .strip_prefix('\u{feff}')
        .unwrap_or(input)
        .chars()
        .peekable();
    let mut records = vec![];
    let mut cells = vec![];
    while chars.peek().is_some() {
        let mut value = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            loop {
                match chars.next().ok_or(BAD)? {
                    '"' if chars.peek() == Some(&'"') => {
                        chars.next();
                        value.push('"')
                    }
                    '"' => break,
                    c => value.push(c),
                }
            }
        } else {
            while chars
                .peek()
                .is_some_and(|c| !matches!(c, ',' | '\r' | '\n'))
            {
                let ch = chars.next().unwrap();
                if ch == '"' {
                    return Err(BAD);
                }
                value.push(ch)
            }
        }
        cells.push(value);
        if cells.len() > 32 {
            return Err(LIMIT);
        }
        match chars.next() {
            Some(',') if chars.peek().is_some() => continue,
            Some(',') => cells.push(String::new()),
            Some('\r') if chars.next() != Some('\n') => return Err(BAD),
            Some('\r' | '\n') | None => (),
            _ => return Err(BAD),
        }
        records.push(std::mem::take(&mut cells));
        if records.len() > 17 {
            return Err(LIMIT);
        }
    }
    let (header, rows) = records.split_first().ok_or(BAD)?;
    if header.iter().collect::<BTreeSet<_>>().len() != header.len() {
        return Err(BAD);
    }
    rows.iter()
        .map(|row| {
            if row.len() != header.len() {
                return Err(BAD);
            }
            Ok(header.iter().cloned().zip(row.iter().cloned()).collect())
        })
        .collect()
}

pub(super) fn read(json: Option<Value>, text: Option<String>) -> Result<Vec<Variables>> {
    let rows = match (json, text) {
        (Some(Value::Array(rows)), None) => rows
            .into_iter()
            .map(|v| {
                v.as_object()
                    .ok_or(BAD)?
                    .iter()
                    .map(|(k, v)| {
                        let cell = match v {
                            Value::String(v) => v.clone(),
                            Value::Number(_) | Value::Bool(_) => v.to_string(),
                            _ => return Err(BAD),
                        };
                        Ok((k.clone(), cell))
                    })
                    .collect::<Result<Variables>>()
            })
            .collect::<Result<Vec<_>>>()?,
        (None, Some(s)) => csv(&s)?,
        (None, None) => vec![Variables::new()],
        _ => return Err(BAD),
    };
    if rows.is_empty() || rows.len() > 16 || json!(rows).to_string().len() > 65536 {
        return Err(BAD);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_and_empty_fields() {
        let v = csv("id,note,extra\r\n1,\"a,\"\"b\nmore\",\r\n2,test,").unwrap();
        assert_eq!(v[0]["note"], "a,\"b\nmore");
        assert_eq!(v[1]["extra"], "");
        for bad in [
            "a,b\n1",
            "a,a\n1,2",
            "a\n\"oops",
            "a\nx\"",
            "a\n\"x\"y",
            "a\rx",
        ] {
            assert!(csv(bad).is_err())
        }
    }
}
