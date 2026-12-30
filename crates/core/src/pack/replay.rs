use super::*;
use crate::{
    input::{Mode, Profile, Turn},
    matching::Hints,
    rules::{Position, ResponsePlan},
};

pub(super) fn extract(turns: &[Exchange]) -> Result<Value> {
    let mut groups: BTreeMap<(&str, &str, &str), Vec<Value>> = BTreeMap::new();
    for t in turns {
        let mut actions = vec![];
        if t.status == 200 {
            for text in &t.parts {
                actions.push(json!({"text":text}))
            }
            if actions.is_empty() {
                actions.push(json!({"text":""}))
            }
            actions.push(json!({"finish":"stop"}))
        } else {
            actions.push(json!({"error":{"status":t.status,"code":"recorded_failure"}}))
        }
        groups
            .entry((&t.provider, &t.model, &t.prompt))
            .or_default()
            .push(Value::Array(actions));
    }
    let mut rules = vec![];
    for (i, ((provider, model, prompt), mut list)) in groups.into_iter().enumerate() {
        let mut rule = json!({"id":format!("reply_{}",i+1),"priority":100,"when":{"all":[
            {"field":"provider","eq":provider},{"field":"model","eq":model},{"field":"last_user.text","eq":prompt}
        ]}});
        if list.len() == 1 {
            rule["actions"] = list.pop().unwrap()
        } else {
            rule["sequence"] = Value::Array(list)
        }
        rules.push(rule)
    }
    let value = json!({"schema":"antigem.rules/v1","id":"reviewed_pack","revision":1,"on_miss":"fail","rules":rules});
    Scenario::compile(value.clone())?;
    Ok(value)
}

impl Pack {
    pub fn run(&self) -> Result<Value> {
        self.run_with(&Hints::default(), None)
    }
    pub(crate) fn run_with(&self, hints: &Hints, temperature: Option<u16>) -> Result<Value> {
        let scene = Scenario::compile(self.rules()?.clone())?;
        let mut position = Position::default();
        let mut failures = vec![];
        let mut cases = vec![];
        for t in &self.turns {
            let mut msg = json!({"messages":[{"role":"user","content":t.prompt}],"model":t.model});
            if let Some(v) = temperature {
                msg["temperature"] = json!(v as f64 / 1000.0);
            }
            let input = Turn::chat(
                msg,
                Profile {
                    max_output: 1024,
                    temperature_milli: temperature.map(|_| 2000),
                    ..Default::default()
                },
                Mode::Strict,
            )
            .map_err(|_| BAD)?;
            let d = scene.scoped(&t.provider, &input, &mut position, true, hints);
            let (status, text) = match d.plan {
                Some(ResponsePlan::Message { parts, .. }) => (200, parts.concat()),
                Some(ResponsePlan::Error(e)) => (e.status, String::new()),
                None => return Err(Diagnostic("replay_miss")),
            };
            let pass = status == t.expected.status && text == t.expected.text;
            if !pass {
                failures.push(&t.id)
            }
            cases.push(json!({"id":t.id,"pass":pass,"status":status,"bytes":text.len(),"digest":hash(&text),"rule":d.winner}))
        }
        Ok(
            json!({"id":self.manifest.id,"pass":failures.is_empty(),"failures":failures,"cases":cases,
           "digest":hash(&cases),"effects":0,"network":false}),
        )
    }
    pub fn compare(&self, other: &Self, strict: bool) -> Result<Value> {
        self.rules()?;
        other.rules()?;
        let mut first = None;
        for (i, (a, b)) in self.turns.iter().zip(&other.turns).enumerate() {
            let change = if a.prompt != b.prompt
                || a.model != b.model
                || a.provider != b.provider
                || a.previous != b.previous
            {
                Some("input")
            } else if a.parts.concat() != b.parts.concat() || a.status != b.status {
                Some("response")
            } else if strict && a.parts != b.parts {
                Some("segments")
            } else if strict && a.elapsed_ms != b.elapsed_ms {
                Some("timing")
            } else if a.expected != b.expected {
                Some("expectation")
            } else if a.files != b.files {
                Some("files")
            } else {
                None
            };
            if let Some(field) = change {
                first = Some(json!({"index":i,"field":field}));
                break;
            }
        }
        if first.is_none() && self.turns.len() != other.turns.len() {
            first = Some(json!({"index":self.turns.len().min(other.turns.len()),"field":"length"}))
        }
        if first.is_none() && self.manifest.artifacts != other.manifest.artifacts {
            first = Some(json!({"field":"artifacts"}))
        }
        Ok(json!({"match":first.is_none(),"strict":strict,"first":first}))
    }
    pub fn branch(&self, through: usize) -> Result<Recording> {
        if through == 0 || through > self.turns.len() {
            return Err(Diagnostic("missing_checkpoint"));
        }
        let mut recording = self.recording()?;
        recording.turns.truncate(through);
        Ok(recording)
    }
    pub fn minimize(&self, target: &str) -> Result<Self> {
        let failures = self.run()?["failures"].clone();
        if !failures
            .as_array()
            .is_some_and(|a| a.contains(&json!(target)))
        {
            return Err(Diagnostic("not_a_failure"));
        }
        let mut keep = BTreeSet::new();
        let mut next = Some(target);
        while let Some(id) = next {
            if !keep.insert(id) {
                return Err(BAD);
            }
            next = self
                .turns
                .iter()
                .find(|t| t.id == id)
                .ok_or(BAD)?
                .previous
                .as_deref();
        }
        let mut doc = self.recording()?;
        doc.turns.retain(|t| keep.contains(t.id.as_str()));
        let refs = doc
            .turns
            .iter()
            .flat_map(|t| t.files.iter())
            .collect::<BTreeSet<_>>();
        doc.artifacts.retain(|f| refs.contains(&f.name));
        let small = doc.seal()?;
        if !small.run()?["failures"]
            .as_array()
            .is_some_and(|a| a.contains(&json!(target)))
        {
            return Err(Diagnostic("lost_failure"));
        }
        Ok(small)
    }
}
