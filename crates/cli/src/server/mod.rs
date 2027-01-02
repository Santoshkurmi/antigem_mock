mod agents;
pub use agents::stdio as acp_stdio;
mod auth;
mod catalog;
mod chat;
mod client;
mod clock;
mod cloud;
mod custom;
pub use custom::services;
mod discovery;
pub mod drive;
mod editor;
mod faults;
mod gemini;
mod graph;
mod inspect;
mod large;
mod ledger;
mod live;
mod local;
mod manual;
mod mcp;
mod media;
pub use mcp::stdio;
mod messages;
mod native;
mod oauth;
mod output;
mod presets;
mod private;
mod profiles;
mod projects;
#[cfg(feature = "realtime")]
mod realtime;
mod reasoning;
mod recordings;
mod responses;
mod retrieval;
mod routes;
mod runner;
mod scenario;
mod sessions;
mod streams;
#[cfg(feature = "studio")]
mod studio;
mod team;
mod toolbox;
mod tools;
mod transport;

use auth::{Channel, Keys, Options, random_id};
use hyper::{server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use mock_core::{Diagnostic, Result};
use serde_json::json;
use std::{
    net::Ipv4Addr,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpListener, sync::Notify, task::JoinSet, time::timeout};

pub const HELP: &str = "antigem-mock serve [--services [--scripts] [--service-actions PRIVATE.json] [--client-peer PORT [--client-peer-capture]] [--client-targets PRIVATE.json [--allow-development]] [--service-root DIRECTORY [--service-project SLOT]] [--service-git DIRECTORY [--git-folder NAME] [--github-broker PRIVATE.json]] [--service-storage persistent|memory|seeded|readonly]] [--host 127.0.0.1|0.0.0.0] [--require-key] [--ready NEW_FILE] [--port N] [--control-port N] [--credentials NEW_FILE] [--allow-query-key] [--catalog SNAPSHOT.json] [--scenario RULES] [--faults POLICY] [--state PRIVATE_DB] [--ledger PRIVATE_DB] [--team PRIVATE_DB] [--no-stream] [--response-ttl SECONDS] [--connection-timeout SECONDS] [--gemini-api v1|v1beta|both]";

#[derive(Default)]
struct Config {
    desktop: bool,
    services: bool,
    scripts: bool,
    service_actions: Option<PathBuf>,
    service_project: Option<String>,
    client_peer: Option<u16>,
    peer_capture: bool,
    client_targets: Option<PathBuf>,
    development: bool,
    service_storage: Option<String>,
    service_root: Option<PathBuf>,
    git_root: Option<PathBuf>,
    git_folder: Option<String>,
    git_broker: Option<PathBuf>,
    local_studio: bool,
    lan: bool,
    ready: Option<PathBuf>,
    doc_resources: bool,
    port: u16,
    control_port: u16,
    credentials: Option<PathBuf>,
    catalog: Option<PathBuf>,
    scenario: Option<String>,
    faults: Option<String>,
    state: Option<PathBuf>,
    ledger: Option<PathBuf>,
    team: Option<PathBuf>,
    response_ttl: Option<u32>,
    connection_timeout: Option<u64>,
    gemini_api: Option<gemini::Api>,
    allow_query: bool,
    no_stream: bool,
}
impl Config {
    fn parse(args: &[String]) -> Result<Self> {
        let mut config = Self {
            local_studio: cfg!(feature = "studio"),
            ..Default::default()
        };
        let mut fields = std::collections::BTreeSet::new();
        let mut iter = args.iter();
        let bad = Diagnostic("invalid_serve_option");
        while let Some(key) = iter.next() {
            if !fields.insert(key) {
                return Err(bad);
            }
            match key.as_str() {
                "--client-targets" => config.client_targets = Some(iter.next().ok_or(bad)?.into()),
                "--allow-development" => config.development = true,
                "--client-peer-capture" => config.peer_capture = true,
                "--client-peer" => {
                    config.client_peer = Some(
                        iter.next()
                            .ok_or(bad)?
                            .parse()
                            .ok()
                            .filter(|port| *port != 0)
                            .ok_or(bad)?,
                    )
                }
                "--service-project" => {
                    config.service_project = Some(iter.next().ok_or(bad)?.clone())
                }
                "--service-storage" => {
                    config.service_storage = Some(
                        iter.next()
                            .filter(|s| {
                                matches!(
                                    s.as_str(),
                                    "persistent" | "memory" | "seeded" | "readonly"
                                )
                            })
                            .ok_or(bad)?
                            .clone(),
                    )
                }
                "--service-git" => config.git_root = Some(iter.next().ok_or(bad)?.into()),
                "--github-broker" => config.git_broker = Some(iter.next().ok_or(bad)?.into()),
                "--git-folder" => config.git_folder = Some(iter.next().ok_or(bad)?.clone()),
                "--service-root" => config.service_root = Some(iter.next().ok_or(bad)?.into()),
                "--services" => config.services = true,
                "--scripts" => config.scripts = true,
                "--service-actions" => {
                    config.service_actions = Some(iter.next().ok_or(bad)?.into())
                }
                "--require-key" => config.local_studio = false,
                "--ready" => config.ready = Some(iter.next().ok_or(bad)?.into()),
                "--host" => {
                    config.lan = match iter.next().map(String::as_str) {
                        Some("127.0.0.1") => false,
                        Some("0.0.0.0") => true,
                        _ => return Err(bad),
                    }
                }
                "--port" => config.port = iter.next().ok_or(bad)?.parse().map_err(|_| bad)?,
                "--control-port" => {
                    config.control_port = iter.next().ok_or(bad)?.parse().map_err(|_| bad)?
                }
                "--faults" => config.faults = Some(iter.next().ok_or(bad)?.clone()),
                "--team" => config.team = Some(iter.next().ok_or(bad)?.into()),
                "--ledger" => config.ledger = Some(iter.next().ok_or(bad)?.into()),
                "--state" => config.state = Some(iter.next().ok_or(bad)?.into()),
                "--scenario" => config.scenario = Some(iter.next().ok_or(bad)?.clone()),
                "--catalog" => config.catalog = Some(iter.next().ok_or(bad)?.into()),
                "--credentials" => config.credentials = Some(iter.next().ok_or(bad)?.into()),
                "--gemini-api" => {
                    config.gemini_api = Some(match iter.next().map(String::as_str) {
                        Some("v1") => gemini::Api::Stable,
                        Some("v1beta") => gemini::Api::Beta,
                        Some("both") => gemini::Api::Both,
                        _ => return Err(bad),
                    })
                }
                "--connection-timeout" => {
                    let n = iter.next().ok_or(bad)?.parse().map_err(|_| bad)?;
                    if !(1..=3600).contains(&n) {
                        return Err(bad);
                    }
                    config.connection_timeout = Some(n)
                }
                "--response-ttl" => {
                    let n = iter.next().ok_or(bad)?.parse().map_err(|_| bad)?;
                    if n > 86400 {
                        return Err(bad);
                    }
                    config.response_ttl = Some(n)
                }
                "--no-stream" => config.no_stream = true,
                "--allow-query-key" => config.allow_query = true,
                _ => return Err(bad),
            }
        }
        if config.scripts && (!config.services || !services::scripts::AVAILABLE) {
            return Err(Diagnostic("script_disabled"));
        }
        if config.service_actions.is_some() && !config.services {
            return Err(bad);
        }
        if config.scripts || config.service_actions.is_some() {
            config.local_studio = false;
        }
        if (config.peer_capture && config.client_peer.is_none())
            || (config.development
                && (!cfg!(feature = "development") || config.client_targets.is_none()))
            || (config.client_targets.is_some()
                && (!config.services || config.client_peer.is_some()))
            || (config.services && (config.lan || config.allow_query))
            || ((config.service_root.is_some()
                || config.service_storage.is_some()
                || config.client_peer.is_some())
                && !config.services)
            || (config.git_root.is_some() && !config.services)
            || ((config.git_folder.is_some() || config.git_broker.is_some())
                && config.git_root.is_none())
            || (config.service_project.is_some() && config.service_root.is_none())
        {
            return Err(bad);
        }
        if config.service_root.is_some()
            || config.git_root.is_some()
            || config.client_peer.is_some()
            || config.client_targets.is_some()
        {
            config.local_studio = false;
        }
        Ok(config)
    }
}

#[derive(Default)]
struct Metrics {
    active: AtomicU64,
    accepted: AtomicU64,
    denied: AtomicU64,
    timed_out: AtomicU64,
    offered: Arc<AtomicU64>,
    written: Arc<AtomicU64>,
}
struct State {
    #[cfg(feature = "studio")]
    studio: studio::Access,
    doc_resources: bool,
    runner: Mutex<runner::Desk>,
    services: Option<Mutex<services::Registry>>,
    service_ops: services::operators::Desk,
    client: Arc<client::Lab>,
    targets: client::targets::Host,
    service_root: Option<Arc<services::files::Folder>>,
    service_git: Option<Arc<services::git::Host>>,
    custom: Mutex<custom::Registry>,
    #[cfg(feature = "realtime")]
    realtime: Mutex<realtime::Hub>,
    media: Mutex<media::Hub>,
    retrieval: Mutex<retrieval::Service>,
    local: Arc<Mutex<local::Hub>>,
    cloud: Mutex<cloud::Hub>,
    presets: Mutex<presets::Registry>,
    agents: Mutex<agents::Lab>,
    team: team::Hub,
    mcp: Mutex<mcp::Hub>,
    projects: Mutex<mock_core::project::Projects>,
    recordings: Arc<Mutex<recordings::Staging>>,
    graph: Mutex<graph::Workspace>,
    editors: Arc<tokio::sync::Semaphore>,
    manual: Arc<Mutex<manual::Desk>>,
    stage: Option<manual::Stage>,
    live: Arc<Mutex<live::Live>>,
    endpoint: std::sync::OnceLock<String>,
    lan: bool,
    faults: Mutex<faults::Lab>,
    ledger: Arc<Mutex<ledger::Ledger>>,
    oauth: Mutex<oauth::Issuer>,
    observed: Option<Mutex<Vec<String>>>,
    clock: clock::Clock,
    id: String,
    keys: Arc<Mutex<Keys>>,
    registry: Mutex<catalog::Registry>,
    reasoning: Arc<Mutex<reasoning::Handles>>,
    tools: Arc<Mutex<tools::Book>>,
    toolbox: Arc<Mutex<mock_core::toolbox::Registry>>,
    inspector: Arc<Mutex<inspect::Inspector>>,
    generators: Mutex<large::Active>,
    scenario: Mutex<scenario::Active>,
    sessions: Arc<Mutex<sessions::Ledger>>,
    responses: Arc<Mutex<responses::Archive>>,
    google: Arc<Mutex<gemini::Memory>>,
    google_api: gemini::Api,
    pages: Mutex<discovery::Pages>,
    metrics: Metrics,
    allow_query: bool,
    no_stream: bool,
    stopping: AtomicBool,
    stop: Notify,
    connection_timeout: u64,
}
impl State {
    fn shutdown(&self) {
        self.stopping.store(true, Ordering::Release);
        self.stop.notify_one();
    }
}

pub fn run(args: &[String]) -> Result<()> {
    if args == ["--help"] {
        println!("{HELP}");
        return Ok(());
    }
    launch(Config::parse(args)?, None)
}

/// A packaged first run needs no checkout or pre-existing scenario file.
#[cfg(all(feature = "studio", feature = "yaml"))]
pub fn ui(args: &[String]) -> Result<()> {
    if args == ["--help"] {
        println!(
            "antigem-mock ui [--services] [--host 127.0.0.1|0.0.0.0] [--require-key] [--ready NEW_FILE] [serve options]\nStart the chat demo with ui or open API Studio and network examples with ui --services.\nFor a phone on trusted Wi-Fi, use --host 0.0.0.0 --port 8080. Studio stays on this computer."
        );
        return Ok(());
    }
    let mut config = Config::parse(args)?;
    config.desktop = true;
    let demo = if config.scenario.is_none() {
        Some(mock_core::rules::Scenario::load(
            include_bytes!("../../../../examples/preview.yaml"),
            mock_core::Format::Yaml,
        )?)
    } else {
        None
    };
    launch(config, demo)
}
/// Start a temporary, numeric loopback service from a verified logical pack.
/// Normal server readiness, private credential handoff and shutdown apply.
pub fn serve_pack(pack: mock_core::pack::Pack) -> Result<()> {
    launch(
        Config::default(),
        Some(mock_core::rules::Scenario::compile(pack.rules()?.clone())?),
    )
}
fn launch(config: Config, packed: Option<mock_core::rules::Scenario>) -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Diagnostic("runtime_unavailable"))?
        .block_on(serve(config, packed))
}

async fn bind(port: u16) -> Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|_| Diagnostic("bind_failed"))
}

fn initialize(
    config: &Config,
    id: String,
    scenario: scenario::Active,
    registry: catalog::Registry,
    clock: clock::Clock,
) -> Result<(Arc<State>, serde_json::Value)> {
    let owner_key = random_id("mock-owner-")?;
    let mut keys = Keys::new(owner_key.clone(), clock.clone());
    let (test_key, key_id) = keys.issue(
        Options {
            scopes: config.services.then(|| [auth::Scope::Service].into()),
            ttl_seconds: 86400,
            provider: None,
            label: Some("default".into()),
            models: None,
            pin_catalog: false,
        },
        None,
    )?;
    let secrets = json!({"owner":owner_key,"test":test_key,"id":key_id,"instance":id});
    let service_root = config
        .service_root
        .as_deref()
        .map(services::files::Folder::open)
        .transpose()?
        .map(Arc::new);
    let services = if config.services {
        let mut book = services::Registry::default();
        book.scripts.enabled = config.scripts;
        book.start(
            config.service_root.as_deref(),
            service_root.as_deref(),
            config.service_project.as_deref(),
            config.service_storage.as_deref().unwrap_or("persistent"),
        )?;
        if let Some(path) = &config.service_actions {
            book.load_actions(path)?;
        }
        Some(Mutex::new(book))
    } else {
        None
    };
    let state = Arc::new(State {
        #[cfg(feature = "studio")]
        studio: studio::Access::new(config.local_studio)?,
        doc_resources: config.doc_resources,
        runner: Mutex::default(),
        services,
        service_git: config
            .git_root
            .as_deref()
            .map(|path| {
                services::git::Host::open(
                    path,
                    config.git_folder.clone(),
                    config.git_broker.as_deref(),
                )
            })
            .transpose()?
            .map(Arc::new),
        service_ops: Default::default(),
        client: Arc::new(client::Lab::new(config.client_peer, config.peer_capture)),
        targets: client::targets::Host::load(config.client_targets.as_deref(), config.development)?,
        service_root,
        custom: Mutex::default(),
        #[cfg(feature = "realtime")]
        realtime: Mutex::default(),
        media: Mutex::new(media::Hub::for_instance(&id)),
        retrieval: Mutex::default(),
        local: Arc::default(),
        cloud: Mutex::default(),
        presets: Mutex::default(),
        agents: Mutex::default(),
        faults: Mutex::new(faults::Lab::open(config.faults.as_deref())?),
        observed: None,
        graph: Mutex::default(),
        team: team::Hub::open(config.team.as_deref())?,
        mcp: Mutex::default(),
        projects: Mutex::default(),
        recordings: Arc::default(),
        editors: Arc::new(tokio::sync::Semaphore::new(2)),
        manual: Arc::default(),
        stage: None,
        live: Arc::default(),
        endpoint: Default::default(),
        lan: config.lan,
        oauth: Mutex::default(),
        ledger: Arc::new(Mutex::new(ledger::Ledger::open(config.ledger.as_deref())?)),
        clock,
        id: id.clone(),
        keys: Arc::new(Mutex::new(keys)),
        registry: Mutex::new(registry),
        reasoning: Arc::default(),
        tools: Arc::default(),
        toolbox: Arc::default(),
        inspector: Arc::default(),
        generators: Mutex::default(),
        scenario: Mutex::new(scenario),
        sessions: Arc::new(Mutex::new(sessions::Ledger::open(config.state.as_deref())?)),
        google: Arc::new(Mutex::new(gemini::Memory::new(
            config.response_ttl.unwrap_or(900),
        ))),
        google_api: config.gemini_api.unwrap_or(gemini::Api::Both),
        responses: Arc::new(Mutex::new(responses::Archive::new(
            config.response_ttl.unwrap_or(900),
        ))),
        pages: Mutex::default(),
        metrics: Metrics::default(),
        allow_query: config.allow_query,
        no_stream: config.no_stream,
        stopping: AtomicBool::new(false),
        stop: Notify::new(),
        connection_timeout: config.connection_timeout.unwrap_or(60),
    });
    Ok((state, secrets))
}

async fn serve(mut config: Config, packed: Option<mock_core::rules::Scenario>) -> Result<()> {
    use std::io::Write;
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|_| Diagnostic("signal_unavailable"))?;
    #[cfg(unix)]
    let term = terminate.recv();
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    let scenario = scenario::Active::new(
        config
            .scenario
            .as_deref()
            .map(crate::load_scenario)
            .transpose()?
            .or(packed),
    );
    let registry = catalog::Registry::load(config.catalog.as_deref())?;
    let addr = if config.lan {
        Ipv4Addr::UNSPECIFIED
    } else {
        Ipv4Addr::LOCALHOST
    };
    let data = TcpListener::bind((addr, config.port))
        .await
        .map_err(|_| Diagnostic("bind_failed"))?;
    let owner = bind(config.control_port).await?;
    // A wildcard is a listen address, never a usable destination for local tools.
    let port = data
        .local_addr()
        .map_err(|_| Diagnostic("bind_failed"))?
        .port();
    if let Some(peer) = config.client_peer
        && (peer == port
            || peer
                == owner
                    .local_addr()
                    .map_err(|_| Diagnostic("bind_failed"))?
                    .port())
    {
        return Err(Diagnostic("invalid_client_peer"));
    }
    let data_host = format!("127.0.0.1:{port}");
    let owner_host = owner
        .local_addr()
        .map_err(|_| Diagnostic("bind_failed"))?
        .to_string();
    let id = random_id("instance-")?;
    if config.desktop && config.credentials.is_none() {
        let dir = crate::local_session::prepare()?;
        config.credentials = Some(dir.join(format!("{id}.json")));
        if config.ready.is_none() {
            config.ready = Some(dir.join(format!("{id}.ready.json")));
        }
    }
    let path = config
        .credentials
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join(format!("antigem-{id}.json")));
    let (state, secrets) = initialize(
        &config,
        id.clone(),
        scenario,
        registry,
        clock::Clock::default(),
    )?;
    state.targets.check(
        port,
        owner
            .local_addr()
            .map_err(|_| Diagnostic("bind_failed"))?
            .port(),
        config.client_peer,
    )?;
    if let Some(book) = &state.services {
        book.lock().unwrap().actions.check_ports(
            port,
            owner
                .local_addr()
                .map_err(|_| Diagnostic("bind_failed"))?
                .port(),
        )?
    }
    let _ = state.endpoint.set(format!("http://{data_host}"));
    let _file = private::Handoff::create(&path, secrets.to_string().as_bytes())?;
    let ready = json!({"ready":true,"instance":id,"credentials":path,
        "data":format!("http://{data_host}"),"control":format!("http://{owner_host}"),
        "allow_query_key":config.allow_query});
    let _ready_file = config
        .ready
        .as_ref()
        .map(|path| private::Handoff::create(path, ready.to_string().as_bytes()))
        .transpose()?;
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        #[cfg(feature = "studio")]
        {
            eprintln!("Studio   http://{owner_host}");
            if !config.local_studio {
                eprintln!("Choose credential file   {}", path.display());
            } else {
                eprintln!("Open Studio in your browser. Use --require-key on shared machines.");
            }
        }
        if config.lan {
            eprintln!("Phone    http://<PC-Wi-Fi-IPv4>:{port}/openai/v1");
            eprintln!(
                "Provider listening on 0.0.0.0:{port} over HTTP. Use only on trusted private networks with test keys."
            );
        }
        eprintln!("Data     http://{data_host}\nPress Ctrl+C to stop.");
    }
    {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{ready}")
            .and_then(|_| out.flush())
            .map_err(|_| Diagnostic("output_io"))?;
    }
    let mut data_jobs = JoinSet::new();
    let mut owner_jobs = JoinSet::new();
    let mut failure = None;
    let mut housekeeping = tokio::time::interval(Duration::from_secs(1));
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt, term);
    loop {
        tokio::select! {
            biased;
            _=state.stop.notified()=>break,
            _=&mut interrupt=>break,
            _=&mut term=>break,
            _=housekeeping.tick()=>{
                state.inspector.lock().unwrap().prune();
                state.service_ops.sweep_clients();
                state.client.sweep();
                state.targets.sweep();
                state.keys.lock().unwrap().expire();
                {
                    let keys=state.keys.lock().unwrap();
                    state.retrieval.lock().unwrap().retain(|id|keys.is_live(id));
                    if let Some(services)=&state.services {services.lock().unwrap().sweep(state.clock.now(),|id|keys.is_live(id));}
                    state.media.lock().unwrap().sweep(state.clock.now(),|id|keys.is_live(id));
                    #[cfg(feature="realtime")]
                    state.realtime.lock().unwrap().retire(state.clock.now(),|id|keys.is_live(id));
                    state.local.lock().unwrap().retain(|id|keys.is_live(id));
                    state.ledger.lock().unwrap().retain(|id|keys.is_live(id));
                    state.faults.lock().unwrap().retain(|id|keys.is_live(id));
                }
                state.responses.lock().unwrap().remove_expired();
                state.google.lock().unwrap().expire();
                state.reasoning.lock().unwrap().expire();
                state.tools.lock().unwrap().expire();
                toolbox::settle(&state);
                state.mcp.lock().unwrap().expire();
                state.sessions.lock().unwrap().expire();
                state.recordings.lock().unwrap().expire();
            },
            Some(r)=owner_jobs.join_next(),if !owner_jobs.is_empty()=>if r.is_err(){failure=Some("handler_failed");break},
            Some(r)=data_jobs.join_next(),if !data_jobs.is_empty()=>if r.is_err(){failure=Some("handler_failed");break},
            result=owner.accept(),if owner_jobs.len()<4=>{
                let Ok((socket,peer))=result else{failure=Some("accept_failed");break};
                if peer.ip().is_loopback(){owner_jobs.spawn(connection(socket,state.clone(),Channel::Owner,owner_host.clone()));}
            }
            result=data.accept(),if data_jobs.len()<32=>{
                let Ok((socket,peer))=result else{failure=Some("accept_failed");break};
                let std::net::IpAddr::V4(ip) = peer.ip() else {continue};
                if ip.is_loopback() || (config.lan && (ip.is_private() || ip.is_link_local())) {
                    // Check Host against the address this peer actually dialled.
                    let Ok(destination) = socket.local_addr() else {continue};
                    data_jobs.spawn(connection(socket,state.clone(),Channel::Data,destination.to_string()));
                }
            }
        }
    }
    drop((data, owner));
    state.stopping.store(true, Ordering::Release);
    let drain = async {
        while let Some(r) = owner_jobs.join_next().await {
            if r.is_err() {
                failure = Some("handler_failed")
            }
        }
        while let Some(r) = data_jobs.join_next().await {
            if r.is_err() {
                failure = Some("handler_failed")
            }
        }
    };
    if timeout(Duration::from_secs(1), drain).await.is_err() {
        data_jobs.shutdown().await;
        owner_jobs.shutdown().await;
    }
    failure.map_or(Ok(()), |code| Err(Diagnostic(code)))
}

async fn connection(
    socket: tokio::net::TcpStream,
    state: Arc<State>,
    channel: Channel,
    host: String,
) {
    struct Count<'a>(&'a AtomicU64);
    impl Drop for Count<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _guard = if channel == Channel::Data {
        state.metrics.active.fetch_add(1, Ordering::Relaxed);
        Some(Count(&state.metrics.active))
    } else {
        None
    };
    let cancel = Arc::new(Notify::new());
    let writes = state.observed.is_none().then(transport::Writes::new);
    let flush = transport::Flush::default();
    let service = service_fn(|mut req: hyper::Request<hyper::body::Incoming>| {
        req.extensions_mut().insert(cancel.clone());
        req.extensions_mut().insert(flush.clone());
        if let Some(w) = &writes {
            req.extensions_mut().insert(w.clone());
        }
        let response = routes::dispatch(req, state.clone(), channel, host.clone());
        async move {
            let mut reply = response.await?;
            // Disabling keep-alive on the whole connection would overwrite
            // the RFC 6455 Connection header. Keep ordinary HTTP single-use.
            if reply.status() != hyper::StatusCode::SWITCHING_PROTOCOLS {
                reply.headers_mut().insert(
                    hyper::header::CONNECTION,
                    hyper::header::HeaderValue::from_static("close"),
                );
            }
            Ok::<_, std::io::Error>(reply)
        }
    });
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .max_headers(64)
        .max_buf_size(16384)
        .header_read_timeout(Duration::from_secs(4))
        .keep_alive(cfg!(feature = "realtime"));
    // Keep the peer's receive window visible to the producer. The kernel may
    // adjust this request, so verify pressure with an independent slow peer.
    if channel == Channel::Data
        && socket2::SockRef::from(&socket)
            .set_send_buffer_size(131072)
            .is_err()
    {
        return;
    }
    if socket.set_nodelay(true).is_err() {
        return;
    }
    let wall = if channel == Channel::Data {
        state.connection_timeout
    } else {
        60
    };
    let measured = transport::Meter {
        flush: flush.clone(),
        writes: writes.clone(),
        socket,
        accepted: if channel == Channel::Data {
            Some(state.metrics.written.clone())
        } else {
            None
        },
    };
    let conn = builder.serve_connection(TokioIo::new(measured), service);
    #[cfg(feature = "realtime")]
    let conn = conn.with_upgrades();
    tokio::select! {
        _=cancel.notified()=>{},
        result=timeout(Duration::from_secs(wall),conn)=>{
            if result.is_err(){state.metrics.timed_out.fetch_add(1,Ordering::Relaxed);}
        }
    }
    if let Some(w) = writes {
        w.finish(&state)
    }
}
