use super::*;

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Filter {
    tools_list_changed: bool,
    resources_list_changed: bool,
    prompts_list_changed: bool,
    resource_subscriptions: BTreeSet<String>,
}
fn emit(
    peer: &Peer,
    ticket: &rpc::Ticket,
    channel: &Channel,
    id: &Value,
    method: &str,
    mut params: Value,
) -> bool {
    if peer.modern {
        params["_meta"][SUB] = id.clone();
    }
    let mut hub = ticket.s.mcp.lock().unwrap();
    if std::mem::take(&mut hub.drop_next) {
        hub.lost += 1;
        return true;
    }
    if channel
        .try_send(Packet::Json(notify(method, params)))
        .is_err()
    {
        hub.lost += 1;
        return false;
    }
    true
}

fn files(s: &State, peer: &Peer) -> BTreeMap<String, Value> {
    if !peer.policy.resources {
        return BTreeMap::new();
    }
    methods::resources(s, peer)
        .1
        .into_iter()
        .filter_map(|v| Some((v["uri"].as_str()?.to_owned(), v["_meta"].clone())))
        .collect()
}
pub(super) fn listen(s: &Arc<State>, peer: Peer, id: &Value, p: &Value) -> Answer {
    let mut old = files(s, &peer);
    let mut interest = if peer.modern {
        let Ok(mut options) = serde_json::from_value::<Filter>(p["notifications"].clone()) else {
            return problem(id, -32602, "Invalid notification filter");
        };
        if options.resource_subscriptions.len() > 32 {
            return problem(id, -32602, "Too many subscriptions");
        }
        options
            .resource_subscriptions
            .retain(|v| old.contains_key(v));
        options.resources_list_changed &= peer.policy.resources;
        options.prompts_list_changed &= peer.policy.prompts;
        options
    } else {
        Filter {
            tools_list_changed: true,
            resources_list_changed: peer.policy.resources,
            prompts_list_changed: peer.policy.prompts,
            ..Default::default()
        }
    };
    let Some(ticket) = rpc::Ticket::take(s, &peer, id, p) else {
        return problem(id, -32600, "Subscription active").code(409);
    };
    let mut catalog = s.toolbox.lock().unwrap().revision();
    let mut templates = s.mcp.lock().unwrap().prompt_revision;
    let mut project = s.projects.lock().unwrap().revision(&peer.key());
    let id = id.clone();
    let (tx, answer) = Answer::stream();
    if peer.modern {
        let mut ack = json!({"notifications":interest});
        ack["_meta"][SUB] = id.clone();
        let _ = tx.try_send(Packet::Json(notify(
            "notifications/subscriptions/acknowledged",
            ack,
        )));
    }
    tokio::spawn(async move {
        let start = Instant::now();
        let s = &ticket.s;
        while start.elapsed() < Duration::from_secs(45) {
            tokio::select! {_=tx.closed()=>return,_=tokio::time::sleep(POLL)=>{}}
            if ticket.canceled() {
                return;
            }
            if !peer.authorized(s) || s.stopping.load(Ordering::Acquire) {
                break;
            }
            if !peer.modern {
                let hub = s.mcp.lock().unwrap();
                let Some(session) = hub.sessions.get(&peer.session) else {
                    break;
                };
                interest
                    .resource_subscriptions
                    .clone_from(&session.subscribed)
            }
            let tools = s.toolbox.lock().unwrap().revision();
            let prompts = s.mcp.lock().unwrap().prompt_revision;
            let send = |method, params| emit(&peer, &ticket, &tx, &id, method, params);
            if tools != catalog
                && interest.tools_list_changed
                && !send("notifications/tools/list_changed", json!({}))
            {
                break;
            }
            if prompts != templates
                && interest.prompts_list_changed
                && !send("notifications/prompts/list_changed", json!({}))
            {
                break;
            }
            catalog = tools;
            templates = prompts;
            let version = s.projects.lock().unwrap().revision(&peer.key());
            if version != project {
                project = version;
                let next = files(s, &peer);
                if next.keys().ne(old.keys())
                    && interest.resources_list_changed
                    && !send("notifications/resources/list_changed", json!({}))
                {
                    break;
                }
                for uri in &interest.resource_subscriptions {
                    if old.get(uri) != next.get(uri)
                        && !send("notifications/resources/updated", json!({"uri":uri}))
                    {
                        return;
                    }
                }
                old = next;
            }
        }
        if peer.modern {
            let mut final_value = json!({});
            final_value["_meta"][SUB] = id.clone();
            let _ = tx.try_send(Packet::Json(success(&id, final_value, true)));
        }
    });
    answer
}
