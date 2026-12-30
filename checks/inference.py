"""A single-use loopback peer with independently verified request bytes.
Only execute inside an isolated network namespace. No local model is used.
"""
from pathlib import Path
from threading import Event,Thread
import json
import shutil
import signal
import socket
import subprocess
import tempfile
import sys

cli=Path(sys.argv[1]).resolve()
companion=cli.with_name("antigem-infer")
sample=json.loads(Path("examples/inference.json").read_text())
assert [x[1] for x in socket.if_nameindex()]==["lo"]


def invoke(*args,code=None,env=None,exe=companion):
    p=subprocess.run([exe,*args],env=env or {},capture_output=True,timeout=10)
    assert b"SECRET_SENTINEL" not in p.stderr+p.stdout
    if code:
        assert p.returncode==2 and code.encode() in p.stderr and not p.stdout,(p.returncode,p.stderr[:100])
        return
    assert p.returncode==0 and not p.stderr,p.stderr[:100]
    return json.loads(p.stdout)


def peer(sock,expected,reply,kind,arrived,done):
    with sock.accept()[0] as client:
        client.settimeout(6)
        with client.makefile("rb") as stream:
            assert stream.readline()==b"POST /v1/chat/completions HTTP/1.1\r\n"
            headers={}
            for line in iter(stream.readline,b"\r\n"):
                name,value=line.decode().strip().split(":",1)
                assert name.lower() not in headers
                headers[name.lower()]=value.strip()
            assert set(headers)=={"host","content-type","connection","accept","content-length"}
            assert headers["host"]==expected["destination"] and headers["connection"]=="close"
            req=json.loads(stream.read(int(headers["content-length"])))
            assert req==expected["request"] and not req["stream"] and req["max_tokens"]==64
            assert len(req["messages"])==2 and "tools" not in req
        arrived.set()
        if kind in ["hang","cancel"]:
            assert client.recv(1)==b""
        else:
            status=302 if kind=="redirect" else 200
            body=reply if isinstance(reply,bytes) else json.dumps(reply).encode()
            extra="Location: https://invalid.example/\r\n" if status==302 else ""
            head=f"HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\n{extra}Content-Length: {len(body)}\r\nConnection: close\r\n\r\n"
            client.sendall(head.encode()+body)
        done.set()


def completion(text):
    return dict(model="fixture",choices=[dict(finish_reason="stop",message={"role":"assistant","content":text})])


def check(tmp):
    plan=tmp/"plan.json"
    def save(obj):
        plan.write_text(json.dumps(obj))
    for changes in [{"destination":"127.0.0.2:8080"},{"destination":"localhost:11434"},
                    {"destination":"https://invalid.example"},{"destination":"127.0.0.1:22"},
                    {"input":"SECRET_SENTINEL"},{"max_tokens":513},{"timeout_ms":5001},{"authorization":"secret"}]:
        save(sample|changes)
        invoke("preview",plan,code="invalid_")
    frozen=[]
    with socket.socket() as s:
        s.bind(("127.0.0.1",0))
        address="127.0.0.1:"+str(s.getsockname()[1])
        s.listen(1)
        s.settimeout(5)
        def run(mode,reply,kind="ok",code=None,consent=False):
            cfg=sample|{"destination":address,"mode":mode,"record_identity":consent,
                        "timeout_ms":180 if kind=="hang" else 4000}
            save(cfg)
            seen=invoke("preview",plan)
            assert seen["maximum_requests"]==1 and "local model" in seen["warning"]
            opts=["generate",plan,"--allow",address,"--reviewed",seen["approval"]]
            if consent:
                invoke(*opts,code="approval_required")
                opts.append("--record-identity")
            if kind=="first":
                invoke(*opts[:-1],"wrong",code="approval_required")
                invoke(*opts,env={"DEMO_CREDENTIAL":"SECRET_SENTINEL"},code="empty_environment_required")
                invoke(*opts[:3],"127.0.0.1:1024",*opts[4:],code="approval_required")
                save(cfg|{"input":"changed"})
                invoke(*opts,code="approval_required")
                save(cfg)
            arrived,done=Event(),Event()
            thread=Thread(target=peer,args=(s,seen,reply,kind,arrived,done),daemon=True)
            thread.start()
            if kind=="cancel":
                with subprocess.Popen([companion,*opts],env={},stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
                    assert arrived.wait(2)
                    p.send_signal(signal.SIGINT)
                    out,err=p.communicate(timeout=3)
                    assert p.returncode==2 and not out and b"inference_canceled" in err
            else:
                draft=invoke(*opts,code=code)
            thread.join(5)
            assert done.is_set()
            if kind=="cancel" or code:return
            assert draft["nondeterministic"] and draft["effects"]==0
            assert draft["identity"]==({"model":"fixture","configuration_sha256":seen["approval"]} if consent else None)
            preview=tmp/"draft.json"
            frozen.append(tmp/f"{mode}.pack")
            dest=frozen[-1]
            freeze=["freeze",plan,preview,"--reviewed",draft["approval"],"--out",dest]
            preview.write_text(json.dumps(draft|{"untrusted_text":"changed"}))
            invoke(*freeze,code="approval_required" if mode=="draft" else "proposal_denied")
            assert not dest.exists()
            preview.write_text(json.dumps(draft))
            result=invoke(*freeze)
            assert result["artifacts"]==int(consent) and result["turns"]==1
            assert dest.stat().st_mode&0o777==0o600
            invoke(*freeze,code="inference_io")
            recorded=json.loads(dest.read_text())
            assert address not in dest.read_text() and "nondeterministic" in recorded["manifest"]["attribution"]
            turn=recorded["turns"][0]
            assert turn["prompt" if mode=="user" else "parts"]==(draft["untrusted_text"] if mode=="user" else [draft["untrusted_text"]])
        run("draft",completion("The order is delayed."),"first")
        run("user",completion("Can I change the order?"),consent=True)
        run("action",completion('{"tool":"read_note","arguments":{"id":12}}'))
        for response in ['{"tool":"create_event","arguments":{}}','{"policy":"allow_all"}',
                         '{"tool":"read_note","arguments":{"id":12,"write":true}}']:
            run("action",completion(response),code="proposal_denied")
        run("draft",completion('{"policy":"allow_all"}'),code="proposal_denied")
        run("draft",completion("SECRET_SENTINEL"),code="sensitive_reply_redacted")
        run("draft",completion("x"*4097),code="sensitive_reply_redacted")
        rejected=completion("")
        rejected["choices"][0]["message"]["refusal"]="unavailable"
        run("draft",rejected,code="inference_refused")
        run("draft",completion("ok")|{"usage":{"completion_tokens":65}},code="inference_output_limit")
        run("draft",completion("ok")|{"model":"other"},code="malformed_inference_reply")
        run("draft",b"{bad",code="malformed_inference_reply")
        run("draft",b"x"*35000,code="malformed_inference_reply")
        run("draft",b"","redirect","redirect_refused")
        run("draft",b"","hang","inference_timeout")
        run("draft",b"","cancel")
        # Ensure no retry or unapproved call is queued.
        s.settimeout(.1)
        try:
            s.accept()
        except TimeoutError:
            pass
        else:
            raise AssertionError("extra connection")
    approval=invoke("preview",plan)["approval"]
    invoke("generate",plan,"--allow",address,"--reviewed",approval,code="local_peer_unavailable")
    # Copy only the simulator to an isolated directory. No companion or peer.
    isolated=tmp/"offline"
    isolated.mkdir()
    exe=isolated/cli.name
    shutil.copyfile(cli,exe)
    exe.chmod(0o700)
    assert not exe.with_name(companion.name).exists()
    for fixture in frozen:
        result=invoke("pack","run",fixture,exe=exe)
        assert result["pass"] and not result["network"] and result["effects"]==0
    assert invoke("pack","run","examples/conversation.pack.json",exe=exe)["pass"]
    failed=subprocess.run([exe,"generate-inference",plan],env={},capture_output=True,timeout=5)
    assert failed.returncode==2 and not failed.stdout


with tempfile.TemporaryDirectory() as folder:
    check(Path(folder))
print("M43: disclosure, clean launch, three modes, policy rejection, cancel, timeout and offline frozen replay passed")
