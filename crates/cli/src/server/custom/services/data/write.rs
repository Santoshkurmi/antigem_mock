use super::*;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub(super) op: String,
    pub(super) collection: String,
    pub(super) id: Option<String>,
    pub(super) value: Option<Value>,
    pub(super) expected: Option<String>,
}

pub(super) fn single<'a>(parts: &'a Parts, name: &str) -> Result<Option<&'a str>> {
    let mut values = parts.headers.get_all(name).iter();
    let item = values
        .next()
        .map(|h| h.to_str().map_err(|_| BAD))
        .transpose()?;
    if values.next().is_some() {
        return Err(BAD);
    }
    Ok(item)
}
pub(super) fn decode_input(
    table: Option<&Collection>,
    request: &Parts,
    data: &[u8],
) -> Result<Value> {
    if data.len() > 131072 {
        return Err(QUOTA);
    }
    if request.headers.contains_key("content-encoding") {
        return Err(http::MEDIA);
    }
    match single(request, "content-type")?
        .unwrap_or_default()
        .split(';')
        .next()
        .map(str::trim)
    {
        Some("application/json") => decode(data, Format::Json),
        Some("application/x-www-form-urlencoded") => {
            let c = table.ok_or(BAD)?;
            let mut row = Map::new();
            for (key, val) in http::pairs(std::str::from_utf8(data).map_err(|_| BAD)?)? {
                let parsed = c.parse_field(&key, &val)?;
                if row.insert(key, parsed).is_some() {
                    return Err(BAD);
                }
            }
            Ok(Value::Object(row))
        }
        _ => Err(http::MEDIA),
    }
}
impl Records {
    pub(super) fn version(&self) -> String {
        format!("{}-{}", self.generation, self.revision)
    }
    pub(super) fn expire(&mut self, at: u64) -> Result<bool> {
        let mut removed = false;
        self.clock = self.clock.max(at);
        for rows in self.rows.values_mut() {
            let n = rows.len();
            rows.retain(|_, r| r.expires.is_none_or(|expiry| expiry > self.clock));
            removed |= n != rows.len();
        }
        if removed {
            self.revision = self.revision.checked_add(1).ok_or(QUOTA)?
        }
        let n = self.receipts.len();
        self.receipts.retain(|_, r| r.expires > self.clock);
        Ok(removed || self.receipts.len() != n)
    }
    fn tag(&self, who: &Actor, collection: &str, id: &str, row: &Row) -> String {
        let digest = hash(
            json!([
                who.service,
                who.tenant,
                who.run,
                collection,
                id,
                row.owner,
                self.generation,
                row.version
            ])
            .to_string()
            .as_bytes(),
        );
        format!("\"{digest}\"")
    }
    pub(super) fn event(&mut self, operation: &str, changes: &[Value]) {
        if self.events.len() == EVENTS {
            self.events.pop_front();
        }
        self.events
            .push_back(json!({"sequence":self.revision,"operation":operation,"changes":changes}));
    }
}

impl Model {
    pub(super) fn find(&self, path: &str) -> Result<(&String, &Collection)> {
        self.collections
            .iter()
            .find(|(name, c)| c.path.as_ref().unwrap_or(name).as_str() == path)
            .ok_or(EMPTY)
    }

    fn checkout(
        &self,
        check: &Checkout,
        records: &mut Records,
        value: &mut Value,
        version: u64,
        changes: &mut Vec<Value>,
    ) -> Result<()> {
        let payload = value
            .as_object()
            .filter(|p| p.keys().all(|k| matches!(k.as_str(), "items" | "coupon")))
            .ok_or(CONSTRAINT)?;
        let items = payload
            .get("items")
            .and_then(Value::as_array)
            .filter(|a| (1..=32).contains(&a.len()))
            .ok_or(CONSTRAINT)?;
        let discount = if let Some(token) = payload.get("coupon") {
            u64::from(
                *check
                    .coupons
                    .get(token.as_str().ok_or(CONSTRAINT)?)
                    .ok_or(CONSTRAINT)?,
            )
        } else {
            0
        };
        let mut total = 0u64;
        let mut visited = BTreeSet::new();
        for item in items {
            if item.as_object().is_none_or(|m| m.len() != 2) {
                return Err(CONSTRAINT);
            }
            let id = item["id"].as_str().filter(|s| safe(s)).ok_or(CONSTRAINT)?;
            if !visited.insert(id) {
                return Err(CONSTRAINT);
            }
            let qty = item["quantity"]
                .as_u64()
                .filter(|n| (1..=1000000).contains(n))
                .ok_or(CONSTRAINT)?;
            let product = records
                .rows
                .get_mut(&check.products)
                .and_then(|m| m.get_mut(id))
                .ok_or(EMPTY)?;
            let stock = product.data[&check.stock].as_u64().ok_or(CONSTRAINT)?;
            let price = product.data[&check.price].as_u64().ok_or(CONSTRAINT)?;
            let left = stock.checked_sub(qty).ok_or(CONFLICT)?;
            total = total
                .checked_add(price.checked_mul(qty).ok_or(CONSTRAINT)?)
                .ok_or(CONSTRAINT)?;
            product.data[&check.stock] = json!(left);
            product.version = version;
            changes.push(json!({"collection":check.products,"id":id,"action":"reserve"}));
        }
        let charge = total
            .checked_mul(100 - discount)
            .and_then(|n| n.checked_add(50))
            .ok_or(CONSTRAINT)?
            / 100;
        value["total_cents"] = json!(charge);
        Ok(())
    }

    pub(super) fn change(
        &self,
        state: &mut Records,
        who: &Actor,
        change: Change,
        changes: &mut Vec<Value>,
    ) -> Result<Answer> {
        self.stage_change(state, who, change, changes, false)
    }

    pub(super) fn stage_change(
        &self,
        state: &mut Records,
        who: &Actor,
        change: Change,
        changes: &mut Vec<Value>,
        replaced: bool,
    ) -> Result<Answer> {
        let Change {
            op,
            collection,
            id,
            value,
            expected,
        } = change;
        let table = self.collections.get(&collection).ok_or(EMPTY)?;
        let owner = table.permission(who, &op)?;
        let version = state.revision.checked_add(1).ok_or(QUOTA)?;
        let create = op == "create";
        if !matches!(op.as_str(), "create" | "replace" | "patch" | "delete")
            || id.is_none() != create
        {
            return Err(BAD);
        }
        if !create && table.checkout.is_some() {
            return Err(METHOD);
        }
        let mut document = if op == "delete" {
            if value.is_some() {
                return Err(BAD);
            }
            Value::Null
        } else {
            value.filter(Value::is_object).ok_or(BAD)?
        };
        if table
            .computed
            .keys()
            .any(|field| document.get(field).is_some())
        {
            return Err(CONSTRAINT);
        }
        let supplied = document.as_object_mut().map(take_id).transpose()?.flatten();
        let key = if let Some(id) = id {
            if !safe(&id) || supplied.as_ref().is_some_and(|v| v != &id) {
                return Err(BAD);
            }
            id
        } else if let Some(id) = supplied {
            id
        } else {
            loop {
                state.counter = state.counter.checked_add(1).ok_or(QUOTA)?;
                let v = format!(
                    "{}{}",
                    table.prefix.as_deref().unwrap_or("r"),
                    state.counter
                );
                if !state
                    .rows
                    .get(&collection)
                    .is_some_and(|m| m.contains_key(&v))
                {
                    break v;
                }
            }
        };
        let prior = state.rows.get(&collection).and_then(|rows| rows.get(&key));
        if create {
            if prior.is_some() {
                return Err(CONFLICT);
            }
            if expected.is_some() {
                return Err(PRECONDITION);
            }
            if !replaced && let Some(check) = &table.checkout {
                self.checkout(check, state, &mut document, version, changes)?;
            }
        } else {
            let previous = prior.filter(|r| r.owner == owner).ok_or(EMPTY)?;
            if let Some(token) = expected {
                if token != state.tag(who, &collection, &key, previous) {
                    return Err(PRECONDITION);
                }
            } else if table.conditional {
                return Err(REQUIRED);
            }
            if op == "patch" {
                let mut merged = previous.data.clone();
                for (k, v) in document.as_object().ok_or(BAD)? {
                    merged[k] = v.clone()
                }
                document = merged;
            }
        }
        changes.push(json!({"collection":collection,"id":key,"action":op}));
        if op == "delete" {
            self.cascade_delete(state, who, &collection, &key, changes)?;
            return Ok(Answer::new(200, json!({"deleted":key})));
        }
        table.compute(&key, &mut document)?;
        validate_value(&document)?;
        if !table.valid(&document)? {
            return Err(CONSTRAINT);
        }
        let row = Row {
            data: document,
            version,
            owner,
            expires: table.ttl_ms.map(|ms| state.clock.saturating_add(ms)),
        };
        let answer = Answer {
            status: if create { 201 } else { 200 },
            body: table.display(&key, &row),
            etag: Some(state.tag(who, &collection, &key, &row)),
        };
        state.rows.entry(collection).or_default().insert(key, row);
        Ok(answer)
    }

    pub(super) fn dispatch(
        &self,
        state: &mut Records,
        who: &Actor,
        path: &str,
        request: &Parts,
        data: &[u8],
    ) -> Result<Answer> {
        if let Some(program) = &self.program
            && let Some(input) = program.request(self, path, request, data)?
        {
            return program
                .execute(self, state, who, &input, None)?
                .answer
                .ok_or(BAD);
        }
        let method = request.method.as_str();
        let query = request.uri.query().unwrap_or("");
        let (collection, id) = match path.split_once('/') {
            Some((name, id)) if safe(id) => (name, Some(id)),
            Some(_) => return Err(EMPTY),
            None => (path, None),
        };
        if !query.is_empty() && (method != "GET" || id.is_some()) {
            return Err(BAD);
        }
        let expected = single(request, "if-match")?.map(str::to_owned);
        let (changes, operation) = if collection == "_batch" {
            if id.is_some() || method != "POST" {
                return Err(METHOD);
            }
            let items: Vec<Change> =
                serde_json::from_value(decode_input(None, request, data)?).map_err(|_| BAD)?;
            if !(1..=32).contains(&items.len()) || expected.is_some() {
                return Err(BAD);
            }
            if self.program.as_ref().is_some_and(|p| {
                items
                    .iter()
                    .any(|item| p.matches_change(&item.collection, &item.op))
            }) {
                return Err(METHOD);
            }
            (items, "batch")
        } else {
            let (table, c) = self.find(collection)?;
            let op = match (method, id) {
                ("GET", None) => return c.list(state, table, who, query),
                ("GET", Some(id)) => {
                    let owner = c.permission(who, "get")?;
                    let row = state
                        .rows
                        .get(table)
                        .and_then(|rows| rows.get(id))
                        .filter(|r| r.owner == owner)
                        .ok_or(EMPTY)?;
                    return Ok(Answer {
                        status: 200,
                        body: c.display(id, row),
                        etag: Some(state.tag(who, table, id, row)),
                    });
                }
                ("POST", None) => "create",
                ("PUT", Some(_)) => "replace",
                ("PATCH", Some(_)) => "patch",
                ("DELETE", Some(_)) => "delete",
                _ => return Err(METHOD),
            };
            let value = if op == "delete" {
                if !data.is_empty() {
                    return Err(BAD);
                }
                None
            } else {
                Some(decode_input(Some(c), request, data)?)
            };
            (
                vec![Change {
                    collection: table.clone(),
                    op: op.into(),
                    id: id.map(str::to_owned),
                    value,
                    expected,
                }],
                op,
            )
        };
        let key = single(request, "idempotency-key")?;
        if key.is_some_and(|s| !safe(s)) {
            return Err(BAD);
        }
        let receipt_key = key.map(|k| who.receipt_key(state, k));
        // Compare normalized typed input. JSON key order and whitespace are irrelevant.
        let digest = hash(json!([method, path, changes]).to_string().as_bytes());
        for change in &changes {
            self.collections
                .get(&change.collection)
                .ok_or(EMPTY)?
                .permission(who, &change.op)?;
        }
        if let Some(key) = &receipt_key
            && let Some(receipt) = state.receipts.get(key)
        {
            if digest != receipt.digest {
                return Err(CONFLICT);
            }
            return Ok(receipt.result.clone());
        }
        if receipt_key.is_some() && state.receipts.len() >= RECEIPTS {
            return Err(QUOTA);
        }
        let mut results = vec![];
        let mut affected = vec![];
        for change in changes {
            results.push(self.change(state, who, change, &mut affected)?);
        }
        // No mutation above is externally visible until the single SQLite commit.
        self.refresh(state)?;
        self.check(state)?;
        state.revision = state.revision.checked_add(1).ok_or(QUOTA)?;
        state.event(operation, &affected);
        while state.events.len() > self.retention {
            state.events.pop_front();
        }
        let answer = if operation == "batch" {
            Answer::new(200, json!({"results":results,"version":state.version()}))
        } else {
            results.pop().ok_or(BAD)?
        };
        if let Some(key) = receipt_key {
            state.receipts.insert(
                key,
                Receipt {
                    digest,
                    expires: state.clock.saturating_add(RECEIPT_TTL),
                    result: answer.clone(),
                },
            );
        }
        Ok(answer)
    }
}
