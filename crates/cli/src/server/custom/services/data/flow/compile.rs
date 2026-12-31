use super::*;
fn expression(value: &Value, scope: &Types) -> Result<Kind> {
    if let Some((name, field, cast)) = reference(value)? {
        let kind = *scope.get(name).ok_or(UNBOUND)?;
        if field.is_some() && !matches!(kind, Kind::Object | Kind::Json | Kind::Array) {
            return Err(TYPE);
        }
        return Ok(cast.unwrap_or(kind));
    }
    if value.to_string().len() > 16384 {
        return Err(BUDGET);
    }
    Ok(match value {
        Value::String(_) => Kind::Text,
        Value::Bool(_) => Kind::Boolean,
        Value::Number(n) if n.is_i64() => Kind::Integer,
        Value::Object(_) => Kind::Object,
        Value::Array(_) => Kind::Array,
        _ => Kind::Json,
    })
}
fn resources(model: &Model, name: &str, effects: &mut Effects) -> Result<()> {
    if !effects.writes.insert(name.into()) {
        return Ok(());
    }
    let table = model.collections.get(name).ok_or(UNBOUND)?;
    effects.reads.extend(table.foreign.values().cloned());
    if let Some(c) = &table.checkout {
        resources(model, &c.products, effects)?
    }
    for (id, related) in &model.collections {
        if related
            .foreign
            .iter()
            .any(|(key, v)| v == name && related.cascade.contains(key))
        {
            resources(model, id, effects)?
        }
    }
    Ok(())
}
impl Program {
    pub(in crate::server::custom::services) fn hookable(
        &self,
        target: &str,
        reads: &[scripts::Projection],
        events: bool,
    ) -> bool {
        let Some((name, key)) = target.split_once('.') else {
            return false;
        };
        let Some(f) = self.graph.functions.get(name) else {
            return false;
        };
        if !matches!(
            f.nodes.get(key),
            Some(Node::Calculate { .. } | Node::Map { .. } | Node::Return { .. })
        ) || (events && !self.effects[name].events)
        {
            return false;
        }
        // A script may not add cross-lane read dependencies to a parallel step.
        // Follow nested functions, including loops and nested parallel groups.
        let mut seen = BTreeSet::new();
        let mut pending = vec![];
        for f in self.graph.functions.values() {
            for node in f.nodes.values() {
                if let Node::Parallel { lanes, .. } = node
                    && lanes.values().any(|l| {
                        reads
                            .iter()
                            .any(|p| self.effects[&l.flow].writes.contains(&p.table))
                    })
                {
                    pending.extend(lanes.values().map(|l| &l.flow));
                }
            }
        }
        while let Some(id) = pending.pop() {
            if id == name {
                return false;
            }
            if !seen.insert(id) {
                continue;
            }
            for n in self.graph.functions[id].nodes.values() {
                match n {
                    Node::Loop { flow, .. } | Node::Call { flow, .. } => pending.push(flow),
                    Node::Parallel { lanes, .. } => pending.extend(lanes.values().map(|l| &l.flow)),
                    _ => (),
                }
            }
        }
        true
    }
    pub(in crate::server::custom::services) fn compile(
        source: &Value,
        model: &Model,
    ) -> Result<Self> {
        let graph: Graph = serde_json::from_value(source.clone()).map_err(|_| INVALID_FLOW)?;
        if graph.schema != VERSION
            || graph.revision == 0
            || graph.routes.is_empty()
            || graph.routes.len() > 32
            || graph.functions.is_empty()
            || graph.functions.len() > 24
            || graph
                .functions
                .values()
                .map(|f| f.nodes.len())
                .sum::<usize>()
                > 192
            || source.to_string().len() > 131072
        {
            return Err(INVALID_FLOW);
        }
        let mut p = Self {
            hooks: Default::default(),
            source: source.clone(),
            graph,
            schemas: BTreeMap::new(),
            effects: BTreeMap::new(),
            digest: hash(source.to_string().as_bytes()),
        };
        let mut routes = BTreeSet::new();
        for i in 0..p.graph.routes.len() {
            let e = &p.graph.routes[i];
            let table = model.collections.get(&e.collection).ok_or(UNBOUND)?;
            if !(200..=299).contains(&e.status)
                || !matches!(
                    e.operation.as_str(),
                    "list" | "get" | "create" | "patch" | "replace" | "delete"
                )
                || e.middleware.len() > 8
                || table.disabled.contains(&e.operation)
                || !routes.insert((e.collection.clone(), e.operation.clone()))
            {
                return Err(INVALID_FLOW);
            }
            let functions = e
                .middleware
                .iter()
                .chain([&e.flow])
                .cloned()
                .collect::<Vec<_>>();
            let read = matches!(e.operation.as_str(), "list" | "get");
            for (pos, id) in functions.iter().enumerate() {
                let f = p.graph.functions.get(id).ok_or(UNBOUND)?;
                if f.input != Kind::Object || f.output != Kind::Object {
                    return Err(TYPE);
                }
                let effects = p.function(model, id, &mut BTreeSet::new())?;
                if (read || pos + 1 < functions.len())
                    && (!effects.writes.is_empty() || effects.events)
                {
                    return Err(RESOURCE);
                }
            }
        }
        if p.effects.len() != p.graph.functions.len() {
            return Err(UNREACHABLE);
        }
        if p.graph.breakpoints.iter().any(|key| !p.valid_marker(key)) {
            return Err(UNBOUND);
        }
        Ok(p)
    }
    pub(super) fn valid_marker(&self, key: &str) -> bool {
        key.split_once('.').is_some_and(|(f, node)| {
            self.graph
                .functions
                .get(f)
                .is_some_and(|v| v.nodes.contains_key(node))
        })
    }
    fn function(
        &mut self,
        model: &Model,
        name: &str,
        chain: &mut BTreeSet<String>,
    ) -> Result<Effects> {
        if chain.len() >= 8 || !chain.insert(name.into()) {
            return Err(CYCLE);
        }
        if let Some(known) = self.effects.get(name) {
            chain.remove(name);
            return Ok(known.clone());
        }
        let f = self.graph.functions.get(name).ok_or(UNBOUND)?;
        if !safe(name)
            || f.revision == 0
            || f.nodes.is_empty()
            || f.nodes.len() > 64
            || !f.nodes.contains_key(&f.entry)
        {
            return Err(INVALID_FLOW);
        }
        let calls = f
            .nodes
            .values()
            .flat_map(Node::calls)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut effects = Effects::default();
        for called in calls {
            effects.merge(&self.function(model, &called, chain)?)
        }
        chain.remove(name);
        let f = &self.graph.functions[name];
        let mut predecessors: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (id, node) in &f.nodes {
            if !safe(id) || id == "input" {
                return Err(INVALID_FLOW);
            }
            if let Node::Parallel { join, .. } = node
                && !matches!(f.nodes.get(join),Some(Node::Join{of,..}) if of==id)
            {
                return Err(JOIN);
            }
            for dest in node.edges() {
                if !f.nodes.contains_key(dest) {
                    return Err(UNBOUND);
                }
                predecessors.entry(dest).or_default().push(id);
            }
        }
        let mut todo = vec![f.entry.as_str()];
        let mut reachable = BTreeSet::new();
        while let Some(id) = todo.pop() {
            if reachable.insert(id) {
                todo.extend(f.nodes[id].edges())
            }
        }
        if reachable.len() != f.nodes.len() {
            return Err(UNREACHABLE);
        }
        if predecessors.contains_key(f.entry.as_str()) {
            return Err(CYCLE);
        }
        let mut outputs: BTreeMap<&str, Types> = BTreeMap::new();
        while outputs.len() < f.nodes.len() {
            let prior = outputs.len();
            for (id, node) in &f.nodes {
                if outputs.contains_key(id.as_str()) {
                    continue;
                }
                let mut scope = Types::from([("input".into(), f.input)]);
                if *id != f.entry {
                    let parents = predecessors.get(id.as_str()).ok_or(UNREACHABLE)?;
                    if parents.iter().any(|x| !outputs.contains_key(x)) {
                        continue;
                    }
                    scope = outputs[parents[0]].clone();
                    scope.retain(|k, t| parents.iter().all(|x| outputs[x].get(k) == Some(t)));
                }
                let expr = |v: &Value| expression(v, &scope);
                let key = format!("{name}.{id}");
                let ty = match node {
                    Node::Parameter {
                        source,
                        field,
                        value_type,
                        default,
                        ..
                    } => {
                        if !matches!(source.as_str(), "headers" | "body" | "params" | "query")
                            || field
                                .as_ref()
                                .is_some_and(|k| !safe(k) || source == "headers" && protected(k))
                            || default.as_ref().is_some_and(|v| !value_type.matches(v))
                        {
                            return Err(TYPE);
                        }
                        *value_type
                    }
                    Node::Validate { value, schema, .. } => {
                        self.schemas.insert(key, Schema::compile(schema)?);
                        expr(value)?
                    }
                    Node::Lookup { table, id, .. } => {
                        if !model.collections.contains_key(table) {
                            return Err(UNBOUND);
                        }
                        effects.reads.insert(table.clone());
                        Kind::Text.check(expr(id)?)?;
                        Kind::Object
                    }
                    Node::List { table, .. } => {
                        if !model.collections.contains_key(table) {
                            return Err(UNBOUND);
                        }
                        effects.reads.insert(table.clone());
                        Kind::Object
                    }
                    Node::Map { fields, .. } => {
                        if fields.len() > 32 || fields.keys().any(|k| !safe(k) || protected(k)) {
                            return Err(INVALID_FLOW);
                        }
                        for v in fields.values() {
                            expr(v)?;
                        }
                        Kind::Object
                    }
                    Node::Calculate {
                        op, left, right, ..
                    } => {
                        if op == "sum" && right.is_none() {
                            Kind::Array.check(expr(left)?)?
                        } else {
                            if !matches!(
                                op.as_str(),
                                "add" | "subtract" | "multiply" | "divide" | "discount"
                            ) {
                                return Err(TYPE);
                            }
                            Kind::Integer.check(expr(left)?)?;
                            Kind::Integer.check(expr(right.as_ref().ok_or(TYPE)?)?)?;
                        }
                        Kind::Integer
                    }
                    Node::Branch {
                        op, left, right, ..
                    } => {
                        let a = expr(left)?;
                        let b = expr(right)?;
                        if !matches!(op.as_str(), "eq" | "ne" | "lt" | "lte" | "gt" | "gte")
                            || a != b
                            || !matches!(op.as_str(), "eq" | "ne") && a != Kind::Integer
                        {
                            return Err(TYPE);
                        }
                        Kind::Boolean
                    }
                    Node::Call { flow, value, .. } => {
                        let target = &self.graph.functions[flow];
                        target.input.check(expr(value)?)?;
                        target.output
                    }
                    Node::Loop { items, limit, .. } => {
                        if !(1..=32).contains(limit) {
                            return Err(BUDGET);
                        }
                        Kind::Array.check(expr(items)?)?;
                        Kind::Array
                    }
                    Node::Parallel { lanes, join } => {
                        if !(2..=8).contains(&lanes.len())
                            || !matches!(f.nodes.get(join),Some(Node::Join{of,..}) if of==id)
                        {
                            return Err(JOIN);
                        }
                        let mut seen = Effects::default();
                        for (k, lane) in lanes {
                            if !safe(k) {
                                return Err(INVALID_FLOW);
                            }
                            self.graph.functions[&lane.flow]
                                .input
                                .check(expr(&lane.value)?)?;
                            let current = &self.effects[&lane.flow];
                            if seen.conflicts(current) {
                                return Err(RESOURCE);
                            }
                            seen.merge(current);
                        }
                        Kind::Object
                    }
                    Node::Join { of, .. } => {
                        if predecessors
                            .get(id.as_str())
                            .is_none_or(|prev| prev.as_slice() != [of.as_str()])
                            || !matches!(f.nodes.get(of),Some(Node::Parallel{join,..}) if join==id)
                        {
                            return Err(JOIN);
                        }
                        Kind::Object
                    }
                    Node::Transaction {
                        table,
                        op,
                        id,
                        value,
                        etag,
                        ..
                    } => {
                        resources(model, table, &mut effects)?;
                        if !matches!(op.as_str(), "create" | "patch" | "replace" | "delete")
                            || (op == "create") != id.is_none()
                            || (op == "delete") != value.is_none()
                        {
                            return Err(TYPE);
                        }
                        if let Some(v) = value {
                            Kind::Object.check(expr(v)?)?
                        }
                        for v in id.iter().chain(etag) {
                            Kind::Text.check(expr(v)?)?
                        }
                        Kind::Object
                    }
                    Node::Wait { ms, .. } => {
                        if *ms > MAX_TIME {
                            return Err(BUDGET);
                        }
                        Kind::Integer
                    }
                    Node::Event { name, value, .. } => {
                        if !safe(name) {
                            return Err(INVALID_FLOW);
                        }
                        effects.events = true;
                        expr(value)?
                    }
                    Node::Return { value } => {
                        f.output.check(expr(value)?)?;
                        f.output
                    }
                    Node::Error { status, code } => {
                        if !(400..=599).contains(status) || !safe(code) {
                            return Err(TYPE);
                        }
                        Kind::Json
                    }
                };
                scope.insert(id.clone(), ty);
                outputs.insert(id, scope);
            }
            if prior == outputs.len() {
                return Err(CYCLE);
            }
        }
        self.effects.insert(name.into(), effects.clone());
        Ok(effects)
    }
    pub(in crate::server::custom::services) fn summary(&self) -> Value {
        json!({"digest":self.digest,"revision":self.graph.revision,"effects":self.effects,"routes":self.source["routes"],
            "functions":self.graph.functions.iter().map(|(k,f)|(k,json!({"revision":f.revision,"entry":f.entry,
                "input":f.input,"output":f.output,"nodes":f.nodes.len()}))).collect::<BTreeMap<_,_>>()})
    }
}
