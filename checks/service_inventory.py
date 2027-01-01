"""Cross-check independent serde command definitions, roles and lost replies."""
from concurrent.futures import ThreadPoolExecutor
import http.client
import json
from pathlib import Path
import re
import socket
import sys
import tempfile
from urllib.parse import urlsplit
from server import Server, call

EXE = str(Path(sys.argv[1]).resolve())
ROUTE = "/control/v1/service-operators"
HOST = set("reveal client_target_decide client_target_halt script_decide script_disable "
           "action_decide action_reconcile action_disable trace_decide".split())
REALTIME = ("client_ws_", "socket_", "io_", "peer_", "mqtt_", "graphql_", "grpc_",
            "documents_", "compat_", "journey_")
TRUSTED = set("peer_permit compat_start compat_stop compat_play compat_ticket documents_check "
              "grpc_start grpc_stop grpc_play grpc_ticket graphql_run mqtt_start mqtt_stop mqtt_ticket "
              "mqtt_snapshot mqtt_restore mqtt_purge".split())


def commands():
    # The four queue/fixture operations use manual dispatch. All other service
    # handlers deserialize an action-tagged command, including direct host verbs.
    yield "queue", set(), set()
    yield "templates", {"name"}, {"name"}
    yield "intervene", {"id", "expected", "op", "text"}, {"id", "expected", "op"}
    yield "capture", {"id", "expected", "reviewed"}, {"id", "expected"}
    for path in sorted(Path("crates/cli/src/server").rglob("*.rs")):
        if "client" not in path.parts and "/custom/services" not in str(path):
            continue
        source = path.read_text()
        enums = re.findall(r'#\[serde\(tag = "action"[^\n]+\]\n(?:pub[^\n]*? )?enum \w+ \{(.*?)\n\}', source, re.S)
        assert len(enums) == source.count('#[serde(tag = "action"'), path
        for group in enums:
            variants = re.findall(r'(?:^    #\[serde\(rename = "([\w_]+)"\)\]\n)?^    (\w+)(?: \{([^}]*)\}|\(|,)', group, re.M)
            assert len(variants) == len(re.findall(r"^    \w+", group, re.M)), path
            for tag, variant, fields in variants:
                name = tag or re.sub(r"(?<!^)(?=[A-Z])", "_", variant).lower()
                args = re.findall(r'(?:#\[serde\((default[^\]]*)\)\]\s+)?(\w+): ([^,\n]+)', fields)
                required = {k for default, k, ty in args if not default and not ty.startswith("Option<")}
                if name == "client_exchange_rollback":
                    required.add("current")  # handler requires equality with Some(accepted draft)
                yield name, {k for _, k, _ in args}, required


def compare(entries, full):
    wire = list(commands())
    assert len(wire) == len({key for key, _, _ in wire}) == 206
    target = {k: (fields, required) for k, fields, required in wire
              if k not in HOST and (full or not k.startswith(REALTIME))}
    assert entries.keys() == target.keys(), sorted(entries.keys() ^ target.keys())
    for key, entry in entries.items():
        s = entry["inputSchema"]
        assert s["type"] == "object" and not s["additionalProperties"]
        assert (set(s["properties"]), set(s.get("required", []))) == target[key], key
        assert set(entry["example"]) == target[key][1], key
        assert entry["introduced"].startswith("M") and entry["effect"] and entry["scope"]
        assert entry["trusted_only"] == (key in TRUSTED)
        assert entry["outputSchema"]["type"] == "object" and entry["errorSchema"]["required"] == ["error"]
        assert set(entry["guards"]) <= target[key][0]
        assert entry["route"] == ROUTE and entry["tool"] == "service_" + key
        assert entry["limits"]["grant_calls"] == 512
        assert len(json.dumps(entry).encode()) < 24576


def exercise(server):
    def admin(command, status=200, **params):
        return call(server.control, ROUTE, server.owner, "POST", dict(command=command, **params), status)
    def grant(name, **params):
        return admin("grant", expected=admin("status")["revision"], name=name, ttl_seconds=60,
                     calls=2, review=False, **params)["revision"]

    full = admin("owner", operation={"action": "status"})["websocket"]
    offset, entries = 0, {}
    while offset is not None:
        page = admin("catalog", offset=offset, limit=16)
        assert page["schema"] == "antigem.operations/v1" and set(page["host"]) == HOST
        assert page["matched"] == page["total"] and len(page["operations"]) <= 16
        for entry in page["operations"]:
            assert entry["action"] not in entries
            entries[entry["action"]] = entry
        offset = page["next"]
    assert len(entries) == page["total"]
    compare(entries, full)
    try:
        compare({k: v for k, v in entries.items() if k != "git_restore"}, full)
    except AssertionError as error:
        assert "git_restore" in str(error)
    else:
        raise AssertionError("missing operation undetected")
    if "--json" in sys.argv:
        print(json.dumps(entries, sort_keys=True))
        return
    admin("catalog", 400, limit=17)
    admin("catalog", 400, offset=999)
    for action in HOST:
        admin("owner", 403, operation=dict(action=action))
    rev = grant("builder", preset="designer")
    args = dict(name="builder", generation=rev)
    admin("invoke", 403, **args, operation=dict(action="data_manage"))
    admin("invoke", 403, **args, operation=dict(action="sync_apply"))
    for action in TRUSTED:
        admin("invoke", 403, **args, operation=dict(action=action))
    for action in ("restore", "trace_purge", "data_migrate", "purge_uploads"):
        assert entries[action]["approval"]
    admin("grant", 400, expected=rev, name="invalid", scopes=["sync"], preset="inspector",
          calls=1, ttl_seconds=60, review=False)

    # Let the real server complete a file creation, then discard its entire
    # response before HTTP parsing. A second creation would hit a slot conflict.
    req = dict(**args, operation_id="create1", operation=dict(action="project_create", slot="shop"))
    address = urlsplit(server.control)
    conn = http.client.HTTPConnection(address.hostname, address.port, timeout=6)
    conn.request("POST", ROUTE, json.dumps(dict(command="invoke", **req)),
                 {**server.owner, "Content-Type": "application/json"})
    assert conn.sock.recv(1, socket.MSG_PEEK)
    conn.close()
    recovered = admin("invoke", **req)
    assert recovered["duplicate"] and recovered["receipt"]["status"] == 200
    assert admin("session", **args)["receipts"] == [recovered["receipt"]]
    assert admin("owner", operation=dict(action="project_open", slot="shop"))["summary"]["revision"] == 1
    admin("invoke", 409, **args, operation_id="create1", operation=dict(action="status"))
    assert admin("resolve", name="builder")["remaining"] == 1
    admin("invoke", **args, operation_id="last", operation=dict(action="status"))
    assert admin("invoke", **req) == recovered
    admin("invoke", 403, **args, operation=dict(action="status"))
    newer = grant("builder", preset="tester")
    admin("session", 403, **args)
    admin("invoke", 403, **req)
    assert not admin("session", name="builder", generation=newer)["receipts"]
    admin("invoke", 403, name="builder", generation=newer, operation=dict(action="project_save"))
    admin("invoke", 403, name="owner", generation=0, operation=dict(action="status"))
    # Race the same supplied operation ID under the owner envelope.
    def create(_):
        body = dict(command="owner", operation_id="once", operation=dict(action="project_create", slot="raced"))
        c = http.client.HTTPConnection(address.hostname, address.port, timeout=6)
        try:
            c.request("POST", ROUTE, json.dumps(body), {**server.owner, "Content-Type": "application/json"})
            response = c.getresponse()
            assert response.status in (200, 409)
            return json.loads(response.read())
        finally:
            c.close()
    with ThreadPoolExecutor(4) as pool:
        outcomes = list(pool.map(create, range(4)))
    assert sum(row.get("revision") == 1 for row in outcomes) == 1
    for row in outcomes:
        assert row.get("revision") == 1 or row.get("duplicate") or row["error"]["code"] == "operation_in_progress"
    assert admin("session", name="owner", generation=0, operation_id="once")["receipts"][0]["status"] == 200
    print("M63: 206 service actions,", len(entries), "enabled tools, 9 host controls. Schema parity, missing tool, lost reply, race and grant separation passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder, Server(EXE, "--services", "--service-root", folder) as s:
        exercise(s)
