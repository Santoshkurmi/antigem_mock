use super::*;
use std::fmt::Write;

fn words(v: &str) -> String {
    v.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " _.-".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect()
}

fn flow(out: &mut String, key: &str, v: &Value) -> Result<()> {
    let nodes = v["nodes"].as_object().ok_or(BAD_HANDOFF)?;
    let ids = nodes
        .keys()
        .enumerate()
        .map(|(i, k)| (k.as_str(), i))
        .collect::<BTreeMap<_, _>>();
    write!(out,"\n### {}\n\nStart at {}. Each wait uses the simulation clock.\n\n```mermaid\nflowchart TD\n",words(key),v["entry"]).unwrap();
    for (id, node) in nodes {
        let n = ids[id.as_str()];
        let mut detail = node["kind"].as_str().ok_or(BAD_HANDOFF)?.to_string();
        for k in ["table", "flow", "code", "name", "op"] {
            if let Some(value) = node[k].as_str() {
                write!(detail, " {}", words(value)).unwrap()
            }
        }
        if let Some(ms) = node["ms"].as_u64() {
            write!(detail, " {ms} ms").unwrap()
        }
        if let Some(limit) = node["limit"].as_u64() {
            write!(detail, " up to {limit}").unwrap()
        }
        for lane in node["lanes"].as_object().into_iter().flatten() {
            if let Some(task) = lane.1["flow"].as_str() {
                write!(detail, " {}", words(task)).unwrap()
            }
        }
        writeln!(out, "  n{n}[\"{} · {detail}\"]", words(id)).unwrap();
        for k in ["next", "yes", "no", "join"] {
            if let Some(target) = node[k].as_str() {
                let next = ids.get(target).ok_or(BAD_HANDOFF)?;
                writeln!(out, "  n{n} -->|{k}| n{next}").unwrap()
            }
        }
    }
    out.push_str("```\n");
    Ok(())
}

pub(super) fn guide(plan: &Plan, public: &Value, notes: &Notes) -> Result<String> {
    let mut out = format!(
        "# Implementation guide for {}\n\nSource {}\n\nThis guide describes simulated behavior. Independently review authentication, persistence, scale, deadlines and deployment before implementing a production service.\n",
        plan.source.id, public["source"]
    );
    let mut tables = BTreeMap::new();
    let mut edges = BTreeSet::new();
    for op in public["operations"].as_object().unwrap().values() {
        let Some(t) = op["collection"].as_str() else {
            continue;
        };
        let s = op["service"].as_str().unwrap();
        let table = format!("{s}.{t}");
        let number = tables.len();
        tables.entry(table.clone()).or_insert(number);
        for (field, target) in op["rules"]["foreign"].as_object().into_iter().flatten() {
            if let Some(name) = target.as_str() {
                edges.insert((table.clone(), format!("{s}.{name}"), words(field)));
            }
        }
        if let Some(target) = op["rules"]["checkout"]["products"].as_str() {
            edges.insert((table, format!("{s}.{target}"), "items".to_owned()));
        }
    }
    if !tables.is_empty() {
        out.push_str("\n## Data relationships\n\n```mermaid\nflowchart TD\n");
        for (name, i) in &tables {
            writeln!(&mut out, "  t{i}[\"{}\"]", words(name)).unwrap();
        }
        for (a, b, k) in edges {
            if let Some(target) = tables.get(&b) {
                writeln!(&mut out, "  t{} -->|{k}| t{target}", tables[&a]).unwrap();
            }
        }
        out.push_str("```\n\n## Write sequence\n\nA generated write validates scopes, row versions and constraints in one local transaction. A failure rolls back the mutation. A lost response leaves delivery uncertain. Check a receipt before retrying with the original key. The simulator bounds stored write receipts to 256 per dataset with a 24-hour lifetime. Review separate workflow rules before reusing these assumptions.\n\n```mermaid\nsequenceDiagram\n  participant C as Client\n  participant A as Service\n  participant D as Store\n  C->>A: Submit reviewed request\n  A->>D: Validate and apply\n  alt Accepted\n    D-->>A: Commit and record event\n    A-->>C: Return response\n  else Rejected\n    D-->>A: Roll back\n    A-->>C: Return failure\n  end\n```\n\n## Request states\n\n```mermaid\nstateDiagram-v2\n  [*] --> Received\n  Received --> Rejected\n  Received --> Validated\n  Validated --> RolledBack\n  Validated --> Committed\n  Committed --> Acknowledged\n  Committed --> Unconfirmed\n  Unconfirmed --> Reconciled\n```\n");
    }
    for s in &plan.source.services {
        if let Service::Http {
            id,
            workflows: Some(graph),
            ..
        } = s
        {
            writeln!(out,"\n## Workflows for {id}\n\nRun declared middleware in order, then invoke the linked function. A graph has a 512-step and 30,000 ms virtual-time budget. The diagrams show control edges and references to other functions. Keep calls, joins, writes and queued events in the same reviewed transaction.").unwrap();
            for (key, v) in graph["functions"].as_object().ok_or(BAD_HANDOFF)? {
                flow(&mut out, key, v)?;
            }
        }
    }
    out.push_str("\n## Operations and contract cases\n");
    for (id, op) in public["operations"].as_object().unwrap() {
        writeln!(
            out,
            "\n### {id}\n\n{} {}\n\n{} {}\n\nExercise status {} and failure {}. {}\n",
            op["method"].as_str().unwrap(),
            op["path"].as_str().unwrap(),
            op["effect"].as_str().unwrap(),
            op["retry"].as_str().unwrap(),
            op["status"],
            op["probe"],
            op["failure_case"].as_str().unwrap()
        )
        .unwrap();
        for key in ["dependencies", "workflow", "rules", "timing", "tests"] {
            if !op[key].is_null() {
                writeln!(out, "    {key}  {}", op[key]).unwrap();
            }
        }
        if let Some(note) = notes.get(id) {
            writeln!(out, "\nReviewer note\n\n    {note}").unwrap();
        }
    }
    out.push_str("\n## Integration checklist\n\n- Map the public service IDs to reviewed application paths and inject an authorized test transport.\n- Validate request types, defaults and constraints. Confirm each success and denial with an independent client.\n- Test concurrent writes, transaction rollback, lost responses, delayed messages and reconnects.\n- Review impact.json and repeat every affected test. Confirm the manifest and source digest before sharing.\n\n## Limits\n\n");
    for v in public["omissions"].as_array().unwrap() {
        writeln!(out, "- {}", v.as_str().unwrap()).unwrap();
    }
    Ok(out)
}
