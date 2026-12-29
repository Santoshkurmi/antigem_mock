use super::*;
use crate::{Format, decode, parse};
use serde_json::json;

pub const ARCHIVE_LIMIT: usize = 4 * 1024 * 1024;
const BROKEN: Diagnostic = Diagnostic("incomplete_or_corrupt_trace");
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema: String,
    clock: String,
    parent: Option<(String, String)>,
}
pub struct Archive {
    source: Value,
    header: Header,
    timeline: Timeline,
}
fn line<T: Serialize>(bytes: &mut Vec<u8>, v: &T) -> Result<()> {
    serde_json::to_writer(&mut *bytes, v).map_err(|_| BROKEN)?;
    bytes.push(b'\n');
    if bytes.len() > ARCHIVE_LIMIT {
        return Err(Diagnostic("archive_limit"));
    }
    Ok(())
}
impl Archive {
    pub fn record(source: Value) -> Result<Self> {
        if source.get("schema").and_then(Value::as_str) != Some("antigem.timeline/v1") {
            return Err(Diagnostic("timeline_version"));
        }
        let mut timeline =
            Timeline::new(serde_json::from_value(source.clone()).map_err(|_| INVALID)?)?;
        timeline.run()?;
        Ok(Self {
            source,
            header: Header {
                schema: "antigem.trace/v1".into(),
                clock: "virtual-v1".into(),
                parent: None,
            },
            timeline,
        })
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut bytes = vec![];
        line(&mut bytes, &self.header)?;
        let raw = self.source.to_string();
        decode(raw.as_bytes(), Format::Json)?;
        bytes.extend_from_slice(raw.as_bytes());
        bytes.push(b'\n');
        for frame in &self.timeline.frames {
            line(&mut bytes, frame)?;
        }
        let seal = json!({"sha256":digest(&bytes),"events":self.timeline.frames.len(),"now_ms":self.timeline.now});
        line(&mut bytes, &seal)?;
        Ok(bytes)
    }
    pub fn open(data: &[u8]) -> Result<Self> {
        if data.len() > ARCHIVE_LIMIT {
            return Err(Diagnostic("archive_limit"));
        }
        let mut lines = data.split(|c| *c == b'\n');
        let header: Header =
            parse(lines.next().ok_or(BROKEN)?, Format::Json).map_err(|_| BROKEN)?;
        if header.schema != "antigem.trace/v1" || header.clock != "virtual-v1" {
            return Err(Diagnostic("trace_version"));
        }
        if let Some((hash, id)) = &header.parent
            && (hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) || !name(id))
        {
            return Err(BROKEN);
        }
        let mut archive =
            Self::record(decode(lines.next().ok_or(BROKEN)?, Format::Json).map_err(|_| BROKEN)?)?;
        archive.header = header;
        // Check canonical frames, causal dependencies, commitments and final seal
        // before exposing even the first byte. A torn log is never playable.
        if archive.encode()? != data {
            return Err(BROKEN);
        }
        Ok(archive)
    }
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }
    pub fn playback(&self) -> Vec<u8> {
        let mut data = vec![];
        for frame in &self.timeline.frames {
            let e = &self.timeline.plan.events[self.timeline.slots[&frame.id]];
            data.extend_from_slice(&e.payload()[..frame.committed]);
        }
        data
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Diff {
    pub index: usize,
    pub event: Option<String>,
    pub field: &'static str,
}
fn difference(i: usize, e: Option<&Event>, field: &'static str) -> Diff {
    Diff {
        index: i,
        event: e.map(|x| x.id.clone()),
        field,
    }
}

#[derive(Default)]
struct Links {
    left: BTreeMap<String, String>,
    right: BTreeMap<String, String>,
}
impl Links {
    fn pair(&mut self, a: &Value, b: &Value) -> bool {
        if !(a.is_string() && b.is_string() || a.is_number() && b.is_number()) {
            return a == b;
        }
        let x = a.to_string();
        let y = b.to_string();
        if self.left.get(&x).is_some_and(|v| v != &y) || self.right.get(&y).is_some_and(|v| v != &x)
        {
            return false;
        }
        self.left.insert(x.clone(), y.clone());
        self.right.insert(y, x);
        true
    }
    fn field(&mut self, key: &str, a: &Value, b: &Value, volatile: &[String]) -> bool {
        if volatile.is_empty() {
            return a == b;
        }
        let (mut x, mut y) = (a.clone(), b.clone());
        for p in volatile.iter().filter_map(|s| s.strip_prefix(key)) {
            match (x.pointer_mut(p), y.pointer_mut(p)) {
                (Some(l), Some(r)) if l.is_string() || l.is_number() => {
                    if !self.pair(l, r) {
                        return false;
                    }
                    *l = Value::Null;
                    *r = Value::Null;
                }
                (None, None) => {}
                _ => return false,
            }
        }
        x == y
    }
}
fn same_config(a: &Recipe, b: &Recipe) -> bool {
    (
        a.id.as_str(),
        a.profile.as_str(),
        a.profile_revision,
        a.scenario_revision,
        a.seed,
        &a.volatile,
    ) == (
        b.id.as_str(),
        b.profile.as_str(),
        b.profile_revision,
        b.scenario_revision,
        b.seed,
        &b.volatile,
    )
}
/// Semantic equivalence permits only declared scalar ID substitutions and
/// permutations of causally independent events at the same virtual instant.
pub fn compare(a: &Archive, b: &Archive, semantic: bool) -> std::result::Result<(), Diff> {
    let (a, b) = (&a.timeline, &b.timeline);
    let (p, q) = (&a.plan, &b.plan);
    if !same_config(p, q)
        || p.commands != q.commands
        || p.step_limit != q.step_limit
        || p.barriers != q.barriers
    {
        return Err(difference(0, None, "configuration"));
    }
    if p.artifacts != q.artifacts {
        return Err(difference(0, None, "artifact"));
    }
    let mut links = Links::default();
    let volatile = if semantic { p.volatile.as_slice() } else { &[] };
    let mut checked = BTreeSet::new();
    let candidate: BTreeMap<_, _> = b
        .frames
        .iter()
        .enumerate()
        .map(|(i, f)| (&f.id, (i, f)))
        .collect();
    for (i, f) in a.frames.iter().enumerate() {
        let left = a.event(&f.id).unwrap();
        let fail = |field| difference(i, Some(left), field);
        let (j, g) = candidate
            .get(&f.id)
            .copied()
            .ok_or_else(|| fail("missing_event"))?;
        if !semantic && j != i {
            return Err(fail("order"));
        }
        if f.at_ms != g.at_ms || f.causes != g.causes {
            return Err(fail("schedule"));
        }
        checked.insert(&left.id);
        let right = b.event(&g.id).unwrap();
        if !links.field("/input", &left.input, &right.input, volatile) {
            return Err(fail("input"));
        }
        if !links.field("/output", &left.output, &right.output, volatile) {
            return Err(fail("output"));
        }
        let mut normalized = right.clone();
        normalized.input = left.input.clone();
        normalized.output = left.output.clone();
        if left != &normalized {
            return Err(fail("event"));
        }
        if (left.bytes.is_some() || left.committed.is_some() || !semantic) && f != g {
            return Err(fail("commitment"));
        }
    }
    if a.frames.len() != b.frames.len() || p.events.len() != q.events.len() || a.now != b.now {
        return Err(difference(a.frames.len(), None, "event_count"));
    }
    for (i, event) in p.events.iter().enumerate() {
        if (!semantic && q.events[i].id != event.id)
            || (!checked.contains(&event.id) && b.event(&event.id) != Some(event))
        {
            return Err(difference(i, Some(event), "pending_schedule"));
        }
    }
    Ok(())
}

/// Rebuild the virtual state from a validated, immutable prefix. A fork can
/// change future decisions, never already committed bytes or effect receipts.
pub fn fork(parent: &Archive, mut child: Archive, checkpoint: &str) -> Result<Archive> {
    let old = &parent.timeline;
    let head = old
        .frames
        .iter()
        .position(|f| f.id == checkpoint)
        .ok_or(Diagnostic("missing_checkpoint"))?
        + 1;
    let next = &mut child.timeline;
    if !same_config(&old.plan, &next.plan)
        || next.frames.get(..head) != Some(&old.frames[..head])
        || old.frames[..head].iter().any(|f| {
            let event = old.event(&f.id).unwrap();
            Some(event) != next.event(&f.id)
                || event
                    .artifact
                    .as_ref()
                    .is_some_and(|k| old.plan.artifacts.get(k) != next.plan.artifacts.get(k))
        })
    {
        return Err(Diagnostic("checkpoint_conflict"));
    }
    next.frames[..head].clone_from_slice(&old.frames[..head]);
    child.header.parent = Some((digest(&parent.encode()?), checkpoint.into()));
    Ok(child)
}
