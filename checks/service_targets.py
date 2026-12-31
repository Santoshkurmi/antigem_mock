"""Pinned, independently observed disposable HTTP and HTTPS targets. No DNS."""
import base64
from contextlib import contextmanager
import http.server as web
import json
import os
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import tempfile
from threading import Thread, Event
import time
from server import Server,call
from service_client import client,wait,raw

exe=str(Path(sys.argv[1]).resolve())
secret="fixture-proof-983"
cookie="fixture-jar-139"


def config(ident,port,**extra):
    return dict(dict(id=ident,kind="fixture",transport="http",address="127.0.0.1",host="127.0.0.1",port=port,methods=["GET"],
        paths=["/read","/redirect","/slow","/reflect"],effect="read",data="synthetic",per_second=40,calls=24,
        ttl_seconds=180,operators=["owner","helper"],capture=True),**extra)


class Peer(web.BaseHTTPRequestHandler):
    def log_message(self,*_):
        pass

    def do_GET(self):
        body=self.rfile.read(int(self.headers.get("Content-Length",0)))
        self.server.seen.append((self.path,self.headers,body,self.command))
        self.connection.settimeout(3)
        if self.path=="/lost":
            self.connection.shutdown(socket.SHUT_RDWR)
            return
        self.send_response(307 if self.path=="/redirect" else 200)
        if self.path=="/redirect":
            self.send_header("Location",self.server.other)
        answer=self.headers["Authorization"].encode() if self.path=="/reflect" else (body or b'{"result":12}')
        if self.path!="/slow":
            self.send_header("Content-Length",str(len(answer)))
        self.send_header("Content-Type","application/json")
        self.send_header("Set-Cookie","untrusted=never-forward; Path=/")
        self.end_headers()
        if self.path=="/slow":
            try:
                self.wfile.write(b"start")
                self.wfile.flush()
                if not self.connection.recv(1):
                    self.server.ended.set()
            except ConnectionError:
                self.server.ended.set()
            return
        self.wfile.write(answer)

    do_POST=do_GET


@contextmanager
def listen(ssl_context=None):
    class TestServer(web.ThreadingHTTPServer):
        accepted=0
        def get_request(self):
            result=super().get_request()
            self.accepted+=1
            return result

        # Avoid even a reverse name lookup for an address chosen by this test.
        def server_bind(self):
            super(web.HTTPServer,self).server_bind()
            self.server_name,self.server_port=self.server_address

    with TestServer(("127.0.0.1",0),Peer) as http:
        http.seen=[]
        http.ended=Event()
        if ssl_context:
            http.socket=ssl_context.wrap_socket(http.socket,server_side=True)
        worker=Thread(target=http.serve_forever,daemon=True)
        worker.start()
        try:
            yield http
        finally:
            http.shutdown()
            worker.join()


def certificate(folder):
    def openssl(*args):
        return subprocess.check_output(["openssl",*args],cwd=folder,stderr=subprocess.DEVNULL,timeout=10)
    for ca in ["root","other"]:
        openssl("req","-x509","-newkey","ec","-pkeyopt","ec_paramgen_curve:P-256","-nodes",
                "-subj","/CN=Temporary Fixture "+ca,"-days","1","-keyout",ca+".key","-out",ca+".pem",
                "-addext","basicConstraints=critical,CA:TRUE","-addext","keyUsage=critical,keyCertSign,cRLSign")
    openssl("req","-newkey","ec","-pkeyopt","ec_paramgen_curve:P-256","-nodes","-subj","/CN=api.example.test",
            "-keyout","server.key","-out","server.csr")
    (folder/"usage.txt").write_text("subjectAltName=DNS:api.example.test\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n")
    openssl("x509","-req","-in","server.csr","-CA","root.pem","-CAkey","root.key","-CAcreateserial",
            "-out","server.pem","-days","1","-extfile","usage.txt")
    context=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(folder/"server.pem",folder/"server.key")
    return context,[base64.b64encode(openssl("x509","-in",ca+".pem","-outform","DER")).decode() for ca in ["root","other"]]


def write(path,profiles):
    path.write_text(json.dumps(dict(schema="antigem.targets/v1",targets=profiles)))
    path.chmod(0o600)


def denied(*args):
    with tempfile.TemporaryDirectory() as folder:
        proc=subprocess.run([exe,"serve",*args],cwd=folder,capture_output=True,timeout=4)
        assert proc.returncode!=0 and not proc.stdout and secret.encode() not in proc.stderr


def op(s,action,status=200,**params):
    result=client(s,"target_"+action,status,**params)
    assert not any(k in json.dumps(result) for k in [secret,cookie,s.keys["owner"],s.keys["test"],"never-forward"])
    return result


def approve(s,profile,**extra):
    ticket=op(s,"request",profile=profile,**extra)
    assert ticket["state"]=="pending"
    decision=op(s,"decide",id=ticket["id"],allow=True)
    assert decision["state"]=="approved"
    op(s,"decide",409,id=ticket["id"],allow=True)
    return ticket["id"]


def request(s,grant,path="/read",method="GET",capture=False,**arguments):
    spec=dict(grant=grant,request=dict(url=path,method=method,**arguments),capture=capture)
    plan=op(s,"preview",**spec)
    assert plan["preview"]["target"]==path or plan["preview"]["url"]==path
    claim=dict(reviewed=plan["review"],**spec)
    job=op(s,"send",**claim)
    op(s,"send",409,**claim)
    return job


def result(s,job):
    return wait(lambda:op(s,"result",id=job["id"]),lambda r:r["state"]!="pending")


def delegated(s,peer):
    def cmd(command,status=200,**args):
        return call(s.control,"/control/v1/service-operators",s.owner,"POST",dict(command=command,**args),status)
    revision=cmd("status")["revision"]
    grant=cmd("grant",expected=revision,name="helper",ttl_seconds=100,calls=50,scopes=["read","test","state"],review=False)
    def invoke(action,code=200,**args):
        return cmd("invoke",code,name="helper",generation=grant["revision"],operation=dict(action="client_target_"+action,**args))
    ticket=invoke("request",profile="local")
    invoke("decide",403,id=ticket["id"],allow=True)
    invoke("halt",403)
    op(s,"decide",id=ticket["id"],allow=True)
    grant_id=ticket["id"]
    args=dict(grant=grant_id,request=dict(url="/slow",method="GET"))
    op(s,"preview",409,**args)
    preview=invoke("preview",**args)
    peer.ended.clear()
    running=invoke("send",reviewed=preview["review"],**args)
    wait(lambda:invoke("result",id=running["id"]),lambda r:r["progress"]["bytes"]==5)
    cmd("revoke",name="helper",expected=cmd("status")["revision"])
    assert peer.ended.wait(2)
    invoke("status",403)
    assert next(t for t in op(s,"status")["tickets"] if t["id"]==grant_id)["state"]=="revoked"


def exercise(s,local,https,forbidden,tls):
    state=op(s,"status")
    assert state["tls"]==tls and state["outside"] is False
    assert "ca_der" not in str(state)
    call(s.data,"/services/v1/missing/unknown",s.test,expected=404)
    assert not local.seen and not https.seen
    op(s,"request",403,profile="unknown")
    op(s,"preview",409,grant=0,request=dict(method="GET",url="/read"))
    refused=op(s,"request",profile="local")
    op(s,"decide",id=refused["id"],allow=False)
    op(s,"preview",409,grant=refused["id"],request=dict(method="GET",url="/read"))
    grant=approve(s,"local")
    req=dict(method="GET",url="/read")
    for invalid in [dict(req,url="/wrong"),dict(req,method="POST"),dict(req,url="/read?token=abc"),
                  dict(req,url=s.control+"/read"),dict(req,url="http://localhost/read"),dict(req,url="/read/../wrong"),
                  dict(req,url="//read"),dict(req,url="/%72ead"),dict(req,headers=[["X-Forwarded-For","else"]]),
                  dict(req,headers=[["X-Mock-Run","other"]]),dict(req,auth=dict(kind="bearer",value="manual")),
                  dict(req,cookies=[["sample","caller"]]),dict(req,key_id=1),dict(req,keep=True)]:
        op(s,"preview",403,grant=grant,request=invalid)
    op(s,"preview",403,grant=grant,request=req,capture=True)
    preview=op(s,"preview",grant=grant,request=req)
    assert preview["effect"]=="read" and preview["profile"]["origin"]==f"http://127.0.0.1:{local.server_port}"
    assert preview["preview"]["cookies"]=="[host cookie]"
    op(s,"send",409,grant=grant,request=dict(req,url="/redirect"),reviewed=preview["review"])
    op(s,"send",409,grant=grant,request=req,reviewed=preview["review"])
    assert not local.seen
    first=request(s,grant)
    assert json.loads(raw(result(s,first)))=={"result":12}
    assert "base64" not in op(s,"result",id=first["id"])
    assert local.seen[-1][1]["Cookie"]=="case="+cookie
    assert local.seen[-1][1]["Authorization"]=="Bearer "+secret
    assert result(s,request(s,grant,"/reflect"))["redacted"]
    redirect=result(s,request(s,grant,"/redirect"))
    assert redirect["status"]==307 and redirect["state"]=="redirect_denied" and "base64" not in redirect
    assert not forbidden.seen and forbidden.accepted==0
    retention=approve(s,"local",capture_for=grant)
    saved=request(s,grant,capture=True)
    assert raw(result(s,saved))==raw(op(s,"result",id=saved["id"]))
    op(s,"revoke",id=retention)
    assert "base64" not in op(s,"result",id=saved["id"])
    assert not any("never-forward" in str(r[1]) for r in local.seen)
    local.ended.clear()
    slow=request(s,grant,"/slow")
    wait(lambda:op(s,"result",id=slow["id"]),lambda r:r["progress"]["bytes"]==5)
    assert op(s,"stop")["stopped"]==[slow["id"]]
    assert local.ended.wait(2) and result(s,slow)["state"]=="cancelled"
    preview=op(s,"preview",grant=grant,request=req)
    op(s,"revoke",id=grant)
    op(s,"send",409,grant=grant,request=req,reviewed=preview["review"])
    write=approve(s,"write")
    body=dict(kind="json",value={"order":"x7"})
    lost=result(s,request(s,write,"/lost","POST",body=body))
    assert lost["uncertain"] and lost["sent"]
    assert sum(row[0]=="/lost" for row in local.seen)==1
    assert json.loads(local.seen[-1][2])==body["value"]
    assert not local.seen[-1][1].get("cookie") and not local.seen[-1][1].get("authorization")
    op(s,"preview",429,grant=write,request=dict(method="POST",url="/lost",body=body))
    op(s,"revoke",id=write)
    limited=approve(s,"limited")
    assert result(s,request(s,limited))["sequence"]==1
    plan=op(s,"preview",grant=limited,request=req)
    op(s,"send",429,grant=limited,request=req,reviewed=plan["review"])
    op(s,"revoke",id=limited)
    short=approve(s,"short")
    token=op(s,"preview",grant=short,request=req)
    time.sleep(1.08)
    op(s,"send",409,grant=short,request=req,reviewed=token["review"])
    delegated(s,local)
    if tls:
        for profile in ["badname","badroot"]:
            key=approve(s,profile)
            invalid=result(s,request(s,key))
            assert invalid["state"]=="target_tls_failed" and not invalid["sent"]
            op(s,"revoke",id=key)
        assert not https.seen
        key=approve(s,"secure")
        name=f"api.example.test:{https.server_port}"
        real=result(s,request(s,key,"https://"+name+"/read"))
        assert real["state"]=="complete" and real["status"]==200,real
        assert json.loads(raw(real))=={"result":12}
        assert https.seen[0][1]["Host"]==name and https.seen[0][1]["Authorization"]=="Bearer "+secret
        https.ended.clear()
        slow=request(s,key,"/slow")
        wait(lambda:op(s,"result",id=slow["id"]),lambda r:r["progress"]["bytes"]==5)
        op(s,"revoke",id=key)
        assert https.ended.wait(2) and result(s,slow)["state"]=="revoked"
    first=approve(s,"local")
    second=approve(s,"write")
    third=op(s,"request",profile="local",capture_for=first)["id"]
    local.ended.clear()
    job=request(s,first,"/slow")
    wait(lambda:op(s,"result",id=job["id"]),lambda r:r["progress"]["bytes"]==5)
    assert set(op(s,"halt")["revoked"])=={first,second,third}
    assert local.ended.wait(2) and result(s,job)["state"]=="revoked"
    op(s,"decide",409,id=third,allow=True)
    stopped=op(s,"status")
    assert all(t["state"] in ("expired","revoked","denied") for t in stopped["tickets"])
    assert not stopped["running"] and len(stopped["receipts"])>=7
    assert "x7" not in str(stopped)
    assert not forbidden.seen and forbidden.accepted==0


def main():
    tls="--without-development" not in sys.argv
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        path=root/"targets.json"
        context,roots=certificate(root)
        with listen() as local,listen(context) as https,listen() as forbidden:
            local.other=f"http://127.0.0.1:{forbidden.server_port}/forbidden"
            os.environ["HTTP_PROXY"]=local.other
            os.environ["HTTPS_PROXY"]=local.other
            targets=[config("local",local.server_port,bearer=secret,cookie=["case",cookie]),
                     config("write",local.server_port,calls=1,paths=["/lost"],methods=["POST"],effect="write"),
                     config("limited",local.server_port,per_second=1),config("short",local.server_port,ttl_seconds=1)]
            args=["--services","--client-targets",str(path)]
            for bad in [dict(address="192.0.2.1"),dict(host="other"),dict(address="169.254.169.254"),
                        dict(methods=["POST"]),dict(paths=["/control/v1/keys"]),dict(paths=["/read/.."]),
                        dict(data="personal"),dict(calls=0),dict(bearer="mock-test-synthetic")]:
                write(path,[dict(targets[0],**bad)])
                denied(*args)
            write(path,targets)
            denied("--client-targets",str(path))
            denied("--services","--client-peer-capture")
            denied(*args,"--client-peer",str(local.server_port))
            path.chmod(0o644)
            denied(*args)
            path.chmod(0o600)
            link=root/"link"
            link.symlink_to(path)
            denied("--services","--client-targets",str(link))
            secure=config("secure",https.server_port,host="api.example.test",transport="https",kind="development",
                          ca_der=roots[0],bearer=secret)
            write(path,targets+[secure])
            denied(*args)
            if tls:
                args+=["--allow-development"]
                write(path,targets+[secure,dict(secure,id="badname",host="other.example.test"),dict(secure,id="badroot",ca_der=roots[1])])
            else:
                denied(*args,"--allow-development")
                write(path,targets)
            with Server(exe,*args) as s:
                exercise(s,local,https,forbidden,tls)
            assert not forbidden.seen and forbidden.accepted==0
    print("M54C: reviewed profiles, scoped targets, capture, rate, expiry, no redirects, no retry, cancellation and revocation passed, TLS =",tls)


if __name__=="__main__":
    main()
