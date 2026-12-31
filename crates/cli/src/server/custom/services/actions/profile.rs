use super::*;
use mock_core::validation::Schema;
use std::path::Path;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(super) fn read_private(path: &Path, max: u64) -> Result<Vec<u8>> {
    use rustix::fs::{self, Mode, OFlags, ResolveFlags};
    use std::{io::Read, os::unix::fs::MetadataExt};
    let file = std::fs::File::from(
        fs::openat2(
            fs::CWD,
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
        )
        .map_err(|_| DENIED)?,
    );
    let meta = file.metadata().map_err(|_| DENIED)?;
    if !meta.is_file()
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o177 != 0
        || meta.nlink() != 1
        || meta.len() > max
    {
        return Err(DENIED);
    }
    let mut bytes = vec![];
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| DENIED)?;
    if bytes.len() as u64 > max {
        return Err(LIMIT);
    }
    Ok(bytes)
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub(super) fn read_private(_: &Path, _: u64) -> Result<Vec<u8>> {
    Err(UNSUPPORTED)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    pub schema: String,
    pub actions: Vec<Profile>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(untagged)]
pub(super) enum Arg {
    Fixed(String),
    Field { field: String },
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case")]
pub(super) enum Adapter {
    Fixture,
    Manual,
    File {
        path: String,
        sha256: String,
    },
    Command {
        runtime: String,
        sha256: String,
        #[serde(default)]
        source: String,
        #[serde(default)]
        args: Vec<Arg>,
    },
    Http {
        port: u16,
        path: String,
    },
    Mcp {
        port: u16,
        path: String,
        tool: String,
    },
}
const WORKER: bool = cfg!(all(
    feature = "commands",
    target_os = "linux",
    target_arch = "x86_64"
));
impl Adapter {
    pub fn supported(&self) -> bool {
        match self {
            Self::Command {
                runtime, sha256, ..
            } => {
                #[cfg(all(feature = "commands", target_os = "linux", target_arch = "x86_64"))]
                {
                    worker::supported(runtime, sha256)
                }
                #[cfg(not(all(
                    feature = "commands",
                    target_os = "linux",
                    target_arch = "x86_64"
                )))]
                {
                    let _ = (runtime, sha256);
                    false
                }
            }
            _ => true,
        }
    }
    pub fn port(&self) -> Option<u16> {
        match self {
            Self::Http { port, .. } | Self::Mcp { port, .. } => Some(*port),
            _ => None,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Self::Command { runtime, .. } => runtime,
            Self::Fixture => "fixture",
            Self::Manual => "manual",
            Self::Http { .. } => "http",
            Self::Mcp { .. } => "mcp",
            Self::File { .. } => "file",
        }
    }
    fn validate(&self) -> Result<()> {
        let digest = |s: &str| s.len() == 64 && s.bytes().all(|v| v.is_ascii_hexdigit());
        match self {
            Self::File { path, sha256 } => {
                if !Path::new(path).is_absolute() || path.len() > 4096 || !digest(sha256) {
                    return Err(INVALID);
                }
            }
            Self::Command {
                runtime,
                sha256,
                source,
                args,
            } => {
                let native = matches!(runtime.as_str(), "cat" | "sha256sum");
                if !matches!(
                    runtime.as_str(),
                    "cat" | "sha256sum" | "bash" | "python" | "node" | "powershell"
                ) || !digest(sha256)
                    || source.len() > 4096
                    || source.contains('\0')
                    || source.contains("{{")
                    || source.lines().any(|l| {
                        mock_core::pack::sensitive(l) || crate::server::client::credentials_in(l)
                    })
                    || args.len() > 12
                    || native && (!source.is_empty() || !args.is_empty())
                    || !native && source.trim().is_empty()
                    || args.iter().any(|a| !match a {
                        Arg::Fixed(s) => argument(s),
                        Arg::Field { field } => safe(field),
                    })
                {
                    return Err(INVALID);
                }
            }
            Self::Mcp { port, path, .. } | Self::Http { port, path }
                if *port < 1024
                    || !path.starts_with('/')
                    || path.starts_with("/control/")
                    || path.len() > 256
                    || !path[1..].split('/').all(safe)
                    || matches!(self,Self::Mcp{tool,..} if !safe(tool)) =>
            {
                return Err(INVALID);
            }
            _ => (),
        }
        Ok(())
    }
    pub fn launch(&self, input: &Value) -> Result<Launch> {
        let Self::Command {
            runtime,
            source,
            sha256,
            args,
        } = self
        else {
            return Err(INVALID);
        };
        let mut arguments = vec![];
        for arg in args {
            let v = match arg {
                Arg::Fixed(s) => s.clone(),
                Arg::Field { field } => match input.get(field) {
                    Some(Value::String(v)) => v.clone(),
                    Some(v) if v.is_u64() || v.is_boolean() => v.to_string(),
                    _ => return Err(INVALID),
                },
            };
            if !argument(&v) {
                return Err(DENIED);
            }
            arguments.push(v)
        }
        Ok(Launch {
            runtime: runtime.clone(),
            sha256: sha256.clone(),
            source: source.clone(),
            arguments,
        })
    }
}
fn argument(s: &str) -> bool {
    safe(s) && !s.starts_with('-')
}
fn parser() -> String {
    "json".into()
}
fn timeout() -> u64 {
    2000
}
fn expiry() -> u64 {
    30000
}
fn read() -> String {
    "read".into()
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    pub id: String,
    pub project: String,
    pub service: String,
    pub tenant: String,
    pub adapter: Adapter,
    pub input: Value,
    pub output: Value,
    pub fields: BTreeSet<String>,
    #[serde(default = "read")]
    pub effect: String,
    #[serde(default = "parser")]
    pub parser: String,
    #[serde(default = "timeout")]
    pub timeout_ms: u64,
    #[serde(default = "expiry")]
    pub ttl_ms: u64,
    #[serde(default)]
    pub fixture: Option<Value>,
    pub post_path: Option<String>,
    #[serde(default)]
    pub delay_ms: u64,
    #[serde(default)]
    pub exits: BTreeMap<String, u16>,
    #[serde(default)]
    pub retain: bool,
}
pub(super) fn screen(value: &Value) -> Result<()> {
    let encoded = value.to_string();
    if !value.is_object() || encoded.len() > 8192 {
        return Err(LIMIT);
    }
    files::screen(value).map_err(|_| DENIED)?;
    scripts::screen(value).map_err(|_| DENIED)?;
    if crate::server::client::credentials_in(&encoded) {
        return Err(DENIED);
    }
    Ok(())
}
fn validate(schema: &Value, value: &Value) -> Result<()> {
    if !Schema::compile(schema)?.validate(value, "", 1)?.is_empty() {
        return Err(INVALID);
    }
    Ok(())
}
impl Profile {
    pub fn check(&self, host: bool) -> Result<()> {
        if ![&self.id, &self.project, &self.service, &self.tenant]
            .iter()
            .all(|x| safe(x))
            || !(20..=5000).contains(&self.timeout_ms)
            || self.delay_ms > 5000
            || !(50..=300000).contains(&self.ttl_ms)
            || self.fields.is_empty()
            || self.fields.len() > 32
            || self.fields.iter().any(|key| !safe(key))
            || !matches!(self.parser.as_str(), "line" | "json")
            || !matches!(self.effect.as_str(), "read" | "write")
            || self.exits.len() > 16
            || self.exits.iter().any(|(exit, status)| {
                exit.parse::<u8>().is_err()
                    || !(200..=599).contains(status)
                    || (300..400).contains(status)
                    || matches!(status, 204 | 205 | 304)
            })
            || self.effect == "write"
                && !matches!(self.adapter, Adapter::Http { .. } | Adapter::Mcp { .. })
            || matches!(self.adapter, Adapter::Fixture) && self.fixture.is_none()
        {
            return Err(INVALID);
        }
        if let Some(path) = &self.post_path
            && (!host || !safe(path) || path.starts_with('_'))
        {
            return Err(DENIED);
        }
        if !host && !matches!(self.adapter, Adapter::Fixture | Adapter::Manual) {
            return Err(DENIED);
        }
        self.adapter.validate()?;
        Schema::compile(&self.input)?;
        Schema::compile(&self.output)?;
        files::screen(&self.input)?;
        files::screen(&self.output)?;
        if let Some(value) = &self.fixture {
            self.project_output(value)?;
        }
        Ok(())
    }
    pub fn check_input(&self, input: &Value) -> Result<()> {
        screen(input)?;
        validate(&self.input, input)?;
        if matches!(self.adapter, Adapter::Command { .. }) {
            self.adapter.launch(input)?;
        }
        Ok(())
    }
    pub fn digest(&self) -> String {
        hash(json!(self).to_string().as_bytes())
    }
    pub fn summary(&self) -> Value {
        json!({"name":self.id,"service":self.service,"tenant":self.tenant,"adapter":self.adapter.name(),"post_path":self.post_path,
            "effect":self.effect,"profile":self.digest(),"available":self.adapter.supported(),"timeout_ms":self.timeout_ms,
            "fixture":self.fixture.is_some(),"record":self.retain,"fields":self.fields,"worker_build":WORKER})
    }
    pub fn detail(&self, input: &Value) -> Result<Value> {
        let mut view = json!(self);
        if let Adapter::File { .. } = &self.adapter {
            view["adapter"]["path"] = json!("[host file]");
        }
        if matches!(self.adapter, Adapter::Command { .. }) {
            view["arguments"] = json!(self.adapter.launch(input)?.arguments)
        }
        Ok(view)
    }
    pub fn project_output(&self, v: &Value) -> Result<Value> {
        if !v.is_object() {
            return Err(PARSE);
        }
        let mut data = json!({});
        for field in &self.fields {
            if let Some(value) = v.get(field) {
                data[field] = value.clone()
            }
        }
        screen(&data).map_err(|_| PARSE)?;
        validate(&self.output, &data).map_err(|_| PARSE)?;
        Ok(data)
    }
    pub fn result(&self, exit: i32, bytes: &[u8]) -> Result<(u16, Value)> {
        let status = match self.exits.get(&exit.to_string()) {
            Some(status) => *status,
            None if exit == 0 => 200,
            _ => return Err(Diagnostic("action_exit")),
        };
        if bytes.len() > 16384 {
            return Err(LIMIT);
        }
        let value = if self.parser == "json" {
            decode(bytes, Format::Json).map_err(|_| PARSE)?
        } else {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| PARSE)?
                .trim_end_matches(['\r', '\n']);
            if text.contains(['\r', '\n']) {
                return Err(PARSE);
            }
            json!({"text":text})
        };
        Ok((status, self.project_output(&value)?))
    }
}
