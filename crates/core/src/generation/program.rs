//! Bounded loop compiler. Expanded counts are checked before retaining any
//! plan. Loops hold immutable bodies shared by every active iterator.
use crate::{Diagnostic, Result};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

pub(super) const BAD: Diagnostic = Diagnostic("invalid_generator");
pub(super) const LIMIT: Diagnostic = Diagnostic("generator_limit");
pub(super) const SCOPE: Diagnostic = Diagnostic("loop_scope");

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Utf8Text,
    Markdown,
    Source,
    Table,
    Csv,
    Json,
    JsonLines,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Repeat {
    times: u64,
    index: String,
    body: Vec<Code>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Range {
    start: i64,
    end: i64,
    step: i64,
    index: String,
    body: Vec<Code>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Each {
    index: String,
    values: Option<Vec<Value>>,
    zip: Option<std::collections::BTreeMap<String, Vec<Value>>>,
    body: Vec<Code>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Conditional {
    index: String,
    start: i64,
    step: i64,
    limit: u64,
    condition: Test,
    body: Vec<Code>,
}
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Test {
    index: String,
    eq: Option<i64>,
    lt: Option<i64>,
    gte: Option<i64>,
    multiple_of: Option<i64>,
    pub target: Option<String>,
}
impl Test {
    fn check(&self) -> Result<()> {
        if [self.eq, self.lt, self.gte, self.multiple_of]
            .iter()
            .flatten()
            .count()
            != 1
            || self.multiple_of.is_some_and(|n| n <= 0)
        {
            return Err(BAD);
        }
        Ok(())
    }
    fn applies(&self, v: i64) -> bool {
        self.eq == Some(v)
            || self.lt.is_some_and(|n| v < n)
            || self.gte.is_some_and(|n| v >= n)
            || self.multiple_of.is_some_and(|n| v % n == 0)
    }
    pub fn matches(&self, stack: &[Frame]) -> Result<bool> {
        let f = stack
            .iter()
            .find(|f| f.body.index == self.index)
            .ok_or(SCOPE)?;
        Ok(self.applies(f.number()))
    }
}
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Line {
    pub bytes_including_lf: usize,
    pub prefix: String,
    pub fill: String,
    pub suffix: String,
}
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Choice {
    pub weight: u32,
    pub text: String,
}
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Choose {
    pub purpose: String,
    pub options: Vec<Choice>,
}
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Marker {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Code {
    Repeat(Repeat),
    Range(Range),
    ForEach(Each),
    While(Conditional),
    Until(Conditional),
    Break(Test),
    Continue(Test),
    Text(String),
    FixedLine(Line),
    Rotate(Vec<String>),
    Choose(Choose),
    Record(Value),
    Row(Vec<String>),
    Marker(Marker),
}
#[derive(Debug, Clone)]
pub(super) enum Op {
    Enter(Arc<Loop>),
    Jump(Test, bool),
    Text(String),
    Line(Line),
    Rotate(Vec<String>),
    Choose(Choose),
    Record(Value),
    Row(Vec<String>),
    Marker(Marker),
}
#[derive(Debug)]
pub(super) struct Loop {
    pub index: String,
    pub start: i64,
    pub step: i64,
    pub times: u64,
    pub data: Vec<Value>,
    pub ops: Vec<Op>,
    pub steps: u64,
    pub records: u64,
    pub exact: Option<u64>,
}
#[derive(Debug, Clone)]
pub(super) struct Frame {
    pub body: Arc<Loop>,
    pub iteration: u64,
    pub pc: usize,
}
impl Frame {
    pub fn new(body: Arc<Loop>) -> Self {
        Self {
            body,
            iteration: 0,
            pc: 0,
        }
    }
    pub fn number(&self) -> i64 {
        // The compiler checked both ends and the monotone stride.
        (self.body.start as i128 + self.body.step as i128 * self.iteration as i128) as i64
    }
    pub fn value(&self) -> Value {
        self.body
            .data
            .get(self.iteration as usize)
            .cloned()
            .unwrap_or_else(|| self.number().into())
    }
}

fn count_while(c: &Conditional, until: bool) -> Result<u64> {
    c.condition.check()?;
    if c.condition.index != c.index
        || c.condition.target.is_some()
        || c.step == 0
        || c.limit == 0
        || c.limit > 1000000
    {
        return Err(BAD);
    }
    let mut n = 0;
    let mut current = c.start;
    loop {
        if !until && !c.condition.applies(current) {
            return Ok(n);
        }
        if n >= c.limit {
            return Err(Diagnostic("loop_would_exceed_limit"));
        }
        n += 1;
        if until && c.condition.applies(current) {
            return Ok(n);
        }
        current = current.checked_add(c.step).ok_or(LIMIT)?;
    }
}

fn check_name(n: &str) -> bool {
    (1..=48).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
fn bounded(s: &str) -> Result<()> {
    if s.len() > 65536 {
        return Err(LIMIT);
    }
    Ok(())
}
fn compile(code: Code, kind: Kind, nesting: usize, names: &mut Vec<String>) -> Result<Arc<Loop>> {
    if names.len() >= nesting {
        return Err(Diagnostic("nesting_limit"));
    }
    let until = matches!(code, Code::Until(_));
    let (index, start, step, times, data, body) = match code {
        Code::Repeat(r) => (r.index, 1, 1, r.times, vec![], r.body),
        Code::Range(r) => {
            if r.step == 0 {
                return Err(BAD);
            }
            let delta = i128::from(r.end) - i128::from(r.start);
            let n = if delta.signum() != i128::from(r.step).signum() {
                0
            } else {
                u64::try_from(delta.unsigned_abs().div_ceil(r.step.unsigned_abs() as u128))
                    .map_err(|_| LIMIT)?
            };
            (r.index, r.start, r.step, n, vec![], r.body)
        }
        Code::ForEach(r) => {
            let simple = |x: &Value| !x.is_object() && !x.is_array();
            let data = match (r.values, r.zip) {
                (Some(v), None) if v.len() <= 1024 && v.iter().all(simple) => v,
                (None, Some(map)) if !map.is_empty() && map.len() <= 16 => {
                    let len = map.values().next().ok_or(BAD)?.len();
                    if len > 1024
                        || map.iter().any(|(k, v)| {
                            !check_name(k)
                                || k == "index"
                                || v.len() != len
                                || !v.iter().all(simple)
                        })
                    {
                        return Err(BAD);
                    }
                    (0..len)
                        .map(|i| {
                            Value::Object(
                                map.iter().map(|(k, v)| (k.clone(), v[i].clone())).collect(),
                            )
                        })
                        .collect()
                }
                _ => return Err(BAD),
            };
            (r.index, 1, 1, data.len() as u64, data, r.body)
        }
        Code::While(c) | Code::Until(c) => {
            let times = count_while(&c, until)?;
            (c.index, c.start, c.step, times, vec![], c.body)
        }
        _ => return Err(BAD),
    };
    if !check_name(&index) || names.contains(&index) {
        return Err(SCOPE);
    }
    if body.is_empty() || times > 100_000_000 {
        return Err(LIMIT);
    }
    i64::try_from(i128::from(start) + i128::from(step) * i128::from(times.saturating_sub(1)))
        .map_err(|_| LIMIT)?;
    names.push(index.clone());
    let mut ops = Vec::new();
    let mut steps = 1u64;
    let mut records = 0u64;
    let mut exact = Some(0u64);
    let mut produces = false;
    for code in body {
        let is_break = matches!(code, Code::Break(_));
        let op = match code {
            Code::Break(c) | Code::Continue(c) => {
                c.check()?;
                if !names.contains(&c.index)
                    || c.target.as_ref().is_some_and(|n| !names.contains(n))
                {
                    return Err(SCOPE);
                }
                Op::Jump(c, is_break)
            }
            Code::Text(t) => {
                bounded(&t)?;
                Op::Text(t)
            }
            Code::FixedLine(l) => {
                if !(1..=65536).contains(&l.bytes_including_lf)
                    || !l.fill.is_ascii()
                    || (l.fill.len() != 1 && l.fill != "varied-ascii")
                    || l.fill.contains(['\n', '\r'])
                    || l.prefix.contains(['\n', '\r'])
                    || l.suffix.contains(['\n', '\r'])
                {
                    return Err(BAD);
                }
                Op::Line(l)
            }
            Code::Rotate(list) => {
                if list.is_empty() {
                    return Err(BAD);
                }
                Op::Rotate(list)
            }
            Code::Choose(c) => {
                if !check_name(&c.purpose)
                    || c.options.is_empty()
                    || c.options.len() > 128
                    || c.options.iter().all(|o| o.weight == 0)
                {
                    return Err(BAD);
                }
                Op::Choose(c)
            }
            Code::Record(v) => Op::Record(v),
            Code::Row(row) => {
                if row.is_empty() {
                    return Err(BAD);
                }
                Op::Row(row)
            }
            Code::Marker(m) => {
                if !check_name(&m.name) {
                    return Err(BAD);
                }
                Op::Marker(m)
            }
            other => Op::Enter(compile(other, kind, nesting, names)?),
        };
        match &op {
            Op::Enter(_) | Op::Jump(..) => {}
            Op::Record(_) if matches!(kind, Kind::Json | Kind::JsonLines) => {}
            Op::Row(_) if matches!(kind, Kind::Csv | Kind::Table) => {}
            _ if matches!(kind, Kind::Json | Kind::JsonLines | Kind::Csv | Kind::Table)
                || matches!(op, Op::Record(_) | Op::Row(_)) =>
            {
                return Err(BAD);
            }
            _ => {}
        }
        steps = steps.checked_add(1).ok_or(LIMIT)?;
        let (count, length) = match &op {
            Op::Enter(n) => {
                steps = steps.checked_add(n.steps).ok_or(LIMIT)?;
                (n.records, n.exact)
            }
            Op::Jump(..) => (0, None),
            Op::Line(l) => (1, Some(l.bytes_including_lf as u64)),
            Op::Text(t) if !t.contains("${") => (1, Some(t.len() as u64)),
            _ => (1, None),
        };
        if count > 0 && !matches!(&op,Op::Text(t)if t.is_empty()) {
            produces = true
        }
        records = records.checked_add(count).ok_or(LIMIT)?;
        exact = match (exact, length) {
            (Some(a), Some(b)) => Some(a.checked_add(b).ok_or(LIMIT)?),
            _ => None,
        };
        ops.push(op)
    }
    names.pop();
    if !produces && times != 0 {
        return Err(Diagnostic("no_progress"));
    }
    Ok(Arc::new(Loop {
        index,
        start,
        step,
        times,
        data,
        ops,
        steps: steps.checked_mul(times).ok_or(LIMIT)?,
        records: records.checked_mul(times).ok_or(LIMIT)?,
        exact: exact
            .map(|v| v.checked_mul(times).ok_or(LIMIT))
            .transpose()?,
    }))
}

pub(super) fn build(source: Value, kind: Kind, nesting: usize) -> Result<Arc<Loop>> {
    compile(
        serde_json::from_value(source).map_err(|_| BAD)?,
        kind,
        nesting,
        &mut vec![],
    )
}
