"""Trusted ephemeral certificate, independent HTTP/1.1 and HTTP/2, and recovery."""
from copy import deepcopy
from email.parser import BytesParser
from email import policy
import gzip
import http.client
import json
from pathlib import Path
import socket
import ssl
import sys
import tempfile
from urllib.parse import urlsplit

from server import Server, call
from services import exe, manage, inspect, cli, project as legacy, item, expected
from service_behavior import install
from service_peers import until
sys.path.insert(0, str(Path("target/protocol-clients").resolve()))
from h2.connection import H2Connection
from h2.events import StreamEnded, DataReceived, ResponseReceived

project = json.loads(Path("examples/service-compat.json").read_text())
config = project["services"][0]["config"]
body = config["representation"].encode()
ctl = "/control/v1/service-compat"
host = "127.0.0.1"


def op(s, name, status=200, revision=1, **args):
    if name != "status":
        args.update(service="web", expected=revision)
    return call(s.control,ctl,s.owner,"POST",dict(action="compat_"+name,**args),status)


def status(s):
    return op(s,"status")["profiles"][0]["listener"]


def trust(login, protocols):
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.load_verify_locations(cadata=login["certificate"])
    ctx.set_alpn_protocols(protocols)
    return ctx


def http1(login):
    ctx = trust(login,["http/1.1"])
    allowed = "http://127.0.0.1:8501"

    def check(code, method="GET", target="/fixture", data=None, headers=None, auth=True):
        c = http.client.HTTPSConnection(host,login["port"],context=ctx,timeout=3)
        try:
            c.connect()
            assert c.sock.selected_alpn_protocol()=="http/1.1" and c.sock.version()=="TLSv1.3"
            h = {"Authorization":"Bearer "+login["ticket"]} if auth else {}
            h.update(headers or {})
            c.request(method,target,data,h)
            r=c.getresponse()
            value=r.read()
            assert r.status==code,(r.status,code,method,target)
            return r.headers,value
        finally:
            c.close()

    head, content = check(200)
    assert content==body and head["X-Protocol"]=="http/1.1"
    assert "private, max-age=30"==head["Cache-Control"] and head["X-Sample-Cookie"]=="absent"
    cookie = head["Set-Cookie"]
    assert "Secure" in cookie and "HttpOnly" in cookie
    assert check(200,headers={"Cookie":cookie.split(";")[0]})[0]["X-Sample-Cookie"]=="present"
    etag = head["ETag"]
    h, empty = check(200,"HEAD")
    assert int(h["Content-Length"])==len(body) and not empty and h["ETag"]==etag
    assert not check(304,headers={"If-None-Match":"W/"+etag})[1]
    check(412,"PUT",headers={"If-Match":'"old"'})
    check(412,"POST",headers={"If-None-Match":"*"})
    check(200,"PATCH",headers={"If-Match":etag})
    for spec, wanted in [("0-0",body[:1]),("-4",body[-4:]),("2-",body[2:]),("1-999",body[1:])]:
        h,v = check(206,headers={"Range":"bytes="+spec,"If-Range":etag})
        assert v==wanted and h["Content-Range"].endswith("/"+str(len(body)))
    for spec in [str(len(body))+"-","3-2","-0","0-1,3-4","99999999999999999999999-"]:
        assert check(416,headers={"Range":"bytes="+spec})[0]["Content-Range"]=="bytes */"+str(len(body))
    assert check(200,headers={"If-Range":'"stale"',"Range":"bytes=1-2"})[1]==body
    compressed,z = check(200,headers={"Accept-Encoding":"gzip"})
    assert gzip.decompress(z)==body and compressed["ETag"]!=etag
    assert check(200,headers={"Accept-Encoding":"gzip;q=0"})[1]==body
    assert check(200,"POST",data=gzip.compress(body),headers={"Content-Encoding":"gzip"})[0]["X-Input-Bytes"]==str(len(body))
    check(413,"POST",data=gzip.compress(b"x"*32769),headers={"Content-Encoding":"gzip"})
    check(413,"POST",data=b"x"*32769)
    check(400,"POST",data=b"bad",headers={"Content-Encoding":"gzip"})
    check(415,"POST",data=b"a",headers={"Content-Type":"text/plain; charset=latin1"})
    check(400,"POST",data=b"\xff")
    for method in ["PUT","DELETE","REPORT","PROPFIND"]:
        assert check(200,method)[1]==body
    for method in ["TRACE","CONNECT","TRACK","PURGE"]:
        assert "REPORT" in check(405,method)[0]["Allow"]
    check(400,"POST",headers={"X-HTTP-Method-Override":"DELETE"})
    check(401,auth=False)
    check(404,target="/control/v1/keys")
    check(421,headers={"Host":"outside.invalid"})
    assert check(307,"POST","/redirect")[0]["Location"]=="/fixture"
    h,v = check(200,target="/parts")
    msg = BytesParser(policy=policy.default).parsebytes(("Content-Type: "+h["Content-Type"]+"\r\n\r\n").encode()+v)
    a,b = msg.iter_parts()
    assert a.get_payload(decode=True)==body and json.loads(b.get_payload(decode=True))=={"part":2}
    assert check(200,target="/broken")[1]==b"{"
    preflight={"Origin":allowed,"Access-Control-Request-Method":"REPORT","Access-Control-Request-Headers":"authorization"}
    assert check(204,"OPTIONS",headers=preflight,auth=False)[0]["Access-Control-Allow-Origin"]==allowed
    for k,v in [("Origin","https://example.invalid"),("Access-Control-Request-Method","TRACE"),("Access-Control-Request-Headers","x-private")]:
        assert not check(403,"OPTIONS",headers={**preflight,k:v},auth=False)[0].get("Access-Control-Allow-Methods")
    check(403,headers={"Origin":"null"})


def http2(s,login):
    ctx = trust(login,["h2","http/1.1"])
    with socket.create_connection((host,login["port"]),timeout=4) as tcp, ctx.wrap_socket(tcp,server_hostname=host) as sock:
        assert sock.selected_alpn_protocol()=="h2"
        h = H2Connection()
        h.initiate_connection()
        sock.sendall(h.data_to_send())

        def get(path):
            idx=h.get_next_available_stream_id()
            h.send_headers(idx,[(":method","GET"),(":scheme","https"),(":authority",f"{host}:{login['port']}"),
                                (":path",path),("authorization","Bearer "+login["ticket"])],end_stream=True)
            sock.sendall(h.data_to_send())
            return idx

        slow=get("/slow")
        def read(idx,first=False):
            data=bytearray()
            while True:
                raw=sock.recv(65536)
                assert raw
                for ev in h.receive_data(raw):
                    if isinstance(ev, DataReceived):
                        h.acknowledge_received_data(ev.flow_controlled_length,ev.stream_id)
                        if ev.stream_id==idx:
                            data.extend(ev.data)
                            if first:return bytes(data)
                    if isinstance(ev, ResponseReceived) and ev.stream_id==idx:
                        headers=dict(ev.headers)
                        assert headers[b":status"]==b"200" and headers[b"x-protocol"]==b"h2"
                    if isinstance(ev,StreamEnded) and ev.stream_id==idx:
                        return bytes(data)
                sock.sendall(h.data_to_send())
        assert read(slow,True).startswith(b"w")
        assert read(get("/fixture"))==body
        assert status(s)["transfers"]==1
        h.reset_stream(slow,error_code=8)
        sock.sendall(h.data_to_send())
        until(lambda:status(s)["cancelled"]>=1 and status(s)["transfers"]==0)
        assert read(get("/fixture"))==body


def reject(port,ctx):
    with socket.create_connection((host,port),timeout=3) as tcp:
        try:
            with ctx.wrap_socket(tcp,server_hostname=host) as peer:
                assert peer.recv(100)==b""
        except (ssl.SSLError,ConnectionResetError):
            return


def lost_start(s,complete=True):
    target=urlsplit(s.control)
    data=json.dumps(dict(action="compat_start",service="web",expected=1,key_id=1,origin_port=8501)).encode()
    head=(f"POST {ctl} HTTP/1.1\r\nHost: {target.netloc}\r\nConnection: close\r\n"
          f"Authorization: {s.owner['Authorization']}\r\nContent-Type: application/json\r\n"
          f"Content-Length: {len(data)}\r\n\r\n").encode()
    with socket.create_connection((host,target.port),timeout=3) as sock:
        sock.sendall(head+(data if complete else data[:-5]))
        if complete:
            until(lambda:status(s) is not None)
        else:
            sock.shutdown(socket.SHUT_WR)
            assert not sock.recv(512).startswith(b"HTTP/1.1 200")


def run():
    with tempfile.TemporaryDirectory() as folder:
        ready=Path(folder)/"ready.json"
        with Server(exe,"--services","--ready",str(ready)) as s:
            if not inspect(s)["websocket"]:
                manage(s,"preview",400,expected=0,project=project)
                op(s,"status",404)
                print("M57F: non-realtime build refused HTTPS service")
                return
            mixed=deepcopy(project)
            mixed["services"].extend(legacy["services"])
            for field,value in [("extensions",["GET"]),("extensions",["TRACE"]),("extensions",["CONNECT"]),
                                ("extensions",["A","A"]),("max_age",999),("protocol","http3")]:
                bad=deepcopy(mixed)
                bad["services"][0]["config"][field]=value
                manage(s,"preview",400,expected=0,project=bad)
            install(s,mixed)
            assert call(s.data,item,s.test)==expected
            op(s,"start",409,revision=0,key_id=1)
            op(s,"start",403,key_id=999)
            call(s.control,ctl,s.test,"POST",dict(action="compat_status"),401)
            lost_start(s,False)
            assert status(s) is None
            lost_start(s)
            started=op(s,"start",key_id=1,origin_port=8501)
            assert started==status(s)
            login=op(s,"ticket")
            assert login["ticket"] not in json.dumps(status(s))
            http1(login)
            http2(s,login)
            for protocols in [["bad"],[]]:
                reject(login["port"],trust(login,protocols))
            legacy_tls=trust(login,["http/1.1"])
            legacy_tls.maximum_version=ssl.TLSVersion.TLSv1_2
            reject(login["port"],legacy_tls)
            assert status(s)["invalid_tls"]>=3
            script=dict(protocol="http1",method="GET",path="/fixture",expect_status=200,expect_text=body.decode())
            result=cli(ready,"POST",ctl,json.dumps(dict(action="compat_play",expected=1,service="web",call=script)))
            assert result["passed"] and result["sets_cookie"]
            assert not op(s,"play",call=dict(script,expect_status=201))["passed"]
            assert op(s,"play",call=dict(script,protocol="http2"))["passed"]
            op(s,"play",400,call=dict(script,path="https://example.invalid"))
            op(s,"play",400,call=dict(script,headers={"authorization":"unexpected"}))
            assert op(s,"stop")["closed"]
            assert status(s) is None and call(s.data,item,s.test)==expected
            grant=s.issue(label="north",scopes=["service"],ttl_seconds=60)
            limited=op(s,"start",key_id=grant["id"])
            op(s,"start",403,key_id=1)
            call(s.control,"/control/v1/keys/"+str(grant["id"]),s.owner,"DELETE")
            until(lambda:status(s) is None)
            def stopped():
                with socket.socket() as sock:
                    sock.settimeout(1)
                    return sock.connect_ex((host,limited["port"]))!=0
            until(stopped)
            for revision,protocol in enumerate(["http1","http2"],2):
                mixed["services"][0]["config"]["protocol"]=protocol
                install(s,mixed)
                op(s,"start",key_id=1,revision=revision)
                fresh=op(s,"ticket",revision=revision)
                assert fresh["certificate"]!=login["certificate"] and fresh["ticket"]!=login["ticket"]
                reject(fresh["port"],trust(login,["http/1.1","h2"]))
                reject(fresh["port"],trust(fresh,["h2" if protocol=="http1" else "http/1.1"]))
                assert op(s,"play",revision=revision,call=dict(script,protocol=protocol))["passed"]
                assert call(s.data,item,s.test)==expected
            manage(s,"drain",expected=3)
            assert not op(s,"status")["profiles"]
    print("M57F: TLS 1.3 ALPN, independent HTTP/1.1 and HTTP/2, extensions, cookies, cache, preflight, ranges, gzip, reset and recovery passed")


if __name__=="__main__":
    run()
