"""Generate independent grpclib stubs, then compare their traffic with bare HTTP/2."""
import asyncio
from copy import deepcopy
import json
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit
from server import Server, call
from services import exe, cli, manage, inspect, project as legacy, item, expected
from service_behavior import install
from service_peers import until

clients = str(Path("target/protocol-clients").resolve())
sys.path.insert(0, clients)
from google.protobuf.descriptor_pb2 import FileDescriptorSet
from google.protobuf.compiler.plugin_pb2 import CodeGeneratorRequest, CodeGeneratorResponse
from grpc_tools import protoc
from grpclib.client import Channel
from grpclib.exceptions import GRPCError
from grpclib.const import Status
from h2.connection import H2Connection
from h2.events import DataReceived, TrailersReceived, StreamEnded

project = json.loads(Path("examples/service-grpc.json").read_text())
config = project["services"][0]["config"]
ctl = "/control/v1/service-grpc"


def generate(root):
    source = "crates/cli/src/server/custom/services/grpc"
    # Only this fixed file in the repository is ever compiled, in the test process.
    path = root / "local.pb"
    assert protoc.main(["protoc", "-I" + source, "--python_out=" + str(root),
                        "--descriptor_set_out=" + str(path), "station.proto"]) == 0
    raw = path.read_bytes()
    assert bytes(config["descriptor"]) == raw
    schema = FileDescriptorSet.FromString(raw)
    req = CodeGeneratorRequest(file_to_generate=["station.proto"], proto_file=schema.file)
    code = "import sys;sys.path.insert(0,sys.argv[1]);from grpclib.plugin.main import main;main()"
    output = subprocess.check_output([sys.executable, "-B", "-S", "-c", code, clients],
                                     input=req.SerializeToString(), timeout=10)
    stub, = CodeGeneratorResponse.FromString(output).file
    assert stub.name == "station_grpc.py"
    (root / stub.name).write_text(stub.content)
    sys.path.insert(0, str(root))


def op(s, name, status=200, expected=1, **params):
    if name != "status":
        params.update(service="station", expected=expected)
    return call(s.control, ctl, s.owner, "POST", dict(action="grpc_" + name, **params), status)


def listener(s):
    return op(s, "status")["profiles"][0]["listener"]


def lost_start(s, partial=False):
    url = urlsplit(s.control)
    body = json.dumps(dict(action="grpc_start", service="station", expected=1, key_id=1)).encode()
    head = (f"POST {ctl} HTTP/1.1\r\nHost: {url.netloc}\r\nConnection: close\r\n"
            f"Authorization: {s.owner['Authorization']}\r\nContent-Type: application/json\r\n"
            f"Content-Length: {len(body)}\r\n\r\n").encode()
    with socket.create_connection((url.hostname, url.port), timeout=3) as sock:
        sock.sendall(head + (body[:-1] if partial else body))
        if not partial:
            until(lambda: listener(s) is not None)


async def generated(s, login):
    from station_pb2 import Sample, ACTIVE
    from station_grpc import StationStub
    first = Sample(sequence=0, sensor="wind", mode=ACTIVE, readings=[-6, 1, 3],
                   labels={"unit": "km", "site": "Hill"}, note="हावा")
    second = Sample(sensor="temp", payload=b"\x00\xff", mode=71)
    meta = {"authorization": "Bearer " + login["ticket"], "x-station": "hill"}
    async with Channel("127.0.0.1", login["port"]) as channel:
        stub = StationStub(channel)
        try:
            await stub.Echo(first, metadata={"authorization": "Bearer wrong"})
            raise AssertionError("accepted the wrong ticket")
        except GRPCError as e:
            assert e.status == Status.UNAUTHENTICATED
        async with stub.Echo.open(metadata=meta) as stream:
            await stream.send_message(first, end=True)
            v = await stream.recv_message()
            assert v == first and v.HasField("sequence") and v.WhichOneof("detail") == "note"
            assert stream.initial_metadata["x-station"] == "hill"
        assert stream.trailing_metadata["x-received"] == "1"
        # Preserve an unknown field (number 99) as well as an open enum value.
        extra = Sample.FromString(second.SerializeToString() + b"\x98\x06\x07")
        assert await stub.Echo(extra, metadata=meta) == extra
        async with stub.Collect.open(metadata=meta) as stream:
            await stream.send_message(first)
            await stream.send_message(second, end=True)
            last = await stream.recv_message()
            assert last == second and not last.HasField("sequence")
            assert last.WhichOneof("detail") == "payload" and last.mode == 71
        assert stream.trailing_metadata["x-received"] == "2"
        assert await stub.Watch(first, metadata=meta) == [first] * 3
        async with stub.Chat.open(metadata=meta) as stream:
            await stream.send_message(first)
            assert await stream.recv_message() == first
            await stream.send_message(second, end=True)
            assert await stream.recv_message() == second
        try:
            async with stub.Echo.open(metadata={**meta, "x-final": "unavailable"}) as stream:
                await stream.send_message(first, end=True)
                assert await stream.recv_message() == first
            raise AssertionError("client missed nonzero final status")
        except GRPCError as e:
            assert e.status == Status.UNAVAILABLE and e.message == "fixture-unavailable"
        before = listener(s)["cancelled"]
        async with stub.Watch.open(metadata={**meta, "x-copies": "32"}) as stream:
            await stream.send_message(first, end=True)
            assert await stream.recv_message() == first
            await stream.cancel()
        for _ in range(100):
            if listener(s)["cancelled"] > before:
                break
            await asyncio.sleep(.015)
        assert listener(s)["cancelled"] > before
        assert await stub.Echo(first, metadata=meta) == first


def frame(data):
    return struct.pack(">BI", 0, len(data)) + data


def h2_cases(s, login):
    from station_pb2 import Sample
    port = login["port"]
    with socket.create_connection(("127.0.0.1", port), timeout=3) as sock:
        h = H2Connection()
        h.initiate_connection()
        sock.sendall(h.data_to_send())

        def send(data, name="Echo", headers=(), split=False):
            path = "/demo.v1.Station/" + name if not name.startswith("/") else name
            idx = h.get_next_available_stream_id()
            h.send_headers(idx, [(":method", "POST"), (":scheme", "http"),
                           (":authority", f"127.0.0.1:{port}"), (":path", path),
                           ("authorization", "Bearer " + login["ticket"]), ("te", "trailers"),
                           ("content-type", "application/grpc"), *headers])
            if split:
                h.send_data(idx, data[:2])
                data = data[2:]
            h.send_data(idx, data, end_stream=True)
            sock.sendall(h.data_to_send())
            return idx

        def read(idx, code=0, slow=None):
            status, result = None, bytearray()
            while True:
                chunk = sock.recv(65536)
                assert chunk
                for ev in h.receive_data(chunk):
                    if isinstance(ev, DataReceived):
                        if ev.stream_id == slow:
                            # Return connection credit only. This stream remains flow-controlled.
                            h.increment_flow_control_window(ev.flow_controlled_length)
                        else:
                            h.acknowledge_received_data(ev.flow_controlled_length, ev.stream_id)
                            if ev.stream_id == idx:
                                result.extend(ev.data)
                    if getattr(ev, "stream_id", 0) != idx:
                        continue
                    if isinstance(ev, TrailersReceived):
                        status = int(dict(ev.headers)[b"grpc-status"])
                    if isinstance(ev, StreamEnded):
                        assert status == code, (status, code)
                        return bytes(result)
                sock.sendall(h.data_to_send())

        tiny = frame(b"\x08\x00")
        assert read(send(tiny, split=True)) == tiny
        assert read(send(tiny + frame(b""), "Chat")) == tiny + frame(b"")
        for data, code in [(tiny[:-1], 3), (b"\x00\x00", 3), (tiny * 2, 3),
                           (frame(b"\x12\x01\xff"), 3), (b"\x01" + tiny[1:], 12),
                           (struct.pack(">BI", 0, 16385), 8), (frame(b"\x18\x01" * 257), 3)]:
            read(send(data), code)
        read(send(tiny, headers=[("grpc-encoding", "gzip")]), 12)
        read(send(tiny, "/grpc.reflection.v1.ServerReflection/ServerReflectionInfo"), 12)
        read(send(tiny, "Watch", [("grpc-timeout", "4m")]), 4)
        read(send(tiny, headers=[("grpc-timeout", "00q")]), 3)
        huge = frame(Sample(payload=b"w" * 15000).SerializeToString())
        slow = send(huge, "Watch", [("x-copies", "32")])
        time.sleep(.23)
        assert read(send(tiny), slow=slow) == tiny
        assert listener(s)["active"] == 1
        h.reset_stream(slow, error_code=8)
        sock.sendall(h.data_to_send())
        until(lambda: listener(s)["active"] == 0)
        assert read(send(tiny)) == tiny


def console(s, ready):
    sample = dict(sequence=0, sensor="hill", mode="ACTIVE", readings=[-4, 0], note="lab")
    plan = dict(method="Echo", tag="console", steps=[dict(message=sample, at_ms=0)],
                expect=[sample], copies=1, deadline_ms=2000)
    result = cli(ready, "POST", ctl, json.dumps(dict(action="grpc_play", service="station", expected=1, call=plan)))
    assert result["passed"] and result["replies"] == [sample]
    assert not op(s, "play", call=dict(plan, expect=[dict(sample, sequence=1)]))["passed"]
    assert op(s, "play", call=dict(plan, fail=True))["status"] == 14
    for bad in [dict(sample, payload="YQ=="), dict(sample, sensor=2), dict(sample, unexpected="x")]:
        op(s, "play", 400, call=dict(plan, steps=[dict(message=bad, at_ms=0)]))
    steps = [*plan["steps"], dict(at_ms=65, message={"sensor": "x"})]
    started = time.monotonic()
    assert op(s, "play", call=dict(plan, method="Chat", steps=steps, expect=[sample, {"sensor": "x"}]))["passed"]
    assert time.monotonic() - started >= .055
    assert op(s, "play", call=dict(plan, method="Collect", steps=steps, expect=[{"sensor": "x"}]))["passed"]
    assert op(s, "play", call=dict(plan, method="Watch", copies=3, expect=[sample]*3))["passed"]


def run():
    with Server(exe, "--services") as s:
        if not inspect(s)["websocket"]:
            manage(s, "preview", 400, expected=0, project=project)
            op(s, "status", 404)
            print("M57D: non-realtime build refused gRPC")
            return
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        generate(root)
        ready = root / "ready.json"
        with Server(exe, "--services", "--require-key", "--ready", str(ready)) as s:
            for name, wrong in [("reflection", True), ("compression", "gzip"), ("interval_ms", 0),
                                ("descriptor", "invalid"), ("descriptor", config["descriptor"][:-4]+[0]*4)]:
                broken = deepcopy(project)
                broken["services"][0]["config"][name] = wrong
                manage(s, "preview", 400, expected=0, project=broken)
            mixed = deepcopy(project)
            mixed["services"].extend(legacy["services"])
            install(s, mixed)
            assert call(s.data, item, s.test) == expected
            assert listener(s) is None
            call(s.control, ctl, s.test, "POST", dict(action="grpc_status"), 401)
            op(s, "start", 409, expected=0, key_id=1)
            op(s, "start", 403, key_id=99)
            lost_start(s, True)
            assert listener(s) is None
            lost_start(s)
            assert op(s, "start", key_id=1) == listener(s)
            login = op(s, "ticket")
            assert login["ticket"] not in json.dumps(op(s, "status"))
            asyncio.run(asyncio.wait_for(generated(s, login), timeout=12))
            h2_cases(s, login)
            console(s, ready)
            assert op(s, "stop")["closed"]
            assert listener(s) is None
            grant = s.issue(label="other", scopes=["service"], ttl_seconds=60)
            op(s, "start", key_id=grant["id"])
            assert op(s, "ticket")["ticket"] != login["ticket"]
            call(s.control, "/control/v1/keys/" + str(grant["id"]), s.owner, "DELETE")
            until(lambda: listener(s) is None)
            op(s, "start", key_id=1)
            assert call(s.data, item, s.test) == expected
            ticket = op(s, "ticket")
            with socket.create_connection(("127.0.0.1", ticket["port"]), timeout=3) as sock:
                h = H2Connection()
                h.initiate_connection()
                h.send_headers(1, [(":method", "POST"), (":scheme", "http"),
                                   (":authority", f"127.0.0.1:{ticket['port']}"),
                                   (":path", "/demo.v1.Station/Chat"),
                                   ("authorization", "Bearer " + ticket["ticket"]),
                                   ("te", "trailers"), ("content-type", "application/grpc")])
                h.send_data(1, frame(b""))
                sock.sendall(h.data_to_send())
                until(lambda: listener(s)["active"] == 1)
                manage(s, "drain", expected=1)
                try:
                    while sock.recv(65536):
                        pass
                except ConnectionResetError:
                    pass
            install(s, legacy)
            assert not op(s, "status")["profiles"]
            assert call(s.data, item, s.test) == expected
    print("M57D: generated grpclib 0.4.9 all four shapes, typed console, trailers, deadlines, flow control, cancellation and HTTP recovery passed")


if __name__ == "__main__":
    run()
