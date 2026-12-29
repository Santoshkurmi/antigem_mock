//! One ephemeral, loopback-only provider. No endpoint override or inherited proxy.
use super::*;
use crate::server::{self as host, auth::Channel};
use host::{Config, State, clock::Clock};
use http_body_util::Full;
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    client::conn::http1,
};
use hyper_util::rt::TokioIo;
use std::sync::Mutex;
use tokio::net::{TcpListener, TcpStream};

const NETWORK: Diagnostic = Diagnostic("driver_connection");

pub struct Peer {
    pub state: Arc<State>,
    pub actor_keys: BTreeMap<String, (String, u64)>,
    listener: TcpListener,
}
impl Peer {
    pub async fn open(scenario: Scenario, progress: &Snapshot) -> Result<Self> {
        let registry = host::catalog::Registry::from_bytes(
            if scenario.driver.as_ref().unwrap().model == "long-text" {
                include_bytes!("../../../../../fixtures/large-catalog.json")
            } else {
                include_bytes!("../../../../../fixtures/catalog.json")
            },
        )?;
        let actors = scenario.driver.as_ref().unwrap().actors.clone();
        let (state, _) = host::initialize(
            &Config::default(),
            "driver".into(),
            host::scenario::Active::new(Some(scenario)),
            registry,
            Clock::simulated(progress.time_ms),
        )?;
        let mut state = Arc::try_unwrap(state).map_err(|_| NETWORK)?;
        state.observed = Some(Mutex::default());
        let mut actor_keys = BTreeMap::new();
        for who in actors {
            let pair = state.keys.lock().unwrap().issue(
                host::Options {
                    scopes: None,
                    ttl_seconds: 86400,
                    label: Some(who.clone()),
                    provider: None,
                    models: None,
                    pin_catalog: false,
                },
                None,
            )?;
            if let Some(cursor) = progress.actors.get(&who) {
                state.scenario.lock().unwrap().restore_position(
                    pair.1,
                    &who,
                    cursor.position.clone(),
                );
                if let Some(id) = &cursor.memory.previous_id
                    && !state
                        .responses
                        .lock()
                        .unwrap()
                        .restore(pair.1, id, &cursor.reference)
                {
                    return Err(Diagnostic("missing_reference"));
                }
            }
            actor_keys.insert(who, pair);
        }
        Ok(Self {
            state: Arc::new(state),
            actor_keys,
            listener: host::bind(0).await?,
        })
    }
    pub async fn send(
        &self,
        actor: &str,
        turn: u64,
        body: &Value,
        reference: bool,
    ) -> Result<Response<Incoming>> {
        let addr = self.listener.local_addr().map_err(|_| NETWORK)?;
        let socket = TcpStream::connect(addr).await.map_err(|_| NETWORK)?;
        let own = socket.local_addr().map_err(|_| NETWORK)?;
        let (incoming, from) = self.listener.accept().await.map_err(|_| NETWORK)?;
        if !addr.ip().is_loopback() || from != own {
            return Err(NETWORK);
        }
        tokio::spawn(host::connection(
            incoming,
            self.state.clone(),
            Channel::Data,
            addr.to_string(),
        ));
        let (mut sender, conn) = http1::handshake(TokioIo::new(socket))
            .await
            .map_err(|_| NETWORK)?;
        tokio::spawn(conn);
        let route = if reference {
            "/openai/v1/responses"
        } else {
            "/openai/v1/chat/completions"
        };
        let bytes = body.to_string();
        if bytes.len() > mock_core::MAX_INPUT {
            return Err(Diagnostic("history_bytes"));
        }
        let req = Request::post(route)
            .header("host", addr.to_string())
            .header(
                "authorization",
                format!("Bearer {}", self.actor_keys.get(actor).ok_or(NETWORK)?.0),
            )
            .header("content-type", "application/json")
            .header("x-mock-actor", actor)
            .header("x-mock-event", turn)
            .header("x-mock-operation", format!("turn-{turn}"))
            .body(Full::new(Bytes::from(bytes)))
            .map_err(|_| NETWORK)?;
        sender.send_request(req).await.map_err(|_| NETWORK)
    }
}
