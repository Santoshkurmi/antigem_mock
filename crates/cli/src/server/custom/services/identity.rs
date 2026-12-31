//! Synthetic application identity. Never treat a fixture credential as a host grant.
use super::*;
use crate::server::auth::random_id;
use hyper::HeaderMap;

pub(super) const UNAUTH: Diagnostic = Diagnostic("app_unauthorized");
pub(super) const DENY: Diagnostic = Diagnostic("app_forbidden");
pub(super) const RATE: Diagnostic = Diagnostic("app_throttled");
const MAX_LIFE: u64 = 86_400_000;

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(super) enum Scheme {
    Anonymous,
    Basic,
    ApiKey,
    Bearer,
    Cookie,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct User {
    tenant: String,
    audience: String,
    #[serde(default)]
    roles: BTreeSet<String>,
    #[serde(default)]
    scopes: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    schemes: BTreeSet<Scheme>,
    #[serde(default)]
    any_role: BTreeSet<String>,
    #[serde(default)]
    deny_roles: BTreeSet<String>,
    #[serde(default)]
    scopes: BTreeSet<String>,
    #[serde(default)]
    tenant_path: Option<String>,
    #[serde(default)]
    owner_path: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Quota {
    calls: u32,
    window_ms: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    issuer: String,
    audience: String,
    account: String,
    access_ms: u64,
    refresh_ms: u64,
    subjects: BTreeMap<String, User>,
    routes: BTreeMap<String, Rule>,
    #[serde(default)]
    quota: Option<Quota>,
    #[serde(default)]
    errors: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Principal {
    pub(super) subject: String,
    scheme: Scheme,
}

fn set_ok(items: &BTreeSet<String>) -> bool {
    items.len() <= 16 && items.iter().all(|s| safe(s))
}

impl Policy {
    pub fn data_identity(&self, subject: &str) -> Result<(String, BTreeSet<String>)> {
        let user = self
            .subjects
            .get(subject)
            .filter(|u| u.audience == self.audience)
            .ok_or(DENY)?;
        Ok((user.tenant.clone(), user.scopes.clone()))
    }
    pub fn validate(&self, doc: &Document) -> Result<()> {
        if doc.schema != "antigem.routes/v2"
            || !safe(&self.issuer)
            || !safe(&self.audience)
            || !safe(&self.account)
            || self.subjects.len() > 64
            || self.routes.len() != doc.routes.len()
            || self.access_ms == 0
            || self.access_ms >= self.refresh_ms
            || self.refresh_ms > MAX_LIFE
            || self.quota.as_ref().is_some_and(|q| {
                q.calls == 0 || q.calls > 100000 || !(1..=MAX_LIFE).contains(&q.window_ms)
            })
            || self
                .errors
                .iter()
                .any(|(k, v)| !matches!(k.as_str(), "401" | "403" | "429") || !safe(v))
        {
            return Err(INVALID);
        }
        for (id, u) in &self.subjects {
            if !safe(id)
                || !safe(&u.tenant)
                || !safe(&u.audience)
                || !set_ok(&u.roles)
                || !set_ok(&u.scopes)
            {
                return Err(INVALID);
            }
        }
        for route in &doc.routes {
            let rule = self.routes.get(&route.id).ok_or(INVALID)?;
            if route.auth != self.account
                || rule.schemes.is_empty()
                || !set_ok(&rule.any_role)
                || !set_ok(&rule.deny_roles)
                || !set_ok(&rule.scopes)
            {
                return Err(INVALID);
            }
            for field in rule.tenant_path.iter().chain(&rule.owner_path) {
                if !route
                    .path
                    .split('/')
                    .any(|s| param(s) == Some(field.as_str()))
                {
                    return Err(INVALID);
                }
            }
            if rule.schemes.contains(&Scheme::Anonymous)
                && (!rule.any_role.is_empty()
                    || !rule.scopes.is_empty()
                    || rule.tenant_path.is_some()
                    || rule.owner_path.is_some())
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    pub fn authorize(
        &self,
        route: &str,
        path: &BTreeMap<String, Value>,
        principal: Option<&Principal>,
    ) -> Result<Value> {
        let policy = self.routes.get(route).ok_or(DENY)?;
        let Some(p) = principal else {
            return if policy.schemes.contains(&Scheme::Anonymous) {
                Ok(json!({"scheme":"anonymous"}))
            } else {
                Err(UNAUTH)
            };
        };
        if p.scheme == Scheme::Anonymous {
            return Err(UNAUTH);
        }
        let u = self.subjects.get(&p.subject).ok_or(UNAUTH)?;
        if u.audience != self.audience {
            return Err(UNAUTH);
        }
        if !policy.schemes.contains(&p.scheme)
            || !u.roles.is_disjoint(&policy.deny_roles)
            || !policy.scopes.is_subset(&u.scopes)
            || (!policy.any_role.is_empty() && u.roles.is_disjoint(&policy.any_role))
            || policy
                .tenant_path
                .as_ref()
                .is_some_and(|key| path.get(key).and_then(Value::as_str) != Some(&u.tenant))
            || policy
                .owner_path
                .as_ref()
                .is_some_and(|key| path.get(key).and_then(Value::as_str) != Some(&p.subject))
        {
            return Err(DENY);
        }
        Ok(
            json!({"subject":p.subject,"tenant":u.tenant,"scheme":p.scheme,"roles":u.roles,
            "scopes":u.scopes,"issuer":self.issuer,"audience":self.audience}),
        )
    }

    pub fn failure(&self, d: Diagnostic) -> Reply {
        let status = match d {
            UNAUTH => 401,
            DENY => 403,
            RATE => 429,
            _ => return failure(d),
        };
        let code = self
            .errors
            .get(&status.to_string())
            .map_or(d.0, String::as_str);
        let mut r = error(status, code);
        if status == 401 {
            r.headers_mut().insert(
                "www-authenticate",
                "Bearer realm=\"fixture\"".parse().unwrap(),
            );
        }
        if status == 429
            && let Some(q) = &self.quota
        {
            r.headers_mut()
                .insert("retry-after", q.window_ms.div_ceil(1000).into());
        }
        r
    }
}

struct Tokens {
    access: String,
    refresh: String,
    cookie: String,
    expires: u64,
    renew_until: u64,
}
struct Entry {
    service: String,
    key: u64,
    subject: String,
    expires: u64,
    basic: String,
    api: String,
    handoff: Option<Value>,
    tokens: Option<Tokens>,
    used: u32,
    since: u64,
}
#[derive(Default)]
pub(super) struct Directory {
    entries: BTreeMap<String, Entry>,
}

fn digest(credential: &str) -> String {
    hash(credential.as_bytes())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Admin {
    Provision {
        expected: u64,
        service: String,
        subject: String,
        key_id: u64,
        ttl_ms: u64,
    },
    Reveal {
        expected: u64,
        handle: String,
    },
    Revoke {
        expected: u64,
        handle: String,
    },
    RevokeIssuer {
        expected: u64,
        service: String,
    },
    Identities {},
}

impl Directory {
    pub fn sweep(&mut self, now: u64, live: &impl Fn(u64) -> bool) {
        self.entries
            .retain(|_, entry| entry.expires > now && live(entry.key));
    }
    fn update(&mut self, request: Admin, plan: &Plan, revision: u64, now: u64) -> Result<Value> {
        self.entries.retain(|_, e| e.expires > now);
        match request {
            Admin::Provision {
                expected,
                service,
                subject,
                key_id,
                ttl_ms,
            } if expected == revision => {
                let Some(Service::Http {
                    identity: Some(policy),
                    ..
                }) = plan.lookup(&service)
                else {
                    return Err(UNSUPPORTED);
                };
                if !policy.subjects.contains_key(&subject)
                    || key_id == 0
                    || !(1..=MAX_LIFE).contains(&ttl_ms)
                {
                    return Err(INVALID);
                }
                if self.entries.len() >= 128 {
                    return Err(LIMIT);
                }
                let handle = random_id("app-")?;
                let password = random_id("mock-test-app-pass-")?;
                let api = random_id("mock-test-app-key-")?;
                let username = format!("mock-test-app-{subject}");
                let basic = STANDARD.encode(format!("{username}:{password}"));
                let expires = now.saturating_add(ttl_ms);
                let handoff = Some(json!({"username":username,"password":password,"api_key":api}));
                self.entries.insert(
                    handle.clone(),
                    Entry {
                        service,
                        key: key_id,
                        subject,
                        expires,
                        basic: digest(&basic),
                        api: digest(&api),
                        handoff,
                        tokens: None,
                        used: 0,
                        since: now,
                    },
                );
                Ok(json!({"handle":handle,"expires_ms":expires,"revision":revision}))
            }
            Admin::Reveal { expected, handle } if expected == revision => self
                .entries
                .get_mut(&handle)
                .and_then(|e| e.handoff.take())
                .ok_or(DENY),
            Admin::Revoke { expected, handle } if expected == revision => {
                Ok(json!({"revoked":self.entries.remove(&handle).is_some()}))
            }
            Admin::RevokeIssuer { expected, service } if expected == revision => {
                let before = self.entries.len();
                self.entries.retain(|_, v| v.service != service);
                Ok(json!({"revoked":before-self.entries.len()}))
            }
            Admin::Identities {} => {
                let entries=self.entries.iter().map(|(h,e)|json!({"handle":h,"subject":e.subject,"service":e.service,
                    "expires_ms":e.expires,"unclaimed":e.handoff.is_some(),"session":e.tokens.is_some()})).collect::<Vec<_>>();
                Ok(json!({"revision":revision,"entries":entries}))
            }
            _ => Err(STALE_PROJECT),
        }
    }
}

pub(in crate::server) fn control(s: &State, bytes: &[u8]) -> Reply {
    let Some(book) = &s.services else {
        return error(404, "unknown_route");
    };
    let mut registry = book.lock().unwrap();
    let Registry {
        active,
        identities,
        revision,
        ..
    } = &mut *registry;
    let Some(plan) = active.as_ref() else {
        return failure(STALE_PROJECT);
    };
    let result = parse(bytes, Format::Json)
        .and_then(|op| identities.update(op, plan, *revision, s.clock.now()));
    match result {
        Ok(v) => json_reply(200, v),
        Err(DENY) => error(403, DENY.0),
        Err(d) => failure(d),
    }
}

fn proof(headers: &HeaderMap) -> Result<Option<(Scheme, String)>> {
    use Scheme::*;
    let mut found = None;
    let mut put = |scheme, value: &str| -> Result<()> {
        if value.is_empty() || value.len() > 512 || found.is_some() {
            return Err(UNAUTH);
        }
        found = Some((scheme, digest(value)));
        Ok(())
    };
    if headers.contains_key("x-mock-service-key") {
        for value in headers.get_all("authorization") {
            let (scheme, text) = value
                .to_str()
                .map_err(|_| UNAUTH)?
                .split_once(' ')
                .ok_or(UNAUTH)?;
            if scheme.eq_ignore_ascii_case("basic") {
                put(Basic, text)?
            } else if scheme.eq_ignore_ascii_case("bearer") {
                put(Bearer, text)?
            } else {
                return Err(UNAUTH);
            }
        }
        for value in headers.get_all("x-api-key") {
            put(ApiKey, value.to_str().map_err(|_| UNAUTH)?)?
        }
    }
    for value in headers.get_all("cookie") {
        for pair in value.to_str().map_err(|_| UNAUTH)?.split(';') {
            if let Some(value) = pair.trim().strip_prefix("app_session=") {
                put(Cookie, value)?
            }
        }
    }
    Ok(found)
}

fn issue(entry: &mut Entry, policy: &Policy, now: u64) -> Result<Reply> {
    let access = random_id("mock-test-app-access-")?;
    let refresh = random_id("mock-test-app-refresh-")?;
    let cookie = random_id("mock-test-app-session-")?;
    let expires = now.saturating_add(policy.access_ms).min(entry.expires);
    let renew_until = now.saturating_add(policy.refresh_ms).min(entry.expires);
    let mut r = json_reply(
        200,
        json!({"token_type":"Bearer","access_token":access,"refresh_token":refresh,
        "expires_ms":expires,"refresh_expires_ms":renew_until}),
    );
    r.headers_mut().insert(
        "set-cookie",
        format!(
            "app_session={cookie}; Path=/services/v1/{}/; HttpOnly; SameSite=Strict",
            entry.service
        )
        .parse()
        .map_err(|_| BAD)?,
    );
    entry.tokens = Some(Tokens {
        access: digest(&access),
        refresh: digest(&refresh),
        cookie: digest(&cookie),
        expires,
        renew_until,
    });
    Ok(r)
}

pub(super) enum Outcome {
    Claims(Option<Principal>),
    Reply(Reply),
}

impl Directory {
    pub fn authenticate(
        &mut self,
        policy: &Policy,
        service: &str,
        g: &Grant,
        parts: &Parts,
        body: &[u8],
        now: u64,
    ) -> Result<Outcome> {
        use Scheme::*;
        if g.hints.account.as_deref() != Some(&policy.account) {
            return Err(SCOPE);
        }
        let path = parts
            .uri
            .path()
            .strip_prefix(PREFIX)
            .and_then(|s| s.split_once('/'))
            .ok_or(MISS)?
            .1;
        let op = path.strip_prefix("_auth/");
        if let Some(op) = op {
            if !matches!(op, "login" | "refresh" | "logout") {
                return Err(MISS);
            }
            if parts.method != "POST" || !body.is_empty() || parts.uri.query().is_some() {
                return Err(BAD);
            }
        }
        let Some((scheme, secret)) = proof(&parts.headers)? else {
            if op.is_some() {
                return Err(UNAUTH);
            }
            return Ok(Outcome::Claims(None));
        };
        let entry = self
            .entries
            .values_mut()
            .find(|entry| {
                if entry.key != g.id || entry.service != service || now >= entry.expires {
                    return false;
                }
                match scheme {
                    Basic => entry.basic == secret,
                    ApiKey => entry.api == secret,
                    Bearer | Cookie => entry.tokens.as_ref().is_some_and(|t| {
                        if op == Some("refresh") {
                            scheme == Bearer && t.renew_until > now && t.refresh == secret
                        } else {
                            t.expires > now
                                && if scheme == Cookie {
                                    t.cookie == secret
                                } else {
                                    t.access == secret
                                }
                        }
                    }),
                    Anonymous => false,
                }
            })
            .ok_or(UNAUTH)?;
        if policy
            .subjects
            .get(&entry.subject)
            .is_none_or(|u| u.audience != policy.audience)
        {
            return Err(UNAUTH);
        }
        match op {
            Some("login") if matches!(scheme, Basic | ApiKey) => {
                Ok(Outcome::Reply(issue(entry, policy, now)?))
            }
            Some("refresh") if scheme == Bearer => Ok(Outcome::Reply(issue(entry, policy, now)?)),
            Some("logout") if matches!(scheme, Bearer | Cookie) => {
                entry.tokens = None;
                let mut response = json_reply(200, json!({"logged_out":true}));
                response.headers_mut().insert("set-cookie",format!("app_session=; Path=/services/v1/{service}/; Max-Age=0; HttpOnly; SameSite=Strict").parse().map_err(|_|BAD)?);
                Ok(Outcome::Reply(response))
            }
            Some(_) => Err(UNAUTH),
            None => {
                if let Some(q) = &policy.quota {
                    if now.saturating_sub(entry.since) >= q.window_ms {
                        entry.since = now;
                        entry.used = 0;
                    }
                    if entry.used >= q.calls {
                        return Err(RATE);
                    }
                    entry.used += 1;
                }
                Ok(Outcome::Claims(Some(Principal {
                    subject: entry.subject.clone(),
                    scheme,
                })))
            }
        }
    }
}

impl Policy {
    pub(super) fn accepts(&self, label: Option<&str>) -> bool {
        label == Some(self.account.as_str())
    }
}
impl Principal {
    pub(super) fn fixture(subject: &str) -> Self {
        Self {
            subject: subject.into(),
            scheme: Scheme::Basic,
        }
    }
}
impl Directory {
    pub(super) fn temporary(
        &mut self,
        plan: &Plan,
        revision: u64,
        service: &str,
        subject: &str,
        key_id: u64,
        now: u64,
    ) -> Result<(String, Value)> {
        let grant = self.update(
            Admin::Provision {
                expected: revision,
                service: service.into(),
                subject: subject.into(),
                key_id,
                ttl_ms: 300000,
            },
            plan,
            revision,
            now,
        )?;
        let handle = grant["handle"].as_str().ok_or(INVALID)?.to_owned();
        let secret = self.update(
            Admin::Reveal {
                expected: revision,
                handle: handle.clone(),
            },
            plan,
            revision,
            now,
        )?;
        Ok((handle, secret))
    }
    pub(super) fn retire(&mut self, handle: &str) {
        self.entries.remove(handle);
    }
}

// Keep only a digest of the already-checked synthetic proof during a workflow wait.
pub(super) struct Witness {
    key: u64,
    service: String,
    subject: String,
    scheme: Scheme,
    digest: String,
}
impl Directory {
    pub(super) fn witness(
        key: u64,
        service: &str,
        principal: &Principal,
        headers: &HeaderMap,
    ) -> Result<Witness> {
        let (scheme, digest) = proof(headers)?.ok_or(UNAUTH)?;
        Ok(Witness {
            key,
            service: service.into(),
            subject: principal.subject.clone(),
            scheme,
            digest,
        })
    }
    pub(super) fn still_valid(&self, proof: &Witness, now: u64) -> bool {
        self.entries.values().any(|e| {
            e.service == proof.service
                && e.key == proof.key
                && e.subject == proof.subject
                && e.expires > now
                && match proof.scheme {
                    Scheme::Basic => e.basic == proof.digest,
                    Scheme::ApiKey => e.api == proof.digest,
                    Scheme::Bearer => e
                        .tokens
                        .as_ref()
                        .is_some_and(|v| v.expires > now && v.access == proof.digest),
                    Scheme::Cookie => e
                        .tokens
                        .as_ref()
                        .is_some_and(|v| v.expires > now && v.cookie == proof.digest),
                    Scheme::Anonymous => false,
                }
        })
    }
}
