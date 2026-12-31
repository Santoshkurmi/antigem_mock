use super::*;
const REPLY: Diagnostic = Diagnostic("flow_error_response");
fn read<'a>(value: &'a Value, field: &str) -> Option<&'a Value> {
    let mut v = value;
    for key in field.split('.') {
        v = if v.is_array() {
            v.get(key.parse::<usize>().ok()?)?
        } else {
            v.get(key)?
        };
    }
    Some(v)
}
fn resolve(value: &Value, vars: &Vars) -> Result<Value> {
    let Some((name, field, cast)) = reference(value)? else {
        return Ok(value.clone());
    };
    let item = vars.get(name).ok_or(UNBOUND)?;
    let result = if let Some(path) = field {
        read(item, path)
            .or_else(|| value.get("default"))
            .ok_or(UNBOUND)?
    } else {
        item
    };
    if cast.is_some_and(|ty| !ty.matches(result)) {
        return Err(TYPE);
    }
    Ok(result.clone())
}
fn integer(v: &Value) -> Result<i64> {
    v.as_i64().ok_or(TYPE)
}
fn number(op: &str, left: &Value, right: Option<&Value>) -> Result<Value> {
    if op == "sum" {
        let mut total = 0i64;
        for n in left.as_array().ok_or(TYPE)? {
            total = total.checked_add(integer(n)?).ok_or(CONSTRAINT)?;
        }
        return Ok(json!(total));
    }
    let a = integer(left)?;
    let b = integer(right.ok_or(TYPE)?)?;
    let out = match op {
        "add" => a.checked_add(b),
        "subtract" => a.checked_sub(b),
        "multiply" => a.checked_mul(b),
        "divide" => a.checked_div(b),
        "discount" if a >= 0 && (0..=100).contains(&b) => a
            .checked_mul(100 - b)
            .and_then(|v| v.checked_add(50))
            .map(|v| v / 100),
        _ => None,
    };
    Ok(json!(out.ok_or(CONSTRAINT)?))
}
fn compare(op: &str, a: &Value, b: &Value) -> Result<bool> {
    Ok(match op {
        "eq" => a == b,
        "ne" => a != b,
        "gte" => integer(a)? >= integer(b)?,
        "gt" => integer(a)? > integer(b)?,
        "lt" => integer(a)? < integer(b)?,
        "lte" => integer(a)? <= integer(b)?,
        _ => return Err(TYPE),
    })
}
fn string(v: Value) -> Result<String> {
    v.as_str()
        .filter(|s| s.len() <= 256)
        .map(str::to_owned)
        .ok_or(TYPE)
}
struct Machine<'a> {
    program: &'a Program,
    model: &'a Model,
    actor: &'a Actor,
    request: &'a Request,
    controls: Option<&'a Controls>,
    out: Outcome,
    index: u64,
    bytes: usize,
    script_calls: u8,
}
impl Machine<'_> {
    fn before(&mut self, key: &str, scope: &Vars) -> Result<()> {
        if self.index >= STEPS {
            return Err(BUDGET);
        }
        if let Some(c) = self.controls {
            let cancel = c.cancel_at.as_deref() == Some(key);
            let pause = c.steps.is_some_and(|steps| self.index >= steps)
                || !c.ignore_breakpoints
                    && self.index >= c.after
                    && (c.breakpoints.contains(key)
                        || self.program.graph.breakpoints.contains(key));
            if cancel || pause {
                let summary = scope
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            if protected(k) {
                                json!("[masked]")
                            } else {
                                mask(v, 0)
                            },
                        )
                    })
                    .collect::<Map<_, _>>();
                self.out.marker = Some(json!({"at":key,"index":self.index,"variables":summary}));
                return Err(if cancel { CANCEL } else { HALT });
            }
        }
        self.index += 1;
        Ok(())
    }
    fn fail(&mut self, status: u16, code: &str) -> Diagnostic {
        self.out.answer = Some(Answer::new(status, json!({"error":{"code":code}})));
        REPLY
    }
    fn call(
        &mut self,
        state: &mut Records,
        name: &str,
        input: Value,
        depth: usize,
    ) -> Result<Value> {
        let program = self.program;
        let f = program.graph.functions.get(name).ok_or(UNBOUND)?;
        if depth > 8 || !f.input.matches(&input) {
            return Err(TYPE);
        }
        let mut scope = Vars::from([("input".into(), input)]);
        let mut current = f.entry.as_str();
        loop {
            let key = format!("{name}.{current}");
            let node = f.nodes.get(current).ok_or(UNBOUND)?;
            self.before(&key, &scope)?;
            let pos = self.out.log.len();
            let start = self.out.elapsed;
            let data = &program.source["functions"][name]["nodes"][current];
            self.out.log.push(json!({"id":key,"kind":data["kind"],"revision":f.revision,"at_ms":start,"depth":depth}));
            let mut next = node.edges().first().copied();
            let get = |v: &Value| resolve(v, &scope);
            let value = match node {
                Node::Parameter {
                    source,
                    field,
                    value_type,
                    default,
                    ..
                } => {
                    let root = match source.as_str() {
                        "body" => self.request.body.clone(),
                        "params" => json!({"id":self.request.id}),
                        "headers" => json!(self.request.headers),
                        "query" => json!(self.request.params()),
                        _ => return Err(TYPE),
                    };
                    let item = if let Some(field) = field {
                        root.get(field).or(default.as_ref()).ok_or(UNBOUND)?.clone()
                    } else {
                        root
                    };
                    if !value_type.matches(&item) {
                        return Err(TYPE);
                    }
                    item
                }
                Node::Validate { value, .. } => {
                    let item = get(value)?;
                    let issues = program.schemas[&key].validate(&item, "", 8)?;
                    if !issues.is_empty() {
                        self.out.answer = Some(Answer::new(
                            422,
                            json!({"error":{"code":"validation_failed"},
                            "issues":issues.iter().map(|e|json!({"path":e.path,"code":e.code})).collect::<Vec<_>>()}),
                        ));
                        return Err(REPLY);
                    }
                    item
                }
                Node::Lookup { table, id, .. } => {
                    let id = string(get(id)?)?;
                    let col = &self.model.collections[table];
                    let owner = col.permission(self.actor, "get")?;
                    let row = state
                        .rows
                        .get(table)
                        .and_then(|t| t.get(&id))
                        .filter(|v| v.owner == owner)
                        .ok_or(EMPTY)?;
                    col.display(&id, row)
                }
                Node::List { table, .. } => {
                    self.model.collections[table]
                        .list(state, table, self.actor, &self.request.query)?
                        .body
                }
                Node::Map { fields, .. } => Value::Object(
                    fields
                        .iter()
                        .map(|(k, v)| Ok((k.clone(), get(v)?)))
                        .collect::<Result<Map<_, _>>>()?,
                ),
                Node::Calculate {
                    op, left, right, ..
                } => number(
                    op,
                    &get(left)?,
                    right.as_ref().map(get).transpose()?.as_ref(),
                )?,
                Node::Branch {
                    op,
                    left,
                    right,
                    yes,
                    no,
                } => {
                    let pass = compare(op, &get(left)?, &get(right)?)?;
                    next = Some(if pass { yes } else { no });
                    json!(pass)
                }
                Node::Call { flow, value, .. } => self.call(state, flow, get(value)?, depth + 1)?,
                Node::Loop {
                    items, limit, flow, ..
                } => {
                    let list = get(items)?;
                    let array = list.as_array().ok_or(TYPE)?;
                    if array.len() > *limit {
                        return Err(BUDGET);
                    }
                    let mut results = Vec::new();
                    for item in array {
                        results.push(self.call(state, flow, item.clone(), depth + 1)?)
                    }
                    Value::Array(results)
                }
                Node::Parallel { lanes, .. } => {
                    // Lanes have disjoint read/write sets. Their virtual clocks
                    // overlap, and the transaction becomes visible only after join.
                    let mut values = Map::new();
                    let mut latest = start;
                    for (id, lane) in lanes {
                        self.out.elapsed = start;
                        let first = self.out.log.len();
                        let value = self.call(state, &lane.flow, get(&lane.value)?, depth + 1)?;
                        for item in &mut self.out.log[first..] {
                            if item.get("lane").is_none() {
                                item["lane"] = json!(id)
                            }
                        }
                        values.insert(id.clone(), value);
                        latest = latest.max(self.out.elapsed)
                    }
                    self.out.elapsed = latest;
                    Value::Object(values)
                }
                Node::Join { of, .. } => scope.get(of).ok_or(JOIN)?.clone(),
                Node::Transaction {
                    table,
                    op,
                    id,
                    value,
                    etag,
                    ..
                } => {
                    let change = write::Change {
                        collection: table.clone(),
                        op: op.clone(),
                        id: id.as_ref().map(get).transpose()?.map(string).transpose()?,
                        value: value.as_ref().map(get).transpose()?,
                        expected: etag
                            .as_ref()
                            .map(get)
                            .transpose()?
                            .map(string)
                            .transpose()?,
                    };
                    let route = &program.graph.routes[self.request.route];
                    self.model
                        .stage_change(
                            state,
                            self.actor,
                            change,
                            &mut self.out.changes,
                            route.collection == *table && route.operation == *op,
                        )?
                        .body
                }
                Node::Wait { ms, .. } => {
                    self.out.elapsed = self
                        .out
                        .elapsed
                        .checked_add(*ms)
                        .filter(|t| *t <= MAX_TIME)
                        .ok_or(BUDGET)?;
                    json!(ms)
                }
                Node::Event { name, value, .. } => {
                    let v = get(value)?;
                    if self.out.events.len() >= 16 || v.to_string().len() > 8192 || mask(&v, 0) != v
                    {
                        return Err(CONSTRAINT);
                    }
                    self.out.events.push(json!({"name":name,"data":v}));
                    v
                }
                Node::Return { value } => get(value)?,
                Node::Error { status, code } => return Err(self.fail(*status, code)),
            };
            let value = if let Some(rule) = program.hooks.get("workflow", &self.actor.service, &key)
            {
                self.script_calls += 1;
                if self.script_calls > 8 {
                    return Err(BUDGET);
                }
                let mut rows = vec![];
                for projection in &rule.spec.reads {
                    let col = &self.model.collections[&projection.table];
                    let owner = col.permission(self.actor, "get")?;
                    let row = state
                        .rows
                        .get(&projection.table)
                        .and_then(|rows| rows.get(&projection.id))
                        .filter(|r| r.owner == owner)
                        .ok_or(EMPTY)?;
                    rows.push(json!({"table":projection.table,"id":projection.id,"data":col.display(&projection.id,row)}));
                }
                let output=rule.live(scripts::Input{
                    request:json!({"body":self.request.body,"query":self.request.params(),"headers":self.request.headers}),
                    value, rows, now_ms:self.out.elapsed, ..Default::default()
                })?;
                match node {
                    Node::Calculate { .. } if !output.value.is_i64() => return Err(TYPE),
                    Node::Map { .. } if !output.value.is_object() => return Err(TYPE),
                    _ => (),
                }
                for event in output.events {
                    if self.out.events.len() >= 16
                        || event.to_string().len() > 8192
                        || mask(&event, 0) != event
                    {
                        return Err(CONSTRAINT);
                    }
                    self.out.events.push(event)
                }
                self.out.log[pos]["script"] = json!(true);
                output.value
            } else {
                value
            };
            let bytes = value.to_string().len();
            self.bytes += bytes;
            if self.bytes > 2097152 || bytes > 131072 {
                return Err(BUDGET);
            }
            self.out.log[pos]["until_ms"] = json!(self.out.elapsed);
            if self.controls.is_some() {
                let peek = mask(&value, 0);
                self.out.log[pos]["value"] = if protected(current) || peek.to_string().len() > 1024
                {
                    json!("[masked]")
                } else {
                    peek
                };
            }
            if let Some(dest) = next {
                scope.insert(current.into(), value);
                current = dest
            } else {
                if !f.output.matches(&value) {
                    return Err(TYPE);
                }
                return Ok(value);
            }
        }
    }
}
impl Request {
    fn params(&self) -> BTreeMap<String, String> {
        form_urlencoded::parse(self.query.as_bytes())
            .into_owned()
            .collect()
    }
}
impl Program {
    pub(in crate::server::custom::services::data) fn mutates(&self, input: &Request) -> bool {
        !matches!(
            self.graph.routes[input.route].operation.as_str(),
            "get" | "list"
        )
    }
    pub(in crate::server::custom::services::data) fn matches_change(
        &self,
        collection: &str,
        op: &str,
    ) -> bool {
        self.graph
            .routes
            .iter()
            .any(|r| r.collection == collection && r.operation == op)
    }
    pub(in crate::server::custom::services) fn request(
        &self,
        model: &Model,
        path: &str,
        request: &Parts,
        bytes: &[u8],
    ) -> Result<Option<Request>> {
        let (name, id) = match path.split_once('/') {
            Some((name, id)) if safe(id) => (name, Some(id.to_owned())),
            Some(_) => return Ok(None),
            None => (path, None),
        };
        let Ok((table, col)) = model.find(name) else {
            return Ok(None);
        };
        let method = request.method.as_str();
        let op = match (method, id.is_some()) {
            ("GET", false) => "list",
            ("GET", true) => "get",
            ("POST", false) => "create",
            ("PUT", true) => "replace",
            ("DELETE", true) => "delete",
            ("PATCH", true) => "patch",
            _ => return Ok(None),
        };
        let Some(route) = self
            .graph
            .routes
            .iter()
            .position(|r| r.operation == op && &r.collection == table)
        else {
            return Ok(None);
        };
        let body = if matches!(op, "create" | "replace" | "patch") {
            write::decode_input(Some(col), request, bytes)?
        } else if bytes.is_empty() {
            json!({})
        } else {
            return Err(BAD);
        };
        if !body.is_object() {
            return Err(BAD);
        }
        let mut headers = Vars::new();
        for (k, _) in &request.headers {
            let k = k.as_str();
            if (!protected(k) && k.starts_with("x-fixture-"))
                || matches!(k, "if-match" | "x-client-locale")
            {
                let v = write::single(request, k)?.ok_or(BAD)?;
                if v.len() > 512 || mock_core::pack::sensitive(v) {
                    return Err(BAD);
                }
                headers.insert(k.into(), json!(v));
            }
        }
        let key = write::single(request, "idempotency-key")?.map(String::from);
        if key.as_deref().is_some_and(|k| !safe(k)) {
            return Err(BAD);
        }
        let query = request.uri.query().unwrap_or_default().to_owned();
        if query.len() > 4096 {
            return Err(BAD);
        }
        Ok(Some(Request {
            route,
            body,
            id,
            query,
            headers,
            key,
        }))
    }
    pub(in crate::server::custom::services::data) fn execute(
        &self,
        model: &Model,
        state: &mut Records,
        actor: &Actor,
        request: &Request,
        controls: Option<&Controls>,
    ) -> Result<Outcome> {
        let route = &self.graph.routes[request.route];
        let table = model.collections.get(&route.collection).ok_or(EMPTY)?;
        table.permission(actor, &route.operation)?;
        let write = !matches!(route.operation.as_str(), "get" | "list");
        let key = request
            .key
            .as_deref()
            .filter(|_| write)
            .map(|k| actor.receipt_key(state, k));
        let digest = hash(
            json!([
                "flow",
                route.collection,
                route.operation,
                request.id,
                request.body,
                request.query,
                request.headers
            ])
            .to_string()
            .as_bytes(),
        );
        if let Some(key) = &key
            && let Some(receipt) = state.receipts.get(key)
        {
            if receipt.digest != digest {
                return Err(CONFLICT);
            }
            return Ok(Outcome {
                answer: Some(receipt.result.clone()),
                replay: true,
                state: "replayed",
                ..Outcome::empty()
            });
        }
        if key.is_some() && state.receipts.len() >= RECEIPTS {
            return Err(QUOTA);
        }
        let mut m = Machine {
            program: self,
            model,
            actor,
            request,
            controls,
            out: Outcome::empty(),
            index: 0,
            bytes: 0,
            script_calls: 0,
        };
        let mut staged = state.clone();
        let run = (|| {
            let mut input = request.body.clone();
            for middleware in &route.middleware {
                input = m.call(&mut staged, middleware, input, 1)?
            }
            m.call(&mut staged, &route.flow, input, 1)
        })();
        let value = match run {
            Ok(v) => v,
            Err(REPLY) => {
                m.out.state = "rejected";
                return Ok(m.out);
            }
            Err(HALT | CANCEL) if controls.is_some() => {
                m.out.state = if run == Err(HALT) {
                    "paused"
                } else {
                    "cancelled"
                };
                return Ok(m.out);
            }
            Err(e) => return Err(e),
        };
        if write && key.is_some() {
            validate_value(&value)?
        }
        let result = Answer::new(route.status, value);
        if !m.out.changes.is_empty() || !m.out.events.is_empty() || key.is_some() {
            if !write {
                return Err(RESOURCE);
            }
            model.refresh(&mut staged)?;
            model.check(&staged)?;
            staged.revision = staged.revision.checked_add(1).ok_or(QUOTA)?;
            if !m.out.changes.is_empty() || !m.out.events.is_empty() {
                for change in &mut m.out.changes {
                    if let (Some(collection), Some(id)) =
                        (change["collection"].as_str(), change["id"].as_str())
                    {
                        let versions = |image: &Records| {
                            image
                                .rows
                                .get(collection)
                                .and_then(|rows| rows.get(id))
                                .map(|row| row.version)
                        };
                        let (before, after) = (versions(state), versions(&staged));
                        change["before_version"] = json!(before);
                        change["after_version"] = json!(after);
                    }
                }
                staged.event("workflow", &m.out.changes);
                if let Some(event) = staged.events.back_mut() {
                    if let Some(id) = &key {
                        event["receipt"] = json!(id);
                    }
                    event["messages"] = json!(m.out.events);
                    event["flow"] = json!(route.flow);
                }
                while staged.events.len() > model.retention {
                    staged.events.pop_front();
                }
            }
            if let Some(key) = key {
                staged.receipts.insert(
                    key,
                    Receipt {
                        digest,
                        expires: staged.clock.saturating_add(RECEIPT_TTL),
                        result: result.clone(),
                    },
                );
            }
            *state = staged;
        }
        m.out.answer = Some(result);
        m.out.state = "complete";
        Ok(m.out)
    }
}
