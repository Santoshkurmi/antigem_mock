//! Typed projections over the existing authorized shop collections.
use super::*;
use tokio::sync::Semaphore;
mod query;
mod resolve;
mod schema;
mod stream;

const BAD: Diagnostic = Diagnostic("invalid_graphql");
const ARG: Diagnostic = Diagnostic("graphql_argument");
const COST: Diagnostic = Diagnostic("graphql_budget");
const DENY: Diagnostic = Diagnostic("graphql_denied");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    schema: String,
    source: String,
    sdl: String,
    #[serde(default)]
    introspection_tenants: BTreeSet<String>,
}
pub(super) struct Profile {
    types: schema::Types,
    source: String,
    introspection: BTreeSet<String>,
    capacity: Arc<Semaphore>,
}
impl Profile {
    pub(super) fn compile(v: &Value) -> Result<Self> {
        files::screen(v)?;
        let spec: Spec = serde_json::from_value(v.clone()).map_err(|_| BAD)?;
        if spec.schema != "antigem.graphql/v1"
            || !safe(&spec.source)
            || spec.introspection_tenants.len() > 8
            || spec.introspection_tenants.iter().any(|v| !safe(v))
        {
            return Err(BAD);
        }
        Ok(Self {
            types: schema::load(&spec.sdl)?,
            source: spec.source,
            introspection: spec.introspection_tenants,
            capacity: Arc::new(Semaphore::new(8)),
        })
    }
    pub(super) fn validate_links(&self, plan: &Plan) -> Result<()> {
        let model = plan.models.get(&self.source).ok_or(BAD)?;
        // This profile only binds plain generated routes. Identity and workflow
        // services require their own authentication and workflow dispatch.
        if !matches!(
            plan.lookup(&self.source),
            Some(Service::Http {
                identity: None,
                workflows: None,
                ..
            })
        ) || model.program.is_some()
            || !model.graphql_shop()
        {
            return Err(BAD);
        }
        Ok(())
    }
    fn operation(&self, r: &query::Request, g: &Grant) -> Result<query::Compiled> {
        r.compile(
            &self.types,
            g.hints
                .account
                .as_ref()
                .is_some_and(|t| self.introspection.contains(t)),
        )
    }
}
fn authorize(g: &Grant, b: &Registry) -> Result<()> {
    if g.scopes != Some([Scope::Service].into())
        || g.provider.is_some()
        || g.models.is_some()
        || g.team_only.load(std::sync::atomic::Ordering::Acquire)
        || g.hints.account.is_none()
        || !b.journeys.can_read(g)
    {
        return Err(DENY);
    }
    if g.expected.is_some_and(|n| n != b.revision)
        || g.hints
            .run
            .as_ref()
            .and_then(|r| b.runs.get(&(g.id, r.clone())))
            .is_some_and(|v| *v != b.revision)
    {
        return Err(STALE_PROJECT);
    }
    Ok(())
}

pub(in crate::server) fn route(
    state: &Arc<State>,
    g: &Grant,
    head: &Parts,
    bytes: &[u8],
) -> Option<Reply> {
    let (id, tail) = head.uri.path().strip_prefix(PREFIX)?.split_once('/')?;
    if tail != "graphql" {
        return None;
    }
    let mut b = state.services.as_ref()?.lock().unwrap();
    let p = b.active.as_ref()?.graphql_profiles.get(id)?.clone();
    let mut run = || -> Result<Reply> {
        authorize(g, &b)?;
        if head.method != "POST" {
            return Ok(error(405, "graphql_post_required"));
        }
        if head.uri.query().is_some()
            || head
                .headers
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                != Some("application/json")
        {
            return Err(BAD);
        }
        let request = parse::<query::Request>(bytes, Format::Json).map_err(|_| BAD)?;
        let op = p.operation(&request, g)?;
        if op.root == "Subscription" {
            if head
                .headers
                .get("accept")
                .is_none_or(|v| v != "text/event-stream")
            {
                return Err(BAD);
            }
            let permit = p.capacity.clone().try_acquire_owned().map_err(|_| COST)?;
            return stream::start(state, id, g, op, b.revision, permit);
        }
        Ok(json_reply(
            200,
            resolve::run(&mut b, id, g, &op, state.clock.now())?,
        ))
    };
    Some(run().unwrap_or_else(|d| {
        json_reply(
            match d {
                DENY => 403,
                STALE_PROJECT => 409,
                _ => 400,
            },
            json!({
        "errors":[{"message":"GraphQL request rejected","extensions":{"code":d.0}}]}),
        )
    }))
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "graphql_status")]
    Status {},
    #[serde(rename = "graphql_inspect")]
    Inspect {
        service: String,
        expected: u64,
        config: Value,
    },
    #[serde(rename = "graphql_run")]
    Run {
        service: String,
        expected: u64,
        key_id: u64,
        request: query::Request,
    },
}
fn execute(s: &State, a: Action, owner: bool) -> Result<Value> {
    let registry = s.services.as_ref().ok_or(MISS)?;
    let key = match &a {
        Action::Run { key_id, .. } if owner => {
            Some(s.keys.lock().unwrap().by_id(*key_id).ok_or(DENY)?)
        }
        Action::Run { .. } => return Err(DENY),
        _ => None,
    };
    let mut b = registry.lock().unwrap();
    let current = b.active.as_ref().map(|p| &p.graphql_profiles);
    match a {
        Action::Status {} => {
            let schemas=current.into_iter().flatten().map(|(id,p)|json!({"service":id,"fields":schema::lines(&p.types),
                "example":schema::example(&p.types),"subscriptions":8-p.capacity.available_permits()})).collect::<Vec<_>>();
            Ok(json!({"revision":b.revision,"schemas":schemas}))
        }
        Action::Inspect {
            service,
            expected,
            config,
        } => {
            if b.revision != expected {
                return Err(STALE_PROJECT);
            }
            let p = Profile::compile(&config)?;
            let fields = schema::lines(&p.types);
            let old = current
                .and_then(|v| v.get(&service))
                .map(|p| schema::lines(&p.types))
                .unwrap_or_default();
            Ok(
                json!({"added":fields.difference(&old).collect::<Vec<_>>(),"removed":old.difference(&fields).collect::<Vec<_>>(),
                "fields":fields,"example":schema::example(&p.types)}),
            )
        }
        Action::Run {
            service,
            expected,
            request,
            ..
        } => {
            if b.revision != expected {
                return Err(STALE_PROJECT);
            }
            let g = key.ok_or(DENY)?;
            authorize(&g, &b)?;
            let p = current.and_then(|c| c.get(&service)).ok_or(MISS)?;
            let op = p.operation(&request, &g)?;
            let mut response = resolve::run(&mut b, &service, &g, &op, s.clock.now())?;
            if op.root == "Subscription" {
                response["extensions"] = json!({"preview":"initial_event"})
            }
            Ok(response)
        }
    }
}
pub(in crate::server) fn manage(s: &State, bytes: &[u8], owner: bool) -> Reply {
    let result = parse::<Action>(bytes, Format::Json)
        .map_err(|_| BAD)
        .and_then(|a| execute(s, a, owner));
    result.map_or_else(
        |e| {
            error(
                match e {
                    DENY => 403,
                    STALE_PROJECT => 409,
                    MISS => 404,
                    _ => 400,
                },
                e.0,
            )
        },
        |v| json_reply(200, v),
    )
}
