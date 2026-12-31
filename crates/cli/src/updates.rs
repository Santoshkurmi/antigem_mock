//! Maintenance is a separate process from mock traffic. No user-supplied URLs,
//! proxy inheritance, provider credentials, shell invocation or unverified installs.
use crate::{TARGET, VERSION};
use mock_core::{Diagnostic, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
const LATEST: &str = "https://api.github.com/repos/antigem/antigem_api_mock/releases/latest";
const REPO: &str = "https://github.com/antigem/antigem_api_mock/releases/download";
const IO: Diagnostic = Diagnostic("update_storage_unavailable");
const BAD: Diagnostic = Diagnostic("unverified_release");
const NET: Diagnostic = Diagnostic("github_unavailable");
const OFF: Diagnostic = Diagnostic("updates_disabled");
const LIMIT: u64 = 96 << 20;
const TTL: u64 = 24 * 60 * 60;
pub const HELP: &str = "antigem-mock update [check|status|auto on|notify|off]\n  check reads GitHub, update installs, status reads the cache. Set ANTIGEM_NO_UPDATE=1 for offline use.";

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn disabled() -> bool {
    env::var_os("ANTIGEM_NO_UPDATE").is_some() || env::var_os("CI").is_some()
}
fn dir() -> Result<PathBuf> {
    #[cfg(not(windows))]
    let home = || env::var_os("HOME").map(PathBuf::from);
    #[cfg(windows)]
    let root = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|v| v.join(".config")));
    root.filter(|p| p.is_absolute())
        .map(|p| p.join("antigem-mock"))
        .ok_or(IO)
}
fn ensure_folder(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(path).map_err(|_| IO)?;
    let meta = path.symlink_metadata().map_err(|_| IO)?;
    if !meta.is_dir() {
        return Err(IO);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o022 != 0 {
            return Err(IO);
        }
    }
    Ok(())
}
fn store(folder: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    ensure_folder(folder)?;
    let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(|_| IO)?;
    temp.write_all(bytes)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|_| IO)?;
    temp.persist(folder.join(name)).map_err(|_| IO)?;
    Ok(())
}
fn small(path: &Path) -> Option<String> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }
    let mut data = String::new();
    File::open(path)
        .ok()?
        .take(4097)
        .read_to_string(&mut data)
        .ok()?;
    Some(data)
}
fn mode(folder: &Path) -> &'static str {
    let p = folder.join("mode");
    match small(&p).as_deref() {
        Some("on") => "on",
        Some("notify") => "notify",
        None if matches!(p.try_exists(), Ok(false))
            && option_env!("ANTIGEM_OFFICIAL_BUILD") == Some("1") =>
        {
            "notify"
        }
        _ => "off",
    }
}
pub fn set_mode(value: &str) -> Result<()> {
    if !matches!(value, "on" | "off" | "notify") {
        return Err(Diagnostic("invalid_update_mode"));
    }
    store(&dir()?, "mode", value.as_bytes())
}
fn number(text: &str) -> Result<[u32; 3]> {
    let mut result = [0; 3];
    let mut parts = text.split('.');
    for v in &mut result {
        let part = parts.next().ok_or(BAD)?;
        *v = part.parse().map_err(|_| BAD)?;
        if v.to_string() != part {
            return Err(BAD);
        }
    }
    if parts.next().is_some() {
        return Err(BAD);
    }
    Ok(result)
}
#[derive(Debug)]
struct Asset {
    version: String,
    url: String,
    size: u64,
    hash: String,
}
fn select(doc: &Value, target: &str, current: &str) -> Result<Option<Asset>> {
    if doc["draft"] != false || doc["prerelease"] != false {
        return Err(BAD);
    }
    let tag = doc["tag_name"].as_str().ok_or(BAD)?;
    let version = tag.strip_prefix('v').ok_or(BAD)?;
    if number(version)? <= number(current)? {
        return Ok(None);
    }
    let ext = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let name = format!("antigem-mock-{target}{ext}");
    let url = format!("{REPO}/{tag}/{name}");
    let mut assets = doc["assets"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .filter(|a| a["name"] == name);
    let asset = assets
        .next()
        .ok_or(Diagnostic("release_not_available_for_target"))?;
    let size = asset["size"].as_u64().ok_or(BAD)?;
    let hash = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .ok_or(BAD)?;
    if assets.next().is_some()
        || asset["state"] != "uploaded"
        || asset["browser_download_url"] != url
        || !(1..=LIMIT).contains(&size)
        || hash.len() != 64
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(BAD);
    }
    Ok(Some(Asset {
        version: version.to_owned(),
        url,
        size,
        hash: hash.to_owned(),
    }))
}
fn https(seconds: u64) -> ureq::Agent {
    #[allow(deprecated)] // Portable, explicit TLS provider for the Android NDK and desktop builds.
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .https_only(true)
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(concat!("antigem-mock/", env!("ANTIGEM_VERSION")))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}
fn latest() -> Result<Option<Asset>> {
    let mut response = https(10)
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|_| NET)?;
    if response.status() == 404 {
        return Err(Diagnostic("no_published_release"));
    }
    if response.status() != 200 {
        return Err(NET);
    }
    let data = response
        .body_mut()
        .with_config()
        .limit(1 << 20)
        .read_to_vec()
        .map_err(|_| BAD)?;
    select(
        &serde_json::from_slice(&data).map_err(|_| BAD)?,
        TARGET,
        VERSION,
    )
}
fn redirect(location: &str) -> bool {
    [
        "https://release-assets.githubusercontent.com/",
        "https://objects.githubusercontent.com/",
    ]
    .iter()
    .any(|prefix| location.starts_with(prefix))
        && !location.contains(['\\', '#'])
}
fn verify(reader: impl Read, mut writer: impl Write, asset: &Asset) -> Result<()> {
    let mut source = reader.take(asset.size + 1);
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut bytes = [0; 65536];
    loop {
        let n = source.read(&mut bytes).map_err(|_| NET)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hash.update(&bytes[..n]);
        writer.write_all(&bytes[..n]).map_err(|_| IO)?;
    }
    if size != asset.size || format!("{:x}", hash.finalize()) != asset.hash {
        return Err(BAD);
    }
    Ok(())
}
fn install(asset: &Asset, automatic: bool, folder: &Path) -> Result<()> {
    let exe = env::current_exe().map_err(|_| IO)?;
    let parent = exe.parent().ok_or(IO)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| Diagnostic("executable_directory_not_writable"))?;
    let agent = https(90);
    let mut response = agent.get(&asset.url).call().map_err(|_| NET)?;
    if response.status().is_redirection() {
        let next = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .filter(|s| redirect(s))
            .ok_or(BAD)?
            .to_owned();
        response = agent.get(next).call().map_err(|_| NET)?;
    }
    if response.status() != 200 {
        return Err(NET);
    }
    verify(response.body_mut().as_reader(), &mut temp, asset)?;
    temp.as_file().sync_all().map_err(|_| IO)?;
    if automatic && mode(folder) != "on" {
        return Err(OFF);
    }
    replace(temp.path())
}

fn replace(path: &Path) -> Result<()> {
    // Windows must move the running image before installing its replacement.
    // Keep a complete local backup until the new image has taken its place.
    #[cfg(windows)]
    let (exe, backup) = {
        let exe = env::current_exe().map_err(|_| IO)?;
        let backup = tempfile::NamedTempFile::new_in(exe.parent().ok_or(IO)?).map_err(|_| IO)?;
        fs::copy(&exe, backup.path()).map_err(|_| IO)?;
        (exe, backup)
    };
    if self_replace::self_replace(path).is_err() {
        #[cfg(windows)]
        if !exe.exists()
            && let Err(error) = backup.persist_noclobber(exe)
        {
            let _ = error.file.keep();
        }
        return Err(Diagnostic("update_replace_failed"));
    }
    Ok(())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    checked: u64,
    latest: Option<String>,
    installed: bool,
    error: Option<String>,
}
fn cache_name() -> &'static str {
    // After replacement, current_exe may point to a renamed or deleted file.
    // The old running server must keep observing the installer's original key.
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let exe = env::current_exe().unwrap_or_default();
        let id = format!("{:x}", Sha256::digest(exe.as_os_str().as_encoded_bytes()));
        format!("release-{TARGET}-{VERSION}-{}.json", &id[..16])
    })
}
fn read(folder: &Path) -> Cache {
    small(&folder.join(cache_name()))
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn recent(cache: &Cache) -> bool {
    let ttl = if cache.error.is_some() { 3600 } else { TTL };
    now()
        .checked_sub(cache.checked)
        .is_some_and(|age| age < ttl)
}
fn needs_check(cache: &Cache, install: bool) -> bool {
    !recent(cache)
        || (install && cache.error.is_none() && cache.latest.is_some() && !cache.installed)
}
pub fn status() -> Value {
    let folder = dir().ok();
    let cache = folder.as_deref().map(read).unwrap_or_default();
    let latest = cache
        .latest
        .filter(|v| number(v).is_ok_and(|n| n > number(VERSION).unwrap()));
    let restart = cache.installed && latest.is_some();
    let mode = folder.as_deref().map(mode).unwrap_or("off");
    json!({"current":VERSION,"target":TARGET,"mode":mode,"disabled":disabled()||folder.is_none(),
           "latest":latest,"restart":restart,"checked":cache.checked,"error":cache.error})
}
pub fn refresh(install_now: bool, automatic: bool) -> Result<Value> {
    if disabled() {
        return Err(OFF);
    }
    let folder = dir()?;
    if automatic && mode(&folder) == "off" {
        return Err(OFF);
    }
    ensure_folder(&folder)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(folder.join("update.lock"))
        .map_err(|_| IO)?;
    lock.try_lock()
        .map_err(|_| Diagnostic("update_in_progress"))?;
    let prior = read(&folder);
    if automatic && !needs_check(&prior, install_now) {
        return Ok(status());
    }
    let mut cache = Cache {
        checked: now(),
        ..Default::default()
    };
    let result = latest().and_then(|asset| {
        if let Some(asset) = asset {
            cache.installed = prior.installed && prior.latest.as_ref() == Some(&asset.version);
            cache.latest = Some(asset.version.clone());
            if install_now && !cache.installed {
                install(&asset, automatic, &folder)?;
                cache.installed = true;
            }
        }
        Ok(())
    });
    if let Err(e) = &result {
        cache.error = Some(e.to_string());
        if cache.latest.is_none() {
            cache.latest = prior.latest;
            cache.installed = prior.installed;
        }
    }
    store(
        &folder,
        cache_name(),
        &serde_json::to_vec(&cache).map_err(|_| IO)?,
    )?;
    result?;
    Ok(status())
}
pub fn startup(op: &str) {
    if matches!(op, "serve" | "ui") {
        let _ = cache_name();
    }
    if disabled()
        || matches!(
            op,
            "mcp"
                | "acp"
                | "services"
                | "api"
                | "ask"
                | "example"
                | "docs"
                | "--version"
                | "-V"
                | "fault-peer"
        )
        || (!io::stderr().is_terminal() && op != "ui")
    {
        return;
    }
    let Ok(folder) = dir() else { return };
    let preference = mode(&folder);
    if preference == "off" {
        return;
    }
    let cached = read(&folder);
    if let Some(version) = &cached.latest
        && number(version).is_ok_and(|v| v > number(VERSION).unwrap())
    {
        if cached.installed {
            eprintln!("AntiGem {version} installed. Restart to use it.")
        } else {
            eprintln!("AntiGem {version} available. Run antigem-mock update.")
        }
    }
    if !needs_check(&cached, preference == "on") {
        return;
    }
    if let Ok(exe) = env::current_exe() {
        let mut command = Command::new(exe);
        command
            .arg("__update-background")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        if let Ok(mut child) = command.spawn() {
            let _ = std::thread::Builder::new().spawn(move || {
                let _ = child.wait();
            });
        }
    }
}
pub fn command(args: &[String]) -> Result<()> {
    let state = match args {
        [] => refresh(true, false)?,
        [one] if one == "status" => status(),
        [one] if one == "check" => refresh(false, false)?,
        [one] if one == "--help" => {
            println!("{HELP}");
            return Ok(());
        }
        [action, value] if action == "auto" => {
            set_mode(value)?;
            status()
        }
        _ => return Err(Diagnostic("invalid_update_option")),
    };
    println!("{state}");
    Ok(())
}
pub fn background() -> Result<()> {
    let folder = dir()?;
    refresh(mode(&folder) == "on", true).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Value {
        let name = "antigem-mock-x86_64-pc-windows-msvc.exe";
        json!({"tag_name":"v1.10.0","draft":false,"prerelease":false,"assets":[{
            "name":name, "state":"uploaded","size":3,
            "digest":format!("sha256:{:x}",Sha256::digest(b"abc")),
            "browser_download_url":format!("{REPO}/v1.10.0/{name}")
        }]})
    }
    #[test]
    fn only_new_stable_matching_assets() {
        const WIN: &str = "x86_64-pc-windows-msvc";
        let doc = release();
        let asset = select(&doc, WIN, "1.9.12").unwrap().unwrap();
        assert_eq!(asset.version, "1.10.0");
        assert!(select(&doc, WIN, "1.10.0").unwrap().is_none());
        assert!(select(&doc, WIN, "2.0.0").unwrap().is_none());
        for version in [
            "1.0",
            "1.02.0",
            "v1.0.0",
            "1.0.0-beta",
            "1.0.0.0",
            "4294967296.0.0",
        ] {
            assert!(number(version).is_err());
        }
        assert!(select(&doc, "aarch64-linux-android", "0.1.0").is_err());
        for (key, bad) in [
            ("digest", json!(null)),
            ("state", json!("new")),
            ("size", json!(LIMIT + 1)),
            ("size", json!(0)),
            ("browser_download_url", json!("https://example.org/bad")),
        ] {
            let mut edited = release();
            edited["assets"][0][key] = bad;
            assert!(select(&edited, WIN, "0.1.0").is_err());
        }
        for key in ["prerelease", "draft"] {
            let mut edited = release();
            edited[key] = true.into();
            assert!(select(&edited, WIN, "0.1.0").is_err());
        }
        let mut edited = release();
        edited["assets"]
            .as_array_mut()
            .unwrap()
            .push(doc["assets"][0].clone());
        assert!(select(&edited, WIN, "0.1.0").is_err());
    }

    #[test]
    fn stream_integrity_and_redirects() {
        let asset = select(&release(), "x86_64-pc-windows-msvc", "1.0.0")
            .unwrap()
            .unwrap();
        let mut out = Vec::new();
        verify(&b"abc"[..], &mut out, &asset).unwrap();
        assert_eq!(out, b"abc");
        for invalid in ["", "ab", "abcd", "abd"] {
            assert!(verify(invalid.as_bytes(), io::sink(), &asset).is_err());
        }
        assert!(redirect(
            "https://release-assets.githubusercontent.com/example?sig=a"
        ));
        for url in [
            "http://objects.githubusercontent.com/x",
            "https://objects.githubusercontent.com.example/x",
            "https://release-assets.githubusercontent.com@other.invalid/",
            "https://github.com/test",
        ] {
            assert!(!redirect(url));
        }
    }

    #[test]
    fn cache_policy() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("private");
        store(&root, "mode", b"notify").unwrap();
        assert_eq!(mode(&root), "notify");
        store(&root, "mode", b"nonsense").unwrap();
        assert_eq!(mode(&root), "off");
        let mut c = Cache {
            checked: now(),
            latest: Some("2.0.0".into()),
            ..Default::default()
        };
        assert!(!needs_check(&c, false));
        assert!(needs_check(&c, true));
        c.error = Some("github_unavailable".into());
        assert!(!needs_check(&c, true));
        c.checked -= 3601;
        assert!(needs_check(&c, true));
        c.checked = now() + 3600;
        assert!(needs_check(&c, false));
    }

    #[cfg(unix)]
    #[test]
    fn disposable_executable() {
        let this = env::current_exe().unwrap();
        if this.file_name().unwrap() == "antigem-update-test-copy" {
            let sibling = this.with_file_name("verified-data");
            let original_name = cache_name().to_owned();
            assert_eq!(fs::read(&sibling).unwrap(), b"replacement");
            replace(&sibling).unwrap();
            assert_eq!(cache_name(), original_name);
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let copy = tmp.path().join("antigem-update-test-copy");
        fs::copy(&this, &copy).unwrap();
        fs::write(tmp.path().join("verified-data"), b"replacement").unwrap();
        assert!(
            Command::new(&copy)
                .args(["--exact", "updates::tests::disposable_executable"])
                .output()
                .unwrap()
                .status
                .success()
        );
        assert_eq!(fs::read(copy).unwrap(), b"replacement");
    }
}
