//! Embeddable runner and optional loopback service.
pub use mock_core::runner;
#[cfg(feature = "server")]
pub mod local_session;
pub mod packs;
#[cfg(feature = "server")]
pub mod server;
use mock_core::{Diagnostic, Format, MAX_INPUT, Result, rules::Scenario};
use std::{fs::File, io::Read};
pub fn read_input(path: &str) -> Result<(Vec<u8>, Format)> {
    let format = if path.ends_with(".yaml") || path.ends_with(".yml") {
        Format::Yaml
    } else {
        Format::Json
    };
    let mut bytes = vec![];
    File::open(path)
        .map_err(|_| Diagnostic("input_io"))?
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Diagnostic("input_io"))?;
    Ok((bytes, format))
}

pub fn load_scenario(path: &str) -> Result<Scenario> {
    let (bytes, format) = read_input(path)?;
    Scenario::load(&bytes, format)
}

pub mod handbook;
pub const VERSION: &str = env!("ANTIGEM_VERSION");
pub const TARGET: &str = env!("ANTIGEM_TARGET");

#[cfg(feature = "updates")]
pub mod updates;
