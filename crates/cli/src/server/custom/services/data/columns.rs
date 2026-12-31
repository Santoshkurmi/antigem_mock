use super::super::uploads;
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Formula {
    op: String,
    #[serde(default)]
    fields: Vec<String>,
}
impl Formula {
    fn evaluate(&self, id: &str, row: &Value) -> Result<Value> {
        if self.op == "identifier" {
            return Ok(json!(id));
        }
        let values = self
            .fields
            .iter()
            .map(|k| row.get(k).ok_or(CONSTRAINT))
            .collect::<Result<Vec<_>>>()?;
        match self.op.as_str() {
            "sum" | "multiply" => {
                let add = self.op == "sum";
                let mut total = if add { 0i64 } else { 1i64 };
                for v in values {
                    let n = v.as_i64().ok_or(CONSTRAINT)?;
                    total = if add {
                        total.checked_add(n)
                    } else {
                        total.checked_mul(n)
                    }
                    .ok_or(CONSTRAINT)?;
                }
                Ok(json!(total))
            }
            "join" => {
                let parts = values
                    .into_iter()
                    .map(|v| v.as_str().ok_or(CONSTRAINT))
                    .collect::<Result<Vec<_>>>()?;
                Ok(json!(parts.join(" ")))
            }
            "count" => Ok(json!(values[0].as_array().ok_or(CONSTRAINT)?.len())),
            _ => Err(INVALID_DATA),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Asset {
    pub table: String,
    pub row: String,
    pub mime: String,
    pub sha256: String,
    pub base64: String,
}
impl Asset {
    pub fn verify(&self, records: &Records, decode_media: bool) -> Result<usize> {
        if !records
            .rows
            .get(&self.table)
            .is_some_and(|r| r.contains_key(&self.row))
        {
            return Err(CONSTRAINT);
        }
        let bytes = STANDARD.decode(&self.base64).map_err(|_| CONSTRAINT)?;
        if bytes.len() > 65536 || hash(&bytes) != self.sha256 {
            return Err(CONSTRAINT);
        }
        if decode_media {
            uploads::inspect(&bytes, &self.mime)?;
        }
        Ok(bytes.len())
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Job {
    pub kind: String,
    pub state: String,
    pub due: u64,
}
pub(super) type Index = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

impl Collection {
    pub(super) fn check_extras(&self) -> Result<()> {
        if self.indexes.len() > 8
            || self.computed.len() > 8
            || self.cascade.iter().any(|f| !self.foreign.contains_key(f))
            || self.indexes.iter().any(|name| {
                !self.has(name)
                    || !matches!(
                        self.schema["properties"][name]["type"].as_str(),
                        Some("integer" | "string" | "boolean")
                    )
            })
        {
            return Err(INVALID_DATA);
        }
        for (name, formula) in &self.computed {
            if !self.has(name)
                || formula.fields.iter().any(|key| {
                    !self.has(key)
                        || self.computed.contains_key(key)
                        || self.hidden.contains(key) && !self.hidden.contains(name)
                })
            {
                return Err(INVALID_DATA);
            }
            let valid = match formula.op.as_str() {
                "identifier" => formula.fields.is_empty(),
                "count" => formula.fields.len() == 1,
                "sum" | "multiply" | "join" => (1..=8).contains(&formula.fields.len()),
                _ => false,
            };
            if !valid {
                return Err(INVALID_DATA);
            }
        }
        Ok(())
    }
    pub(super) fn compute(&self, id: &str, data: &mut Value) -> Result<()> {
        if !data.is_object() {
            return Err(CONSTRAINT);
        }
        for (key, formula) in &self.computed {
            data[key] = formula.evaluate(id, data)?;
        }
        Ok(())
    }
}
impl Records {
    pub(super) fn verify_links(&self, deep: bool) -> Result<()> {
        self.scheduler.verify()?;
        if self.jobs.len() > 128
            || self.assets.len() > 32
            || self.events.len() > EVENTS
            || self.receipts.len() > RECEIPTS
        {
            return Err(QUOTA);
        }
        let mut bytes = 0;
        for (id, item) in &self.assets {
            if !safe(id) {
                return Err(CONSTRAINT);
            }
            bytes += item.verify(self, deep)?;
        }
        if bytes > 262144 {
            return Err(QUOTA);
        }
        if self.jobs.iter().any(|(id, j)| {
            !safe(id)
                || !safe(&j.kind)
                || !matches!(
                    j.state.as_str(),
                    "pending" | "running" | "reconcile" | "complete" | "cancelled"
                )
        }) {
            return Err(CONSTRAINT);
        }
        Ok(())
    }
    pub(super) fn prune_assets(&mut self) {
        self.assets.retain(|_, asset| {
            self.rows
                .get(&asset.table)
                .is_some_and(|t| t.contains_key(&asset.row))
        });
    }
}

impl Model {
    pub(super) fn refresh(&self, records: &mut Records) -> Result<()> {
        let mut indexes = Index::new();
        for (name, rows) in &mut records.rows {
            let table = self.collections.get(name).ok_or(INVALID_DATA)?;
            for (id, row) in rows {
                table.compute(id, &mut row.data)?;
                for column in &table.indexes {
                    if let Some(value) = row.data.get(column).filter(|v| !v.is_null()) {
                        let index = indexes.entry(format!("{name}.{column}")).or_default();
                        index
                            .entry(value.to_string())
                            .or_default()
                            .insert(id.clone());
                    }
                }
            }
        }
        records.indexes = indexes;
        records.prune_assets();
        while records.events.len() > self.retention {
            records.events.pop_front();
        }
        Ok(())
    }

    pub(super) fn cascade_delete(
        &self,
        state: &mut Records,
        who: &Actor,
        table: &str,
        key: &str,
        changes: &mut Vec<Value>,
    ) -> Result<()> {
        let mut stack = vec![(table.to_owned(), key.to_owned())];
        while let Some((collection, id)) = stack.pop() {
            let Some(prior) = state.rows.get_mut(&collection).and_then(|m| m.remove(&id)) else {
                continue;
            };
            let current = self.collections.get(&collection).ok_or(INVALID_DATA)?;
            if current.permission(who, "delete")? != prior.owner {
                return Err(DENIED);
            }
            if collection != table || id != key {
                changes.push(json!({"collection":collection,"id":id,"action":"cascade"}));
            }
            for (child, details) in &self.collections {
                for field in &details.cascade {
                    if details.foreign.get(field) != Some(&collection) {
                        continue;
                    }
                    for (row, record) in state.rows.get(child).into_iter().flatten() {
                        if record.data[field] == id {
                            if stack.len() + changes.len() >= 256 {
                                return Err(QUOTA);
                            }
                            stack.push((child.clone(), row.clone()));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
