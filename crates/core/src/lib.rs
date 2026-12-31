//! Socket-free contracts and deterministic execution for AntiGem API Mock.
pub mod assertions;
pub mod billing;
pub mod choice;
mod contract;
pub mod conversation;
mod decode;
pub mod dialects;
pub mod faults;
pub mod generation;
pub mod graph;
pub mod input;
pub mod journey;
pub mod matching;
pub mod pack;
pub mod project;
pub mod rules;
mod run;
pub mod runner;
pub mod schedule;
pub mod schema;
pub mod session;
pub mod streaming;
pub mod team;
pub mod template;
pub mod timeline;
pub mod toolbox;
pub mod validation;
#[cfg(feature = "yaml")]
mod yaml;

pub use contract::*;
pub use decode::{Format, decode, parse};
pub use run::*;

/// The host may impose smaller limits. Fixtures cannot raise them.
pub const MAX_INPUT: usize = 1 << 20;
pub const MAX_TEXT: usize = 64 << 10;
pub const MAX_OUTPUT: usize = 1 << 20;
pub const MAX_DEPTH: usize = 24;
pub const MAX_NODES: usize = 16384;
pub const MAX_ACTIONS: usize = 512;
pub const MAX_VIRTUAL_MS: u64 = 60_000;
pub const MAX_ACTIVE_RUNS: usize = 1;
pub const MAX_ARTIFACT_BYTES: usize = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Diagnostic(pub &'static str);

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Diagnostic {}

pub type Result<T> = std::result::Result<T, Diagnostic>;
