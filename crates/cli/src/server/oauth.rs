//! Local, opt-in synthetic OAuth profiles. The only authority that can
//! create a client or decide a device request is the existing owner listener.
use super::{
    State,
    auth::{self, Provider, Scope, random_id},
    routes::{Reply, error, json_reply},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const DEVICE: &str = "urn:ietf:params:oauth:grant-type:device_code";
#[derive(Deserialize, Serialize, PartialEq, Eq, Copy, Clone)]
#[serde(rename_all = "snake_case")]
enum Flow {
    ClientCredentials,
    DeviceCode,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Register {
        identity: String,
        provider: Provider,
        flow: Flow,
        scopes: BTreeSet<Scope>,
        ttl_seconds: u32,
        account: Option<String>,
    },
    Approve {
        user_code: String,
    },
    Deny {
        user_code: String,
    },
    Remove {
        client_id: String,
    },
}
struct Device {
    code: String,
    user: String,
    approved: Option<bool>,
    end: u64,
    next: u64,
    interval: u64,
    scopes: BTreeSet<Scope>,
}
struct Refresh {
    token: String,
    until: u64,
    scopes: BTreeSet<Scope>,
}
struct Client {
    identity: String,
    secret: Option<String>,
    flow: Flow,
    ttl: u32,
    provider: Provider,
    scopes: BTreeSet<Scope>,
    account: Option<String>,
    device: Option<Device>,
    refresh: Option<Refresh>,
    used: VecDeque<String>,
    access: Option<u64>,
}
#[derive(Default)]
pub struct Issuer {
    clients: BTreeMap<String, Client>,
}

fn fail(msg: &str) -> Reply {
    json_reply(400, json!({"error":msg}))
}
fn redirect_forbidden() -> Reply {
    fail("invalid_request")
}
fn scopes(input: &BTreeMap<String, String>, allowed: &BTreeSet<Scope>) -> Option<BTreeSet<Scope>> {
    let Some(text) = input.get("scope") else {
        return Some(allowed.clone());
    };
    let selected = text
        .split(' ')
        .map(|part| serde_json::from_value(json!(part)).ok())
        .collect::<Option<BTreeSet<Scope>>>()?;
    if selected.is_empty() || !selected.is_subset(allowed) {
        return None;
    }
    Some(selected)
}
fn scope_list(all: &BTreeSet<Scope>) -> String {
    all.iter()
        .map(|v| {
            serde_json::to_value(v)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
impl Client {
    fn invalidate(&mut self, state: &State) {
        if let Some(id) = self.access.take() {
            state.keys.lock().unwrap().revoke(id);
        }
        self.refresh = None;
    }
    fn grant(&mut self, s: &State, scopes: BTreeSet<Scope>, now: u64) -> Reply {
        let opts = auth::Options {
            label: Some(self.identity.clone()),
            models: None,
            scopes: Some(scopes.clone()),
            pin_catalog: false,
            provider: Some(self.provider),
            ttl_seconds: self.ttl,
        };
        let new_refresh = if self.flow == Flow::DeviceCode {
            let Ok(secret) = random_id("mock-test-refresh-") else {
                return fail("server_error");
            };
            Some(secret)
        } else {
            None
        };
        let issued = s.keys.lock().unwrap().issue(opts, None);
        let Ok((access, id)) = issued else {
            return fail("temporarily_unavailable");
        };
        if let Some(account) = &self.account
            && s.ledger.lock().unwrap().attach(id, account).is_err()
        {
            s.keys.lock().unwrap().revoke(id);
            return fail("invalid_grant");
        }
        let ttl = u64::from(self.ttl);
        s.keys
            .lock()
            .unwrap()
            .set_virtual_expiry(&access, now + ttl * 1000);
        if let Some(old) = self.refresh.take() {
            if self.used.len() >= 16 {
                self.used.pop_front();
            }
            self.used.push_back(old.token);
        }
        self.invalidate(s);
        self.access = Some(id);
        let mut result = json!({"access_token":access,"token_type":"Bearer","expires_in":ttl,"scope":scope_list(&scopes)});
        if let Some(token) = new_refresh {
            result["refresh_token"] = json!(token);
            self.refresh = Some(Refresh {
                token,
                until: now + 3600000,
                scopes,
            });
        }
        json_reply(200, result)
    }
    fn authorize(&mut self, form: &BTreeMap<String, String>, now: u64, origin: &str) -> Reply {
        if self.flow != Flow::DeviceCode {
            return fail("unauthorized_client");
        }
        let Some(scopes) = scopes(form, &self.scopes) else {
            return fail("invalid_scope");
        };
        let (Ok(code), Ok(source)) = (random_id("mock-test-device-"), random_id("")) else {
            return fail("server_error");
        };
        let user = source[..12].to_uppercase();
        let output = json!({"device_code":code,"user_code":user,"verification_uri":format!("{origin}/oauth/verify"),
            "expires_in":300,"interval":1});
        self.device = Some(Device {
            code,
            user,
            scopes,
            approved: None,
            end: now + 300000,
            next: now,
            interval: 1000,
        });
        json_reply(200, output)
    }
    fn trade(&mut self, form: &BTreeMap<String, String>, state: &State, now: u64) -> Reply {
        match form.get("grant_type").map(String::as_str) {
            Some("client_credentials") if self.flow == Flow::ClientCredentials => {
                let Some(scopes) = scopes(form, &self.scopes) else {
                    return fail("invalid_scope");
                };
                self.grant(state, scopes, now)
            }
            Some(DEVICE) if self.flow == Flow::DeviceCode => {
                let Some(d) = self.device.as_mut() else {
                    return fail("invalid_grant");
                };
                if form.get("device_code") != Some(&d.code) {
                    return fail("invalid_grant");
                }
                if d.end <= now {
                    self.device = None;
                    return fail("expired_token");
                }
                if d.next > now {
                    d.interval = d.interval.saturating_add(5000).min(60000);
                    d.next = now + d.interval;
                    return fail("slow_down");
                }
                d.next = now + d.interval;
                match d.approved {
                    None => fail("authorization_pending"),
                    Some(false) => {
                        self.device = None;
                        fail("access_denied")
                    }
                    Some(true) => {
                        let accepted = d.scopes.clone();
                        self.device = None;
                        self.grant(state, accepted, now)
                    }
                }
            }
            Some("refresh_token") if self.flow == Flow::DeviceCode => {
                let Some(value) = form.get("refresh_token") else {
                    return fail("invalid_grant");
                };
                if self.used.contains(value) {
                    self.invalidate(state);
                    return fail("invalid_grant");
                }
                let Some(r) = &self.refresh else {
                    return fail("invalid_grant");
                };
                if r.until <= now || value != &r.token {
                    return fail("invalid_grant");
                }
                let Some(scopes) = scopes(form, &r.scopes) else {
                    return fail("invalid_scope");
                };
                self.grant(state, scopes, now)
            }
            _ => fail("unsupported_grant_type"),
        }
    }
}

impl Issuer {
    pub fn status(&self) -> Value {
        json!({"enabled":!self.clients.is_empty(),"clients":self.clients.iter().map(|(id,c)|
            json!({"client_id":id,"identity":c.identity,"provider":c.provider,"scopes":c.scopes,"flow":c.flow,
                "account":c.account,"pending":c.device.as_ref().is_some_and(|d|d.approved.is_none())})).collect::<Vec<_>>()})
    }
    pub fn owner(&mut self, s: &State, bytes: &[u8]) -> Reply {
        let Ok(cmd) = mock_core::parse::<Action>(bytes, mock_core::Format::Json) else {
            return error(400, "invalid_oauth_command");
        };
        match cmd {
            Action::Register {
                identity,
                provider,
                flow,
                scopes,
                ttl_seconds,
                account,
            } => {
                if self.clients.len() >= 64
                    || !mock_core::session::name(&identity)
                    || scopes.is_empty()
                    || !(1..=86400).contains(&ttl_seconds)
                    || account
                        .as_ref()
                        .is_some_and(|a| !s.ledger.lock().unwrap().account_exists(a))
                {
                    return error(400, "invalid_oauth_client");
                }
                let (Ok(id), Ok(secret)) = (random_id("client-"), random_id("mock-test-client-"))
                else {
                    return error(503, "entropy");
                };
                let secret = (flow == Flow::ClientCredentials).then_some(secret);
                let output =
                    json!({"client_id":id,"client_secret":secret,"scope":scope_list(&scopes)});
                self.clients.insert(
                    id,
                    Client {
                        identity,
                        provider,
                        secret,
                        flow,
                        scopes,
                        account,
                        ttl: ttl_seconds,
                        device: None,
                        refresh: None,
                        used: VecDeque::new(),
                        access: None,
                    },
                );
                json_reply(201, output)
            }
            Action::Remove { client_id } => {
                let Some(mut c) = self.clients.remove(&client_id) else {
                    return error(404, "unknown_client");
                };
                c.invalidate(s);
                json_reply(200, json!({"removed":true}))
            }
            cmd => {
                let (value, allow) = match cmd {
                    Action::Approve { user_code } => (user_code, true),
                    Action::Deny { user_code } => (user_code, false),
                    _ => unreachable!(),
                };
                let Some(d) = self
                    .clients
                    .values_mut()
                    .filter_map(|c| c.device.as_mut())
                    .find(|d| d.user == value)
                else {
                    return error(404, "unknown_device");
                };
                if d.approved.is_some() || d.end <= s.clock.now() {
                    return error(409, "stale_decision");
                }
                d.approved = Some(allow);
                json_reply(200, json!({"approved":allow}))
            }
        }
    }
    pub fn handle(
        &mut self,
        s: &State,
        path: &str,
        host: &str,
        method: &str,
        bytes: &[u8],
    ) -> Reply {
        if self.clients.is_empty() {
            return error(404, "issuer_disabled");
        }
        let origin = format!("http://{host}");
        if path == "/.well-known/oauth-authorization-server" && method == "GET" {
            return json_reply(
                200,
                json!({"issuer":origin,"token_endpoint":format!("{origin}/oauth/token"),
                "device_authorization_endpoint":format!("{origin}/oauth/device"),
                "revocation_endpoint":format!("{origin}/oauth/revoke"),"response_types_supported":[],
                "grant_types_supported":["client_credentials",DEVICE,"refresh_token"],
                "token_endpoint_auth_methods_supported":["client_secret_post","none"]}),
            );
        }
        if path == "/oauth/verify" && method == "GET" {
            return json_reply(
                200,
                json!({"fixture":true,"instruction":"Enter the synthetic code on the owner control listener."}),
            );
        }
        let mut form = BTreeMap::new();
        if method != "POST" {
            return error(404, "unknown_oauth_route");
        }
        for (k, v) in form_urlencoded::parse(bytes) {
            if !matches!(
                &*k,
                "client_id"
                    | "client_secret"
                    | "device_code"
                    | "token"
                    | "scope"
                    | "grant_type"
                    | "refresh_token"
                    | "token_type_hint"
            ) || v.len() > 512
                || v.is_empty()
                || form.insert(k.into_owned(), v.into_owned()).is_some()
            {
                return redirect_forbidden();
            }
        }
        let Some(c) = form.get("client_id").and_then(|v| self.clients.get_mut(v)) else {
            return fail("invalid_client");
        };
        if c.secret.as_ref() != form.get("client_secret") {
            return fail("invalid_client");
        }
        let now = s.clock.now();
        match path {
            "/oauth/device" => c.authorize(&form, now, &origin),
            "/oauth/token" => c.trade(&form, s, now),
            "/oauth/revoke" => {
                let Some(token) = form.get("token") else {
                    return fail("invalid_request");
                };
                let id = s.keys.lock().unwrap().lookup(token).map(|g| g.id);
                if id.is_some() && id == c.access
                    || c.refresh.as_ref().is_some_and(|r| &r.token == token)
                {
                    c.invalidate(s)
                }
                json_reply(200, json!({}))
            }
            _ => error(404, "unknown_oauth_route"),
        }
    }
}
