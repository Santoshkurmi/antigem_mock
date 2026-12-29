use crate::{Diagnostic, Result};
use serde::{Deserialize, Serialize};

macro_rules! id {
    ($name:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);
        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl TryFrom<String> for $name {
            type Error = Diagnostic;
            fn try_from(s: String) -> Result<Self> {
                if !(1..=64).contains(&s.len())
                    || !s
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                {
                    return Err(Diagnostic("invalid_id"));
                }
                Ok(Self(s))
            }
        }
    };
}
id!(RunId);
id!(RequestId);
id!(ActorId);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Version {
    #[serde(rename = "antigem.mock/v1")]
    V1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Text,
    Delay,
    Fault,
    Tools,
    Reasoning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub id: RequestId,
    pub actor: ActorId,
    pub model: String,
    pub input: String,
    pub stream: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Throttled,
    Unavailable,
    Interrupted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Text { value: String },
    Wait { ms: u64 },
    Finish {},
    Fail { fault: Fault },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub schema: Version,
    pub run: RunId,
    pub requires: Vec<Capability>,
    pub request: Request,
    pub actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Completed,
    Failed,
    Interrupted,
    Canceled,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub schema: Version,
    pub run: RunId,
    pub request: RequestId,
    pub sequence: u32,
    pub virtual_ms: u64,
    pub action: Action,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub schema: Version,
    pub run: RunId,
    pub request: RequestId,
    pub outcome: Outcome,
    pub accepted_events: u32,
    pub virtual_ms: u64,
}

/// Adapters translate transport-specific contracts, never the simulation rules.
pub trait Provider {
    type Input;
    type Record;
    fn capabilities(&self) -> &[Capability];
    fn normalize(&self, input: Self::Input) -> Result<Request>;
    fn render(&self, event: &Event) -> Result<Self::Record>;
}
