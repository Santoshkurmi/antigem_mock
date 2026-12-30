//! Seeded logical pack execution. No sockets, host commands or implicit retries.
pub use output::{Command, command};
mod output;
use crate::{
    Diagnostic, Result,
    matching::Hints,
    pack::{Pack, sensitive},
    session::name,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_suite");
const LIMIT: Diagnostic = Diagnostic("suite_budget");
const CHANGED: Diagnostic = Diagnostic("report_mismatch");
const EXCLUDED: Diagnostic = Diagnostic("required_case_excluded");
fn digest(value: &impl Serialize) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_value(value)
                .expect("typed value")
                .to_string()
        )
    )
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    None,
    RetryOnce,
    WrongReply,
    Slow,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub provider: String,
    pub temperature_milli: u16,
    pub account: String,
    pub version: String,
    pub fault: Fault,
}
impl Case {
    fn supported(&self) -> bool {
        matches!(
            (self.provider.as_str(), self.version.as_str()),
            ("openai", "v1")
                | ("anthropic", "2026-10-21" | "2023-06-01")
                | ("gemini", "v1beta" | "v1")
        )
    }
    fn id(&self, seed: u64) -> String {
        format!("case-{}", &digest(&(seed, self))[..16])
    }
    fn pairs(&self) -> Vec<String> {
        let axes = [
            self.provider.clone(),
            self.temperature_milli.to_string(),
            self.account.clone(),
            self.version.clone(),
            format!("{:?}", self.fault),
        ];
        let mut out = Vec::with_capacity(10);
        for (i, a) in axes.iter().enumerate() {
            for (j, b) in axes.iter().enumerate().skip(i + 1) {
                out.push(format!("{i}={a}|{j}={b}"))
            }
        }
        out
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    pub schema: String,
    pub title: String,
    pub seed: u64,
    pub providers: Vec<String>,
    pub temperatures_milli: Vec<u16>,
    pub accounts: Vec<String>,
    pub versions: Vec<String>,
    pub faults: Vec<Fault>,
    pub mandatory: Vec<Case>,
    pub timeout_ms: u64,
    pub retries: u8,
    pub max_cases: usize,
    pub max_attempts: usize,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Shard {
    pub index: usize,
    pub count: usize,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Debug)]
pub enum Status {
    Passed,
    Failed,
    TimedOut,
    Exhausted,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub id: String,
    pub case: Case,
    pub status: Status,
    pub attempts: Vec<String>,
    pub virtual_ms: u64,
    pub failed_turns: Vec<String>,
    pub trace: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub schema: String,
    pub title: String,
    pub seed: u64,
    pub suite: String,
    pub pack: String,
    pub shard: Shard,
    pub total: usize,
    pub interrupted: bool,
    pub cases: Vec<Row>,
    pub checksum: String,
}
impl Report {
    fn fingerprint(&self) -> String {
        let mut copy = self.clone();
        copy.checksum.clear();
        digest(&copy)
    }
    pub fn verify(&self) -> Result<()> {
        if self.schema != "antigem.report/v1"
            || [&self.suite, &self.pack]
                .iter()
                .any(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
            || self
                .cases
                .iter()
                .map(|r| &r.id)
                .collect::<BTreeSet<_>>()
                .len()
                != self.cases.len()
            || self.total == 0
            || self.checksum != self.fingerprint()
            || self.total > 128
            || self.cases.len() > self.total
            || self.interrupted != (self.cases.len() != self.total)
            || !valid_title(&self.title)
            || self.shard.count == 0
            || self.shard.index >= self.shard.count
            || self.cases.iter().any(|r| {
                r.id != r.case.id(self.seed)
                    || r.attempts.is_empty()
                    || r.attempts.len() > 2
                    || r.attempts
                        .iter()
                        .any(|x| !matches!(x.as_str(), "ok" | "mismatch" | "timeout" | "retryable"))
                    || !valid_case(&r.case)
                    || r.trace.len() != 64
                    || !r.trace.bytes().all(|x| x.is_ascii_hexdigit())
                    || r.failed_turns.iter().any(|x| !name(x) || sensitive(x))
            })
        {
            return Err(CHANGED);
        }
        Ok(())
    }
    pub fn pass(&self) -> bool {
        !self.interrupted
            && !self.cases.is_empty()
            && self.cases.iter().all(|r| r.status == Status::Passed)
    }
    pub fn failures(&self) -> Vec<&str> {
        self.cases
            .iter()
            .filter(|r| r.status != Status::Passed)
            .map(|r| r.id.as_str())
            .collect()
    }
    pub fn compare(&self, other: &Self) -> Result<Value> {
        self.verify()?;
        other.verify()?;
        let left = self
            .cases
            .iter()
            .map(|r| (&r.id, r))
            .collect::<BTreeMap<_, _>>();
        let right = other
            .cases
            .iter()
            .map(|r| (&r.id, r))
            .collect::<BTreeMap<_, _>>();
        let ids: BTreeSet<_> = left.keys().chain(right.keys()).collect();
        let changed = ids
            .into_iter()
            .filter(|id| left.get(**id) != right.get(**id))
            .collect::<Vec<_>>();
        Ok(
            json!({"match":self.checksum==other.checksum,"changed":changed,"same_plan":self.suite==other.suite,
            "same_pack":self.pack==other.pack,"first":changed.first(),"interrupted":self.interrupted||other.interrupted}),
        )
    }
}
fn unique<T: Ord>(items: &[T]) -> bool {
    !items.is_empty()
        && items.len() <= 16
        && items.iter().collect::<BTreeSet<_>>().len() == items.len()
}
fn valid_title(title: &str) -> bool {
    !title.trim().is_empty()
        && title.len() <= 100
        && !title.chars().any(char::is_control)
        && !sensitive(title)
}
fn valid_case(case: &Case) -> bool {
    case.supported()
        && name(&case.account)
        && !sensitive(&case.account)
        && case.temperature_milli <= 2000
}
pub struct Runner {
    suite: Suite,
    pack: Pack,
    selected: Vec<Case>,
    pairs: usize,
    excluded: usize,
    elapsed: u64,
    last: Option<Report>,
}
impl Runner {
    pub fn new(suite: Suite, pack: Pack) -> Result<Self> {
        let s = &suite;
        if s.schema != "antigem.suite/v1"
            || !valid_title(&s.title)
            || s.retries > 1
            || !(1..=60000).contains(&s.timeout_ms)
            || !(1..=128).contains(&s.max_cases)
            || !(1..=256).contains(&s.max_attempts)
            || !unique(&s.providers)
            || !unique(&s.accounts)
            || !unique(&s.temperatures_milli)
            || !unique(&s.versions)
            || !unique(&s.faults)
            || s.versions.iter().any(|v| !name(v) || sensitive(v))
            || s.providers
                .iter()
                .any(|v| !matches!(v.as_str(), "openai" | "anthropic" | "gemini"))
            || s.mandatory.len() > 32
            || s.mandatory.iter().collect::<BTreeSet<_>>().len() != s.mandatory.len()
        {
            return Err(BAD);
        }
        let size = s.providers.len()
            * s.accounts.len()
            * s.temperatures_milli.len()
            * s.versions.len()
            * s.faults.len();
        if size > 2048 {
            return Err(LIMIT);
        }
        let mut eligible = BTreeMap::new();
        let mut uncovered = BTreeSet::new();
        let mut excluded = 0;
        for provider in &s.providers {
            for account in &s.accounts {
                for version in &s.versions {
                    for &temperature_milli in &s.temperatures_milli {
                        for &fault in &s.faults {
                            let c = Case {
                                provider: provider.clone(),
                                account: account.clone(),
                                version: version.clone(),
                                temperature_milli,
                                fault,
                            };
                            if !c.supported() {
                                excluded += 1;
                                continue;
                            }
                            if !valid_case(&c) {
                                return Err(BAD);
                            }
                            let pairs = c.pairs();
                            uncovered.extend(pairs.iter().cloned());
                            eligible.insert(c.id(s.seed), (c, pairs));
                        }
                    }
                }
            }
        }
        if eligible.is_empty() {
            return Err(EXCLUDED);
        }
        let pairs = uncovered.len();
        let mut selected = vec![];
        for case in &s.mandatory {
            let (c, rows) = eligible.remove(&case.id(s.seed)).ok_or(EXCLUDED)?;
            for pair in rows {
                uncovered.remove(&pair);
            }
            selected.push(c)
        }
        while !uncovered.is_empty() {
            let id = eligible
                .iter()
                .max_by_key(|(_, (_, p))| p.iter().filter(|t| uncovered.contains(*t)).count())
                .ok_or(BAD)?
                .0
                .clone();
            let (case, keys) = eligible.remove(&id).ok_or(BAD)?;
            for pair in keys {
                uncovered.remove(&pair);
            }
            selected.push(case);
            if selected.len() > s.max_cases {
                return Err(LIMIT);
            }
        }
        let attempts = selected.len()
            + selected
                .iter()
                .filter(|c| c.fault == Fault::RetryOnce && s.retries == 1)
                .count();
        if selected.len() > s.max_cases
            || attempts > s.max_attempts
            || selected.len() * json!(pack).to_string().len() > 16 * 1024 * 1024
        {
            return Err(LIMIT);
        }
        let elapsed = pack.recording()?.turns.iter().map(|t| t.elapsed_ms).sum();
        Ok(Self {
            suite,
            pack,
            selected,
            pairs,
            excluded,
            elapsed,
            last: None,
        })
    }
    pub fn validate(&self) -> Value {
        json!({"valid":true,"suite":digest(&self.suite),"pack":digest(&self.pack),"selected":self.selected.len()})
    }
    pub fn dry_run(&self) -> Value {
        let cases=self.selected.iter().map(|c|json!({"id":c.id(self.suite.seed),"case":c,"mandatory":self.suite.mandatory.contains(c)})).collect::<Vec<_>>();
        json!({"seed":self.suite.seed,"cases":cases,"eligible_pairs":self.pairs,"excluded":self.excluded,"reason":"unsupported provider/version","executed":0})
    }
    fn execute(&self, case: &Case) -> Result<Row> {
        let id = case.id(self.suite.seed);
        let mut attempts = vec![];
        let mut virtual_ms = self.elapsed;
        let mut failures = vec![];
        let mut trace = digest(&(&id, "not_completed"));
        if case.fault == Fault::RetryOnce {
            attempts.push("retryable".into());
            virtual_ms += 5;
        }
        let status = if case.fault == Fault::RetryOnce && self.suite.retries == 0 {
            virtual_ms = 5;
            Status::Exhausted
        } else if case.fault == Fault::Slow || virtual_ms > self.suite.timeout_ms {
            virtual_ms = self.suite.timeout_ms;
            attempts.push("timeout".into());
            Status::TimedOut
        } else {
            let mut doc = self.pack.recording()?;
            for turn in &mut doc.turns {
                turn.provider.clone_from(&case.provider);
            }
            if case.fault == Fault::WrongReply {
                let first = doc.turns.first_mut().ok_or(BAD)?;
                first.status = if first.expected.status == 503 {
                    500
                } else {
                    503
                };
                first.parts.clear();
            }
            let selected = doc.seal()?;
            let hints = Hints {
                account: Some(case.account.clone()),
                client: Some(case.version.clone()),
                attempt: attempts.len() as u32 + 1,
                seed: Some(self.suite.seed),
                ..Hints::default()
            };
            let observed = selected.run_with(&hints, Some(case.temperature_milli))?;
            trace = digest(&observed);
            failures = serde_json::from_value(observed["failures"].clone()).map_err(|_| BAD)?;
            if observed["pass"] == true {
                attempts.push("ok".into());
                Status::Passed
            } else {
                attempts.push("mismatch".into());
                Status::Failed
            }
        };
        Ok(Row {
            id,
            case: case.clone(),
            status,
            attempts,
            virtual_ms,
            failed_turns: failures,
            trace,
        })
    }
    pub fn run(
        &mut self,
        shard: Shard,
        resume: Option<Report>,
        stop: impl Fn(usize) -> bool,
    ) -> Result<Report> {
        if shard.count == 0 || shard.count > self.selected.len() || shard.index >= shard.count {
            return Err(BAD);
        }
        let selected: Vec<_> = self
            .selected
            .iter()
            .enumerate()
            .filter(|(i, _)| i % shard.count == shard.index)
            .map(|(_, c)| c)
            .collect();
        let mut result = Report {
            schema: "antigem.report/v1".into(),
            seed: self.suite.seed,
            title: self.suite.title.clone(),
            suite: digest(&self.suite),
            pack: digest(&self.pack),
            total: selected.len(),
            cases: vec![],
            shard,
            interrupted: false,
            checksum: String::new(),
        };
        if let Some(prior) = resume {
            prior.verify()?;
            if prior.shard != shard
                || prior.suite != result.suite
                || prior.pack != result.pack
                || prior.total != result.total
                || prior.seed != result.seed
                || prior.title != result.title
                || !prior.interrupted
                || prior
                    .cases
                    .iter()
                    .zip(&selected)
                    .any(|(r, c)| &r.case != *c)
            {
                return Err(CHANGED);
            }
            result.cases = prior.cases;
        }
        for c in selected.into_iter().skip(result.cases.len()) {
            if stop(result.cases.len()) {
                result.interrupted = true;
                break;
            }
            result.cases.push(self.execute(c)?)
        }
        result.checksum = result.fingerprint();
        self.last = Some(result.clone());
        Ok(result)
    }
    pub fn reset(&mut self) {
        self.last = None
    }
    pub fn replay(&self, id: &str) -> Result<Row> {
        let case = self
            .selected
            .iter()
            .find(|c| c.id(self.suite.seed) == id)
            .ok_or(BAD)?;
        self.execute(case)
    }
    pub fn coverage(&self, report: &Report) -> Result<Value> {
        report.verify()?;
        if report.suite != digest(&self.suite) || report.pack != digest(&self.pack) {
            return Err(CHANGED);
        }
        let pairs: BTreeSet<_> = report.cases.iter().flat_map(|r| r.case.pairs()).collect();
        let missing = self
            .suite
            .mandatory
            .iter()
            .filter(|c| !report.cases.iter().any(|r| r.case == **c))
            .map(|c| c.id(self.suite.seed))
            .collect::<Vec<_>>();
        Ok(
            json!({"covered_pairs":pairs.len(),"eligible_pairs":self.pairs,"excluded":self.excluded,"missing_mandatory":missing,
            "executed":report.cases.len(),"failed":report.failures(),"attempts":report.cases.iter().map(|r|r.attempts.len()).sum::<usize>()}),
        )
    }
    pub fn minimize(&self, id: &str) -> Result<Suite> {
        let row = self.replay(id)?;
        if row.status == Status::Passed {
            return Err(Diagnostic("not_a_failure"));
        }
        let c = row.case;
        let mut s = self.suite.clone();
        s.providers = vec![c.provider.clone()];
        s.accounts = vec![c.account.clone()];
        s.versions = vec![c.version.clone()];
        s.temperatures_milli = vec![c.temperature_milli];
        s.faults = vec![c.fault];
        s.mandatory = vec![c];
        Ok(s)
    }
    pub fn last(&self) -> Option<&Report> {
        self.last.as_ref()
    }
}
