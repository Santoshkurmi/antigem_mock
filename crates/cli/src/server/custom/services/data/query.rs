use super::*;
use std::cmp::Ordering;

fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64()?.partial_cmp(&y.as_f64()?),
        (Value::String(x), Value::String(y)) => Some(x.cmp(y)),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        _ => None,
    }
}
fn order(a: &Value, b: &Value) -> Ordering {
    if a.is_null() && b.is_null() {
        Ordering::Equal
    } else if a.is_null() {
        Ordering::Greater
    } else if b.is_null() {
        Ordering::Less
    } else {
        compare(a, b).unwrap_or_else(|| a.to_string().cmp(&b.to_string()))
    }
}
fn natural(raw: &str) -> Result<usize> {
    raw.parse::<usize>()
        .ok()
        .filter(|k| k.to_string() == raw)
        .ok_or(BAD)
}

impl Collection {
    pub(super) fn visible(&self, field: &str) -> bool {
        field == "id" || self.has(field) && !self.hidden.contains(field)
    }
    fn scalar(&self, field: &str) -> Result<&str> {
        if field == "id" {
            return Ok("string");
        }
        if !self.visible(field) {
            return Err(BAD);
        }
        self.schema["properties"][field]["type"]
            .as_str()
            .filter(|s| matches!(*s, "integer" | "number" | "string" | "boolean"))
            .ok_or(BAD)
    }
    pub(super) fn parse_field(&self, key: &str, text: &str) -> Result<Value> {
        let ty = if key == "id" {
            "string"
        } else {
            self.schema["properties"]
                .get(key)
                .and_then(|v| v["type"].as_str())
                .ok_or(BAD)?
        };
        match ty {
            "integer" => http::integer(text).map(|n| json!(n)).ok_or(BAD),
            "number" => serde_json::from_str::<Value>(text)
                .ok()
                .filter(Value::is_number)
                .ok_or(BAD),
            "string" => Ok(json!(text)),
            "boolean" if text == "false" || text == "true" => Ok(json!(text == "true")),
            _ => Err(BAD),
        }
    }
    pub(super) fn list(
        &self,
        state: &Records,
        table: &str,
        who: &Actor,
        query: &str,
    ) -> Result<Answer> {
        let owner = self.permission(who, "list")?;
        let mut offset = 0;
        let mut limit = 25;
        let mut sort = "id".to_string();
        let mut fields = None;
        let mut cursor = None;
        let mut conditions = vec![];
        let mut search = None;
        let mut aggregate = None;
        let mut config = BTreeMap::new();
        for (name, value) in http::pairs(query)? {
            if name == "cursor" {
                if cursor.replace(value).is_some() {
                    return Err(BAD);
                }
                continue;
            }
            if config.insert(name.clone(), value.clone()).is_some() {
                return Err(BAD);
            }
            match name.as_str() {
                "offset" => offset = natural(&value)?,
                "limit" => limit = natural(&value)?,
                "sort" => sort = value,
                "fields" => {
                    let selected = value.split(',').map(str::to_owned).collect::<BTreeSet<_>>();
                    if selected.iter().any(|k| !self.visible(k)) {
                        return Err(BAD);
                    }
                    fields = Some(selected);
                }
                "q" if value.len() <= 128 => search = Some(value.to_lowercase()),
                "aggregate" => {
                    let (kind, key) = value.split_once(':').ok_or(BAD)?;
                    if !matches!(kind, "sum" | "min" | "max" | "avg")
                        || !matches!(self.scalar(key)?, "integer" | "number")
                    {
                        return Err(BAD);
                    }
                    aggregate = Some((kind.to_owned(), key.to_owned()));
                }
                key => {
                    let (field, op) = key
                        .strip_prefix("filter[")
                        .and_then(|s| s.strip_suffix(']'))
                        .and_then(|s| s.split_once("]["))
                        .ok_or(BAD)?;
                    let ty = self.scalar(field)?;
                    if !matches!(
                        op,
                        "eq" | "ne" | "gt" | "gte" | "lt" | "lte" | "in" | "contains"
                    ) || op == "contains" && ty != "string"
                        || conditions.len() >= 16
                    {
                        return Err(BAD);
                    }
                    let operands = if op == "in" {
                        let values = value
                            .split(',')
                            .map(|text| self.parse_field(field, text))
                            .collect::<Result<Vec<_>>>()?;
                        if values.len() > 32 {
                            return Err(BAD);
                        }
                        values
                    } else {
                        vec![self.parse_field(field, &value)?]
                    };
                    conditions.push((field.to_owned(), op.to_owned(), operands));
                }
            }
        }
        let key = sort.strip_prefix('-').unwrap_or(&sort);
        self.scalar(key)?;
        if !(1..=100).contains(&limit)
            || offset > 2048
            || cursor.is_some() && config.contains_key("offset")
        {
            return Err(BAD);
        }
        config.remove("offset");
        let tag = hash(
            json!([who.context(), table, state.version(), config])
                .to_string()
                .as_bytes(),
        );
        if let Some(c) = cursor {
            let (pos, check) = c.split_once('.').ok_or(CURSOR)?;
            if check != tag {
                return Err(CURSOR);
            }
            offset = natural(pos).map_err(|_| CURSOR)?;
            if offset > 2048 {
                return Err(CURSOR);
            }
        }
        let index = conditions.iter().find_map(|(key, op, values)| {
            if op != "eq" {
                return None;
            }
            state
                .indexes
                .get(&format!("{table}.{key}"))
                .map(|data| data.get(&values[0].to_string()))
        });
        let mut matches = vec![];
        for (id, row) in state.rows.get(table).into_iter().flatten() {
            if row.owner != owner
                || index.is_some_and(|entries| entries.is_none_or(|ids| !ids.contains(id)))
            {
                continue;
            }
            let value = self.display(id, row);
            if let Some(query) = &search
                && !value
                    .as_object()
                    .ok_or(STORE)?
                    .values()
                    .any(|v| v.as_str().is_some_and(|s| s.to_lowercase().contains(query)))
            {
                continue;
            }
            if !conditions.iter().all(|(field, op, operands)| {
                let Some(item) = value.get(field) else {
                    return false;
                };
                let cmp = compare(item, &operands[0]);
                match op.as_str() {
                    "eq" => cmp == Some(Ordering::Equal),
                    "ne" => cmp.is_some_and(|c| c != Ordering::Equal),
                    "lt" => cmp == Some(Ordering::Less),
                    "gt" => cmp == Some(Ordering::Greater),
                    "lte" => cmp.is_some_and(|v| v != Ordering::Greater),
                    "gte" => cmp.is_some_and(|v| v != Ordering::Less),
                    "in" => operands.contains(item),
                    "contains" => item
                        .as_str()
                        .is_some_and(|s| s.contains(operands[0].as_str().unwrap_or(""))),
                    _ => false,
                }
            }) {
                continue;
            }
            matches.push(value);
        }
        matches.sort_by(|a, b| {
            let first = order(&a[key], &b[key]);
            let primary = if sort.starts_with('-') {
                first.reverse()
            } else {
                first
            };
            primary.then_with(|| order(&a["id"], &b["id"]))
        });
        let total = matches.len();
        let measured = if let Some((kind, key)) = aggregate {
            let values = matches
                .iter()
                .filter_map(|v| v[&key].as_f64())
                .collect::<Vec<_>>();
            let sum = values.iter().sum::<f64>();
            if !sum.is_finite() {
                return Err(BAD);
            }
            match kind.as_str() {
                "sum" => json!(sum),
                _ if values.is_empty() => Value::Null,
                "avg" => json!(sum / values.len() as f64),
                "min" => json!(values.into_iter().reduce(f64::min)),
                _ => json!(values.into_iter().reduce(f64::max)),
            }
        } else {
            Value::Null
        };
        let next = (offset + limit < total).then(|| format!("{}.{tag}", offset + limit));
        let mut data = matches
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect::<Vec<_>>();
        if let Some(keep) = fields {
            for value in &mut data {
                value
                    .as_object_mut()
                    .ok_or(STORE)?
                    .retain(|k, _| keep.contains(k));
            }
        }
        let mut result = Answer::new(
            200,
            json!({"data":data,"total":total,"aggregate":measured,"next":next}),
        );
        result.etag = Some(format!("\"{}\"", state.version()));
        Ok(result)
    }
}
