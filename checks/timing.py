"""Exercise the wire scheduler against a real socket and independent readers."""
import concurrent.futures
from contextlib import closing
import http.client
import json
from pathlib import Path
import socket
import sys
import time
from chat import frames, opened
from server import Server, call

def scenario():
    rules=[]
    def add(name,sched,parts=None):
        actions=[{"text":v} for v in (parts or ["left","right 🌲"])]
        actions.extend([{"usage":{"input":1,"output":2}},{"finish":"stop"}])
        rules.append({"id":name,"priority":1,"actions":actions,"wire":{"schedule":sched},
                      "when":{"all":[{"field":"last_user.text","eq":name}]}})
    add("baseline",{"interval_ms":0,"slice_bytes":1})
    add("cancel",{"interval_ms":100,"close_ms":100})
    add("slow",{"interval_ms":0,"slice_bytes":256},["x"*60000]*10)
    add("pace",{"headers_ms":50,"first_text_ms":100,"interval_ms":10,"heartbeat_ms":30,
                "pauses":[{"before":"text","occurrence":2,"ms":100}],"close_ms":20})
    add("closed",{"before_headers_close":True})
    for kind in ["drop","duplicate","swap","invalid_json","unknown","malformed","abort_after"]:
        add(kind,{"fault":{"at":"text","effect":kind}})
    add("cut",{"fault":{"at":"text","effect":"cut_bytes","bytes":10}})
    return {"schema":"antigem.rules/v1","revision":1,"id":"timing","on_miss":"fail","rules":rules}


def chunks(s,text):
    parts,complete,_=frames(s,text)
    assert complete == (text not in ("cut","abort_after")),text
    return b"".join(parts)


def content(raw):
    return [json.loads(x[6:])["choices"][0]["delta"].get("content")
            for x in raw.split(b"\n\n") if b'"content"' in x]


def verify(s):
    call(s.control,"/control/v1/scenario",s.owner,"POST",{"expected":0,"scenario":scenario()})
    metrics=lambda:call(s.control,"/control/v1/metrics",s.owner)
    before=metrics()
    parts,complete,_=frames(s,"baseline")
    payload=b"".join(parts)
    assert complete and all(len(p)==1 for p in parts)
    assert content(payload)==["","left","right 🌲"]
    after=metrics()
    assert after["stream_body_bytes_offered"]-before["stream_body_bytes_offered"]==len(payload)
    assert after["data_http_bytes_written"]-before["data_http_bytes_written"]>len(payload)
    print("Body byte slices",len(parts),"Received",len(payload),"HTTP bytes accepted",
          after["data_http_bytes_written"]-before["data_http_bytes_written"])
    for index in range(len(payload)+1):
        import codecs
        decoder=codecs.getincrementaldecoder("utf-8")()
        assert decoder.decode(payload[:index])+decoder.decode(payload[index:],final=True)==payload.decode()
    assert content(chunks(s,"drop"))==["","right 🌲"]
    assert content(chunks(s,"duplicate"))==["","left","left","right 🌲"]
    assert content(chunks(s,"swap"))==["","right 🌲","left"]
    assert b"{bad}" in chunks(s,"invalid_json")
    assert b"mock.unknown" in chunks(s,"unknown")
    assert b"\xff\xfe" in chunks(s,"malformed")
    assert chunks(s,"cut").endswith(b"data: {\"ch")
    assert b"[DONE]" not in chunks(s,"abort_after")
    with opened(s,"closed") as sock:
        assert sock.recv(20)==b""
    parts,complete,elapsed=frames(s,"pace")
    assert complete and .25<=elapsed<4 and b"".join(parts).count(b": keepalive")>=6
    # Cancel after each logical phase, including the done event before the
    # configured close. A stream body must never continue producing after loss.
    def cancel(n):
        with opened(s,"cancel") as sock, sock.makefile("rb") as reader:
            while True:
                line=reader.readline()
                assert line, "incomplete response headers"
                if line==b"\r\n": break
            seen=0
            while seen<n:
                size=int(reader.readline(),16)
                assert size
                buf=reader.read(size)
                assert reader.read(2)==b"\r\n"
                seen+=buf.count(b"\n\n")
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        cancellations=list(pool.map(cancel,range(7)))
    assert len(cancellations)==7
    time.sleep(.22)
    outcomes=call(s.control,"/control/v1/requests",s.owner)["records"]
    canceled=[r for r in outcomes if r["decision"]["winner"]=="cancel"]
    assert len(canceled)==7 and all(r["delivery"]=="canceled" for r in canceled),canceled
    start=metrics()["stream_body_bytes_offered"]
    with opened(s,"slow") as slow:
        slow.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,8192)
        time.sleep(.05)
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            assert all(b"[DONE]" in body for body in pool.map(lambda _:chunks(s,"baseline"),range(4)))
        issued=metrics()["stream_body_bytes_offered"]-start
        assert 0<issued<600000, issued
        assert slow.recv(1024).startswith(b"HTTP/1.1 200")
    time.sleep(.1)
    slow_records=call(s.control,"/control/v1/requests",s.owner)["records"]
    assert any(r["decision"]["winner"]=="slow" and r["delivery"]=="canceled" for r in slow_records)
    print("M10: timing, faults, backpressure, real cancellation and split boundaries passed")


def raw_peer():
    # Test-only HTTP/1 short Content-Length sender. No arbitrary wire scripts.
    with socket.socket() as listener:
        listener.bind(("127.0.0.1",0))
        listener.listen(1)
        listener.settimeout(3)
        address=listener.getsockname()
        def send():
            sock,_=listener.accept()
            with sock:
                sock.settimeout(3)
                assert b"GET /fixture" in sock.recv(1024)
                sock.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\n123")
        with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
            task=pool.submit(send)
            with closing(http.client.HTTPConnection(*address,timeout=3)) as client:
                client.request("GET","/fixture")
                try:client.getresponse().read()
                except http.client.IncompleteRead as e:assert e.partial==b"123"
                else:raise AssertionError("short response accepted")
            task.result()


if __name__=="__main__":
    raw_peer()
    with Server(str(Path(sys.argv[1]).resolve())) as s:
        verify(s)
        s.shutdown()
