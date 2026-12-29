use super::*;

fn paths(flow: &Flow, start: &str, stop: Option<&str>) -> Result<BTreeSet<String>> {
    let mut pending = vec![start.to_string()];
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if Some(id.as_str()) == stop || !visited.insert(id.clone()) {
            continue;
        }
        let node = flow.nodes.get(&id).ok_or(MISSING)?;
        if stop.is_some() && matches!(node.op, Op::End { .. }) {
            return Err(JOIN);
        }
        pending.extend(node.links.values().cloned());
    }
    Ok(visited)
}
fn acyclic(edges: &BTreeMap<String, BTreeSet<String>>, err: Diagnostic) -> Result<()> {
    // Kahn's algorithm. The only removable control edges are bounded loop bodies.
    let mut left = edges.clone();
    while !left.is_empty() {
        let leaves = left
            .iter()
            .filter(|(_, neighbors)| neighbors.is_empty())
            .map(|(k, _)| k.clone())
            .collect::<BTreeSet<_>>();
        if leaves.is_empty() {
            return Err(err);
        }
        left.retain(|id, _| !leaves.contains(id));
        for deps in left.values_mut() {
            deps.retain(|v| !leaves.contains(v))
        }
    }
    Ok(())
}
fn ports(node: &Node, keys: &[&str]) -> Result<()> {
    if node.links.len() != keys.len() || !keys.iter().all(|k| node.links.contains_key(*k)) {
        return Err(Diagnostic("invalid_ports"));
    }
    Ok(())
}
fn deadlines(flow: &Flow, node: &Node, ms: u64) -> Result<()> {
    if ms == 0
        || !node
            .links
            .get("timeout")
            .and_then(|v| flow.nodes.get(v))
            .is_some_and(|t| matches!(t.op, Op::Timeout))
    {
        return Err(TIME);
    }
    ports(node, &["next", "timeout"])
}
fn type_check(flow: &Flow, id: &str, types: &Types) -> Result<DataType> {
    if !name(id) || flow.params.contains_key(id) {
        return Err(TYPE);
    }
    types.get(id).copied().ok_or(TYPE)
}

pub(super) fn validate(graph: &Graph) -> Result<Vec<String>> {
    if graph.schema != "antigem.graph/v1"
        || !name(&graph.id)
        || !(1..=2048).contains(&graph.budget.steps)
        || !(1..=86_400_000).contains(&graph.budget.ms)
        || !graph.flows.contains_key("main")
        || graph.flows.len() > 16
        || graph.flows.values().map(|v| v.nodes.len()).sum::<usize>() > 256
    {
        return Err(BAD);
    }
    let mut calls = BTreeMap::new();
    let mut addresses = BTreeSet::new();
    let mut fixture_nodes = BTreeSet::new();
    let mut warnings = vec![];
    for (key, flow) in &graph.flows {
        if !name(key)
            || flow.nodes.is_empty()
            || flow.nodes.len() > 128
            || flow.params.len() + flow.vars.len() > 64
            || flow.vars.keys().chain(flow.params.keys()).any(|v| !name(v))
            || flow.params.keys().any(|v| flow.vars.contains_key(v))
        {
            return Err(BAD);
        }
        let mut edges = BTreeMap::new();
        let mut joins = BTreeSet::new();
        let mut join_nodes = BTreeSet::new();
        let mut deps = BTreeSet::new();
        for (id, node) in &flow.nodes {
            let path = address(key, id);
            addresses.insert(path.clone());
            if !name(id) || node.links.keys().any(|v| !name(v)) {
                return Err(BAD);
            }
            if node.links.values().any(|v| !flow.nodes.contains_key(v)) {
                return Err(MISSING);
            }
            if node.links.is_empty() && !matches!(node.op, Op::End { .. }) {
                return Err(Diagnostic("dead_end"));
            }
            match &node.op {
                Op::Request { into, value } => {
                    flow.compatible(value, type_check(flow, into, &flow.vars)?)?;
                    ports(node, &["next"])?;
                }
                Op::Reply { value } => {
                    flow.compatible(value, DataType::Text)?;
                    ports(node, &["next"])?
                }
                Op::Condition { field, equals } | Op::Assert { field, equals } => {
                    flow.compatible(equals, flow.ty(field)?)?;
                    if matches!(node.op, Op::Assert { .. }) {
                        ports(node, &["next"])?
                    } else {
                        ports(node, &["yes", "no"])?
                    }
                }
                Op::Choose { field, cases } => {
                    let ty = flow.ty(field)?;
                    let mut choices = BTreeSet::new();
                    let mut labels = BTreeSet::new();
                    if cases.is_empty() || cases.len() > 16 {
                        return Err(BAD);
                    }
                    for case in cases {
                        if !ty.permits(&case.equals) || reference(&case.equals).is_some() {
                            return Err(TYPE);
                        }
                        if !choices.insert(case.equals.to_string())
                            || !labels.insert(case.port.as_str())
                            || case.port == "otherwise"
                        {
                            return Err(Diagnostic("overlapping_choice"));
                        }
                    }
                    labels.insert("otherwise");
                    ports(node, &labels.into_iter().collect::<Vec<_>>())?;
                }
                Op::Manual { into, timeout_ms }
                | Op::Tool {
                    into, timeout_ms, ..
                } => {
                    let ty = type_check(flow, into, &flow.vars)?;
                    if let Op::Tool {
                        name: tool, args, ..
                    } = &node.op
                    {
                        if !name(tool) || args.len() > 32 {
                            return Err(BAD);
                        }
                        for (k, v) in args {
                            if !name(k) {
                                return Err(BAD);
                            }
                            flow.compatible(v, DataType::Json)?
                        }
                    }
                    deadlines(flow, node, *timeout_ms)?;
                    fixture_nodes.insert(path.clone());
                    match graph.fixtures.get(&path) {
                        Some(list)
                            if list.len() > 256 || list.iter().any(|v| !ty.permits(&v.value)) =>
                        {
                            return Err(TYPE);
                        }
                        None => warnings.push(format!("{path} will time out without a fixture")),
                        _ => {}
                    }
                }
                Op::Wait { ms } => {
                    if *ms > graph.budget.ms {
                        return Err(Diagnostic("time_budget"));
                    }
                    ports(node, &["next"])?;
                }
                Op::Loop { limit } => {
                    if !(1..=1000).contains(limit) {
                        return Err(Diagnostic("loop_limit"));
                    }
                    ports(node, &["body", "done"])?;
                }
                Op::Parallel { join } => {
                    if !(2..=8).contains(&node.links.len()) || !joins.insert(join) {
                        return Err(JOIN);
                    }
                    let Some(Node {
                        op: Op::Join { take, .. },
                        ..
                    }) = flow.nodes.get(join)
                    else {
                        return Err(JOIN);
                    };
                    if take.iter().any(|(dest, actor)| {
                        !flow.vars.contains_key(dest) || !node.links.contains_key(actor)
                    }) {
                        return Err(TYPE);
                    }
                    let mut branch_nodes = BTreeSet::new();
                    for branch in node.links.values() {
                        let visited = paths(flow, branch, Some(join))?;
                        if visited.is_empty()
                            || visited.contains(id)
                            || !branch_nodes.is_disjoint(&visited)
                        {
                            return Err(JOIN);
                        }
                        branch_nodes.extend(visited)
                    }
                }
                Op::Join { timeout_ms, .. } => {
                    join_nodes.insert(id);
                    deadlines(flow, node, *timeout_ms)?
                }
                Op::Timeout | Op::Jump => ports(node, &["next"])?,
                Op::Subflow {
                    flow: n,
                    bind,
                    into,
                } => {
                    let target = graph.flows.get(n).ok_or(Diagnostic("missing_subflow"))?;
                    if target.output != type_check(flow, into, &flow.vars)?
                        || bind.len() != target.params.len()
                    {
                        return Err(TYPE);
                    }
                    for (k, t) in &target.params {
                        flow.compatible(bind.get(k).ok_or(TYPE)?, *t)?
                    }
                    deps.insert(n.clone());
                    ports(node, &["next"])?;
                }
                Op::End { value } => {
                    flow.compatible(value, flow.output)?;
                    ports(node, &[])?;
                }
            }
            edges.insert(
                id.clone(),
                node.links
                    .iter()
                    .filter(|(k, _)| !matches!(node.op, Op::Loop { .. }) || *k != "body")
                    .map(|(_, v)| v.clone())
                    .collect(),
            );
        }
        if joins != join_nodes {
            return Err(JOIN);
        }
        acyclic(&edges, Diagnostic("unbounded_cycle"))?;
        if paths(flow, &flow.entry, None)?.len() != flow.nodes.len() {
            return Err(Diagnostic("unreachable_node"));
        }
        calls.insert(key.clone(), deps);
    }
    acyclic(&calls, Diagnostic("recursive_subflow"))?;
    let main = &graph.flows["main"];
    if graph.inputs.len() != main.params.len()
        || main
            .params
            .iter()
            .any(|(k, t)| !graph.inputs.get(k).is_some_and(|v| t.permits(v)))
    {
        return Err(Diagnostic("input_type"));
    }
    if graph
        .layout
        .iter()
        .any(|(k, p)| !addresses.contains(k) || p.iter().any(|n| *n > 10000))
        || !graph.breakpoints.is_subset(&addresses)
        || graph.fixtures.keys().any(|k| !fixture_nodes.contains(k))
    {
        return Err(Diagnostic("orphan_reference"));
    }
    Ok(warnings)
}
