//! The trusted stdio launcher may narrow its authority to a named grant.
//! This is a distinct transport from the untrusted test MCP peer.
use super::*;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
pub mod catalog;
mod queue;
mod receipts;
use crate::server::client;
pub(super) use queue::hold;
use receipts::Log;

const DENY: Diagnostic = Diagnostic("operator_denied");
const CONFLICT: Diagnostic = Diagnostic("operator_conflict");
const APPROVAL: Diagnostic = Diagnostic("review_action_first");
const CAPS: [&str; 9] = [
    "read", "draft", "test", "activate", "answer", "state", "export", "git", "sync",
];

pub fn permission(action: &str) -> Option<&'static str> {
    Some(match action {
        "sync_status" | "sync_select" | "sync_fetch" | "sync_prepare" | "sync_file"
        | "sync_apply" | "sync_cancel" | "sync_disconnect" => "sync",
        "git_status" | "git_init" | "git_branch" | "git_plan" | "git_file" | "git_stage"
        | "git_commit" | "git_restore" | "git_cancel" => "git",
        "status"
        | "identities"
        | "socket_status"
        | "data_status"
        | "attachments"
        | "project_capabilities"
        | "templates" => "read",
        "preview" | "import" | "openapi_import" | "project_draft" => "draft",
        "validate" | "cases" | "project_validate" | "client_preview" | "client_ws_preview" => {
            "test"
        }
        "client_history" | "client_collection_list" | "client_collection_template" => "read",
        #[cfg(feature = "realtime")]
        "mqtt_status" | "graphql_inspect" | "graphql_status" | "grpc_status"
        | "documents_status" | "compat_status" | "io_status" | "peer_status" => "read",
        #[cfg(feature = "realtime")]
        "compat_start" | "compat_stop" | "compat_play" | "compat_ticket" | "documents_check"
        | "grpc_start" | "grpc_ticket" | "grpc_stop" | "grpc_play" | "graphql_run"
        | "mqtt_start" | "mqtt_stop" | "mqtt_ticket" | "mqtt_snapshot" | "mqtt_restore"
        | "mqtt_purge" | "mqtt_play" | "peer_start" | "peer_stop" | "peer_client"
        | "peer_permit" | "io_send" | "io_ask" | "io_control" | "io_client" => "state",
        "trace_status" | "trace_summary" => "read",
        "trace_review" => "draft",
        "trace_stop" | "trace_purge" => "state",
        "trace_inspect" | "trace_infer" | "trace_compare" | "trace_play" | "trace_play_bundle"
        | "trace_extract" | "trace_export" | "trace_next" | "trace_cancel" => "export",
        "action_status" => "read",
        "action_result" => "test",
        "action_review" => "draft",
        "action_define" => "state",
        "action_revoke" | "action_cancel" | "action_invoke" => "state",
        "action_answer" => "answer",
        "script_status" => "read",
        "script_review" => "draft",
        "script_test" | "script_result" => "test",
        "script_export" => "export",
        "script_cancel" | "script_revoke" => "state",
        "job_status" => "read",
        "job_replay" => "export",
        "job_command" | "job_delivery" | "job_clock" => "state",
        "journey_status" | "journey_compare" => "read",
        "journey_begin" | "journey_control" | "journey_execute" | "journey_fork" => "state",
        "flow_edit" | "flow_scaffold" => "draft",
        "flow_debug" => "test",
        "handoff_status" | "reference_status" => "read",
        "handoff_read" | "handoff_prepare" | "handoff_commit" | "handoff_cancel"
        | "handoff_restore" => "export",
        "reference_read" | "reference_prepare" | "reference_commit" | "reference_cancel"
        | "reference_restore" => "export",
        "reference_try" => "test",
        "flow_status" => "read",
        "flow_cancel" => "state",
        "client_suite_template" | "client_suite_status" | "client_suite_compare" => "read",
        "client_suite_boundary" => "draft",
        "client_suite_validate" => "test",
        "client_suite_run" | "client_suite_cancel" => "state",
        "client_suite_report" | "client_suite_restore" => "export",
        "client_target_status" => "read",
        "client_target_preview" => "test",
        "client_target_send"
        | "client_target_request"
        | "client_target_revoke"
        | "client_target_result"
        | "client_target_stop" => "state",
        "client_exchange_formats" => "read",
        "client_exchange_begin"
        | "client_exchange_step"
        | "client_exchange_status"
        | "client_exchange_cancel"
        | "client_exchange_accept"
        | "client_exchange_rollback" => "draft",
        "client_exchange_source" | "client_exchange_export" => "export",
        "client_collection_validate" => "test",
        "client_collection_export" => "export",
        "client_collection_bind"
        | "client_collection_unbind"
        | "client_collection_run"
        | "client_collection_status"
        | "client_collection_compare"
        | "client_collection_resume"
        | "client_collection_cancel"
        | "client_collection_rerun" => "state",
        "client_send"
        | "client_cancel"
        | "client_clear"
        | "client_result"
        | "client_compare"
        | "client_ws_open"
        | "client_ws_state"
        | "client_ws_send"
        | "client_ws_pause"
        | "client_ws_close"
        | "client_ws_reconnect"
        | "client_ws_assert" => "state",
        "activate" | "restore" | "drain" => "activate",
        "socket_control" | "queue" | "intervene" => "answer",
        "project_create" | "project_clone" | "project_recover" | "project_save" | "data_manage"
        | "data_maintain" | "data_migrate" | "data_call" | "provision" | "revoke"
        | "revoke_issuer" | "purge_uploads" => "state",
        "project_open" | "project_read" | "openapi_export" | "capture" | "data_export" => "export",
        _ => return None,
    })
}

#[derive(Default)]
pub(in crate::server) struct Desk {
    access: Mutex<Access>,
    queue: queue::Queue,
}

#[derive(Default)]
struct Access {
    revision: u64,
    sequence: u64,
    grants: BTreeMap<String, GrantSpec>,
    history: VecDeque<Value>,
    owner: Log,
}
impl Desk {
    pub(in crate::server) fn sweep_clients(&self) {
        for grant in self.access.lock().unwrap().grants.values() {
            if grant.until <= Instant::now() {
                grant.client.clear()
            } else {
                grant.client.sweep()
            }
        }
    }
}
impl Drop for GrantSpec {
    fn drop(&mut self) {
        self.client.clear()
    }
}
struct GrantSpec {
    lifetime: Arc<()>,
    client: std::sync::Arc<client::Lab>,
    generation: u64,
    scopes: BTreeSet<String>,
    until: Instant,
    remaining: usize,
    review: bool,
    pending: Option<(String, Value)>,
    approved: Option<String>,
    preset: Option<String>,
    allowed: Option<BTreeSet<String>>,
    log: Log,
}
#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
enum Admin {
    Status {},
    Catalog {
        #[serde(default)]
        query: String,
        #[serde(default)]
        task: String,
        #[serde(default)]
        offset: usize,
        limit: Option<usize>,
    },
    Session {
        name: String,
        generation: u64,
        operation_id: Option<String>,
    },
    Grant {
        expected: u64,
        name: String,
        #[serde(default)]
        scopes: BTreeSet<String>,
        preset: Option<String>,
        ttl_seconds: u64,
        calls: usize,
        review: bool,
    },
    Approve {
        expected: u64,
        name: String,
        digest: String,
    },
    Revoke {
        expected: u64,
        name: String,
    },
    Resolve {
        name: String,
    },
    Invoke {
        name: String,
        generation: u64,
        operation: Value,
        operation_id: Option<String>,
    },
    Owner {
        operation: Value,
        operation_id: Option<String>,
    },
}

fn fail_op(d: Diagnostic) -> Reply {
    match d {
        DENY => error(403, d.0),
        Diagnostic("operation_in_progress") | APPROVAL | CONFLICT => error(409, d.0),
        _ => failure(d),
    }
}
impl Access {
    fn resolve(&self, name: &str) -> Result<Value> {
        let g = self
            .grants
            .get(name)
            .filter(|g| g.until > Instant::now() && (g.remaining > 0 || !g.log.is_empty()))
            .ok_or(DENY)?;
        Ok(
            json!({"generation":g.generation,"scopes":g.scopes,"remaining":g.remaining,"preset":g.preset,"allowed":g.allowed,"review":g.review}),
        )
    }
    fn view(&self) -> Value {
        let now = Instant::now();
        let grants = self
            .grants
            .iter()
            .map(|(name, g)| {
                json!({"name":name,"generation":g.generation,
            "scopes":g.scopes,"remaining":g.remaining,"preset":g.preset,"allowed":g.allowed,"review":g.review,"approved":g.approved,
            "pending":g.pending.as_ref().map(|(digest,op)|json!({"digest":digest,"operation":op})),
            "seconds":g.until.saturating_duration_since(now).as_secs()})
            })
            .collect::<Vec<_>>();
        json!({"schema":"antigem.operators/v1","revision":self.revision,"capabilities":CAPS,"presets":catalog::PRESETS,"grants":grants,"receipts":self.history})
    }
    fn command(&mut self, admin: Admin, queue: &queue::Queue) -> Result<Value> {
        match admin {
            Admin::Status {} => (),
            Admin::Session {
                name,
                generation,
                operation_id,
            } => {
                let log = self.log(&name, generation)?;
                let receipts = log.view(operation_id.as_deref());
                if name == "owner" {
                    return Ok(json!({"receipts":receipts}));
                }
                let mut view = self.resolve(&name)?;
                view["receipts"] = receipts;
                return Ok(view);
            }
            Admin::Resolve { name } => return self.resolve(&name),
            Admin::Grant {
                expected,
                name,
                mut scopes,
                preset,
                ttl_seconds,
                calls,
                review,
            } if expected == self.revision => {
                let allowed = if let Some(key) = &preset {
                    if !scopes.is_empty() {
                        return Err(INVALID);
                    }
                    let actions = catalog::preset(key)?;
                    for action in &actions {
                        scopes.insert(permission(action).ok_or(INVALID)?.into());
                    }
                    Some(actions)
                } else {
                    None
                };
                if !safe(&name)
                    || name == "owner"
                    || scopes.is_empty()
                    || scopes.iter().any(|s| !CAPS.contains(&s.as_str()))
                    || !(1..=3600).contains(&ttl_seconds)
                    || !(1..=512).contains(&calls)
                {
                    return Err(INVALID);
                }
                if self.grants.len() >= 8 && !self.grants.contains_key(&name) {
                    return Err(LIMIT);
                }
                queue.revoke(&name);
                self.revision += 1;
                let client = std::sync::Arc::new(client::Lab::for_actor(None, &name));
                self.grants.insert(
                    name,
                    GrantSpec {
                        lifetime: Arc::new(()),
                        client,
                        generation: self.revision,
                        scopes,
                        until: Instant::now() + Duration::from_secs(ttl_seconds),
                        remaining: calls,
                        review,
                        pending: None,
                        approved: None,
                        preset,
                        allowed,
                        log: Log::default(),
                    },
                );
            }
            Admin::Revoke { expected, name } if expected == self.revision => {
                self.grants.remove(&name).ok_or(DENY)?;
                queue.revoke(&name);
                self.revision += 1;
            }
            Admin::Approve {
                expected,
                name,
                digest,
            } if expected == self.revision => {
                let spec = self
                    .grants
                    .get_mut(&name)
                    .filter(|g| Instant::now() < g.until)
                    .ok_or(DENY)?;
                if !spec.pending.as_ref().is_some_and(|(d, _)| *d == digest) {
                    return Err(CONFLICT);
                }
                spec.pending = None;
                spec.approved = Some(digest);
                self.revision += 1;
            }
            _ => return Err(CONFLICT),
        }
        Ok(self.view())
    }
    fn authorize(&mut self, s: &State, name: &str, generation: u64, op: &Value) -> Result<Instant> {
        let action = op["action"].as_str().ok_or(DENY)?;
        let scope = permission(action).ok_or(DENY)?;
        let grant = self
            .grants
            .get_mut(name)
            .filter(|g| {
                g.generation == generation
                    && g.remaining > 0
                    && g.until > Instant::now()
                    && g.scopes.contains(scope)
                    && !catalog::trusted(action)
                    && g.allowed.as_ref().is_none_or(|keys| keys.contains(action))
            })
            .ok_or(DENY)?;
        if (grant.review && matches!(scope, "activate" | "state" | "answer" | "export")
            || catalog::approval(action))
            && action != "queue"
        {
            let encoded = op.to_string();
            if encoded.len() > 65536 {
                return Err(LIMIT);
            }
            let digest = hash(json!([name, generation, op]).to_string().as_bytes());
            if grant.approved.take().as_deref() != Some(&digest) {
                let proposal = if action.starts_with("client_") {
                    client::proposal(s, &grant.client, op)?
                } else {
                    op.clone()
                };
                grant.pending = Some((digest, proposal));
                self.revision += 1;
                return Err(APPROVAL);
            }
        }
        grant.remaining -= 1;
        Ok(grant.until)
    }
    fn record(&mut self, name: &str, op: &Value, status: u16) {
        self.sequence += 1;
        if self.history.len() >= 64 {
            self.history.pop_front();
        }
        self.history
            .push_back(json!({"id":self.sequence,"actor":name,
            "action":op["action"].as_str().filter(|s|permission(s).is_some()).unwrap_or("unknown"),
            "status":status,"digest":hash(op.to_string().as_bytes())}));
    }
}

fn template(name: &str) -> Result<Value> {
    let bytes: &[u8] = match name {
        "inventory" => include_bytes!("../../../../../../../examples/services.json"),
        "forms" => include_bytes!("../../../../../../../examples/http-service.json"),
        "shop" => include_bytes!("../../../../../../../examples/service-data.json"),
        "booking" => include_bytes!("../../../../../../../examples/service-contracts.json"),
        "mqtt" => include_bytes!("../../../../../../../examples/service-mqtt.json"),
        "graphql" => include_bytes!("../../../../../../../examples/service-graphql.json"),
        "grpc" => include_bytes!("../../../../../../../examples/service-grpc.json"),
        "documents" => include_bytes!("../../../../../../../examples/service-documents.json"),
        "compat" => include_bytes!("../../../../../../../examples/service-compat.json"),
        "peers" => include_bytes!("../../../../../../../examples/service-peers.json"),
        "socketio" => include_bytes!("../../../../../../../examples/service-socketio.json"),
        "drift" => include_bytes!("../../../../../../../examples/service-drift.json"),
        "pricing" => include_bytes!("../../../../../../../examples/service-behavior.json"),
        "jobs" => include_bytes!("../../../../../../../examples/service-jobs.json"),
        "mixed" => include_bytes!("../../../../../../../examples/service-mixed.json"),
        "journey" => include_bytes!("../../../../../../../examples/service-journey.json"),
        "workflow" => include_bytes!("../../../../../../../examples/service-flow.json"),
        "buyers" => include_bytes!("../../../../../../../examples/service-collection-shop.json"),
        "login" => include_bytes!("../../../../../../../examples/service-identities.json"),
        "uploads" => include_bytes!("../../../../../../../examples/service-uploads.json"),
        "sockets" => include_bytes!("../../../../../../../examples/service-sockets.json"),
        "manual" => include_bytes!("../../../../../../../examples/service-manual.json"),
        _ => return Err(INVALID),
    };
    decode(bytes, Format::Json)
}

async fn run(s: &std::sync::Arc<State>, name: &str, until: Instant, op: &Value) -> Reply {
    let data = op.to_string().into_bytes();
    match op["action"].as_str().unwrap_or_default() {
        #[cfg(feature = "realtime")]
        key if key.starts_with("journey_") && permission(key).is_some() => {
            journey::control(s, &data).await
        }
        #[cfg(feature = "realtime")]
        key if key.starts_with("mqtt_") && permission(key).is_some() => {
            mqtt::manage(s, &data, name == "owner").await
        }
        #[cfg(feature = "realtime")]
        key if key.starts_with("graphql_") && permission(key).is_some() => {
            graphql::manage(s, &data, name == "owner")
        }
        #[cfg(feature = "realtime")]
        key if key.starts_with("grpc_") && permission(key).is_some() => {
            grpc::manage(s, &data, name == "owner").await
        }
        #[cfg(feature = "realtime")]
        key if key.starts_with("documents_") && permission(key).is_some() => {
            documents::manage(s, &data, name == "owner")
        }
        #[cfg(feature = "realtime")]
        key if key.starts_with("compat_") && permission(key).is_some() => {
            compat::manage(s, &data, name == "owner").await
        }
        #[cfg(feature = "realtime")]
        key if key.starts_with("peer_") && permission(key).is_some() => {
            peers::manage(s, &data, name == "owner").await
        }
        #[cfg(feature = "realtime")]
        key if key.starts_with("io_") && permission(key).is_some() => {
            socketio::manage(s, &data).await
        }
        key if key.starts_with("trace_") && permission(key).is_some() => {
            traces::manage(s, &data, false)
        }
        key if key.starts_with("action_") && permission(key).is_some() => {
            let lease = if name == "owner" {
                None
            } else {
                let access = s.service_ops.access.lock().unwrap();
                let Some(grant) = access
                    .grants
                    .get(name)
                    .filter(|g| g.until == until && until > Instant::now())
                else {
                    return fail_op(DENY);
                };
                Some(actions::Lease {
                    until,
                    owner: Arc::downgrade(&grant.lifetime),
                })
            };
            actions::manage(s, &data, false, name, lease)
        }
        key if key.starts_with("script_") && permission(key).is_some() => {
            scripts::manage(s, &data, false)
        }
        key if (key.starts_with("client_") || key.starts_with("job_"))
            && permission(key).is_some() =>
        {
            let lab = if name == "owner" {
                s.client.clone()
            } else {
                let access = s.service_ops.access.lock().unwrap();
                let Some(grant) = access
                    .grants
                    .get(name)
                    .filter(|g| g.until == until && until > Instant::now())
                else {
                    return fail_op(DENY);
                };
                grant.client.clone()
            };
            if key.starts_with("job_") {
                scheduler::manage(s, &lab, &data)
            } else {
                client::control(s, &lab, &data)
            }
        }
        "templates" if op["name"] == "starters" => starters::list()
            .map_or_else(fail_op, |starters| {
                json_reply(200, json!({"starters":starters}))
            }),
        "templates"
            if let Some(id) = op["name"]
                .as_str()
                .and_then(|name| name.strip_prefix("starter_")) =>
        {
            starters::get(id).map_or_else(fail_op, |guide| json_reply(200, guide))
        }
        "templates" => template(op["name"].as_str().unwrap_or_default())
            .map_or_else(fail_op, |project| {
                json_reply(200, json!({"project":project}))
            }),
        "queue" => json_reply(200, s.service_ops.queue.view()),
        "intervene" | "capture" => s
            .service_ops
            .queue
            .execute(name, until, op)
            .map_or_else(fail_op, |v| json_reply(200, v)),
        "provision" | "revoke" | "revoke_issuer" | "identities" => identity::control(s, &data),
        key if (key.starts_with("git_") || key.starts_with("sync_"))
            && permission(key).is_some() =>
        {
            let owner = if name == "owner" {
                None
            } else {
                let access = s.service_ops.access.lock().unwrap();
                let Some(grant) = access
                    .grants
                    .get(name)
                    .filter(|g| g.until == until && until > Instant::now())
                else {
                    return fail_op(DENY);
                };
                Some(Arc::downgrade(&grant.lifetime))
            };
            git::control(
                s,
                data,
                git::Lease { until, owner },
                key.starts_with("sync_"),
            )
            .await
        }
        key if key.starts_with("project_") => files::control(s, data).await,
        key if permission(key).is_some() => super::control(s, "POST", &data),
        _ => fail_op(DENY),
    }
}
pub(in crate::server) async fn control(s: &std::sync::Arc<State>, bytes: &[u8]) -> Reply {
    if s.services.is_none() {
        return error(404, "unknown_route");
    }
    let command = match parse(bytes, Format::Json) {
        Ok(command) => command,
        Err(e) => return fail_op(e),
    };
    let desk = &s.service_ops;

    let (name, generation, operation, operation_id) = match command {
        Admin::Owner {
            operation,
            operation_id,
        } => ("owner".into(), 0, operation, operation_id),
        Admin::Invoke {
            name,
            generation,
            operation,
            operation_id,
        } if name != "owner" && generation > 0 => (name, generation, operation, operation_id),
        Admin::Invoke { .. } => return fail_op(DENY),
        Admin::Catalog {
            query,
            task,
            offset,
            limit,
        } => {
            return catalog::page(&query, &task, offset, limit.unwrap_or(8))
                .map_or_else(fail_op, |v| json_reply(200, v));
        }
        other => {
            return desk
                .access
                .lock()
                .unwrap()
                .command(other, &desk.queue)
                .map_or_else(fail_op, |v| json_reply(200, v));
        }
    };
    // Reserve and authorize atomically. No network or disk work holds this lock.
    let until = {
        let mut access = desk.access.lock().unwrap();
        if let Some(id) = &operation_id {
            match access
                .log(&name, generation)
                .and_then(|log| log.check(id, &operation))
            {
                Ok(Some(reply)) => return reply,
                Ok(None) => (),
                Err(e) => return fail_op(e),
            }
        }
        let until = if name == "owner" {
            Instant::now() + Duration::from_secs(3600)
        } else {
            match access.authorize(s, &name, generation, &operation) {
                Ok(until) => until,
                Err(e) => {
                    let status = fail_op(e);
                    access.record(&name, &operation, status.status().as_u16());
                    return status;
                }
            }
        };
        if let Some(key) = &operation_id {
            match access.log(&name, generation) {
                Ok(log) => log.reserve(key, &operation),
                Err(e) => return fail_op(e),
            }
        }
        until
    };
    let reply = run(s, &name, until, &operation).await;
    let (reply, job) = if operation_id.is_some() {
        receipts::job_id(&operation, reply).await
    } else {
        (reply, None)
    };
    let mut access = desk.access.lock().unwrap();
    let status = reply.status().as_u16();
    if let Some(id) = operation_id
        && let Ok(log) = access.log(&name, generation)
    {
        log.finish(&id, status, job)
    }
    access.record(&name, &operation, status);
    reply
}
