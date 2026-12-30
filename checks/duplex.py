"""Independent WebSocket v13 and event-stream clients over isolated sockets."""
from pathlib import Path
import base64
import hashlib
import json
import os
import socket
import struct
import sys
import time
import zlib
from urllib.parse import urlsplit
from server import Server,call,bearer

ctl="/control/v1/realtime"
clock="/control/v1/clock"
rt="/openai/v1/realtime?model=gpt-realtime"
live="/openai/v1/live/sessions"
bidi="/gemini/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
interactions="/gemini/v1beta/interactions/live"
bedrock="/cloud/bedrock/us-east-1/model/amazon.nova-sonic-v1:0/invoke-with-bidirectional-stream"
audio=base64.b64encode(bytes(640)).decode()
policy=dict(websocket=True,event_stream=True,ttl_ms=3000,jitter_ms=4,reorder=True,drop_frame=2,window=0)


def configure(s,expected,**fields):
    return call(s.control,ctl,s.owner,"POST",dict(expected=expected,policy=policy|fields))


def tick(s,ms=None):
    rev=call(s.control,clock,s.owner)["revision"]
    return call(s.control,clock,s.owner,"POST",dict(id=f"tick-{rev}",expected=rev,**({"op":"advance","ms":ms} if ms else {"op":"pause"})))


def wait(s,ident,condition):
    deadline=time.monotonic()+3
    while time.monotonic()<deadline:
        sessions=call(s.control,ctl,s.owner)["sessions"]
        row=next((x for x in sessions if x["id"]==ident),None)
        if condition(row):
            return row
        time.sleep(.01)
    raise AssertionError("realtime state did not settle")


class WS:
    def __init__(self,s,path,key,expect=101):
        u=urlsplit(s.data)
        assert u.hostname=="127.0.0.1"
        self.socket=socket.create_connection((u.hostname,u.port),timeout=5)
        self.input=self.socket.makefile("rb")
        nonce=base64.b64encode(os.urandom(16)).decode()
        h={"Host":u.netloc,"Connection":"Upgrade","Upgrade":"websocket",
           "Sec-WebSocket-Key":nonce,"Sec-WebSocket-Version":"13"}|key
        self.socket.sendall((f"GET {path} HTTP/1.1\r\n"+"".join(f"{k}: {v}\r\n" for k,v in h.items())+"\r\n").encode())
        status=self.input.readline()
        assert int(status.split()[1])==expect,status
        headers=b"".join(iter(self.input.readline,b"\r\n"))
        if expect==101:
            assert b"connection: upgrade\r\n" in headers.lower() and b"upgrade: websocket\r\n" in headers.lower()
            assert base64.b64encode(hashlib.sha1((nonce+"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()) in headers
        else:
            self.close()
    def close(self):
        self.input.close()
        self.socket.close()
    def send(self,body,fragment=False):
        data=json.dumps(body).encode()
        parts=[data[:5],data[5:]] if fragment else [data]
        for n,payload in enumerate(parts):
            prefix=bytes([(1 if n==0 else 0)+(128 if n==len(parts)-1 else 0)])
            size=len(payload)
            prefix+=bytes([128+size]) if size<126 else struct.pack(">BH",254,size)
            mask=os.urandom(4)
            self.socket.sendall(prefix+mask+bytes(b^mask[i%4] for i,b in enumerate(payload)))
    def read(self):
        head=self.input.read(2)
        if not head or head[0]==136:
            return None
        assert head[0]==129 and head[1]<128
        count=struct.unpack(">H",self.input.read(2))[0] if head[1]==126 else head[1]
        return json.loads(self.input.read(count))
    def kind(self,expected):
        row=self.read()
        assert row["type"]==expected,(row.get("type"),expected)
        return row


def session(s):
    origin=tick(s)["now_ms"]
    key=bearer(s.issue(ttl_seconds=300,scopes=["realtime"],provider="openai")["test"])
    another=bearer(s.issue(ttl_seconds=300,scopes=["realtime"],provider="openai")["test"])
    WS(s,rt,key,404)
    configure(s,0)
    WS(s,rt,s.test,403)
    WS(s,rt,key|{"Origin":"https://invalid.example"},403)
    WS(s,rt+"-bad",key,400)
    c=WS(s,rt,key)
    hello=c.kind("session.created")
    ident=hello["session"]["id"]
    resume=key|{"x-mock-resume":ident}
    WS(s,rt,resume,409)
    c.send(dict(type="session.update",session={}))
    c.kind("error")
    fmt={"type":"audio/pcm","rate":24000}
    c.send(dict(type="session.update",session={"audio":{"input":{"format":fmt}}}))
    assert c.kind("session.updated")["session"]["audio"]["input"]["format"]==fmt
    append=dict(type="input_audio_buffer.append",audio=audio,event_id="part")
    c.send(append,True)
    c.kind("input_audio_buffer.speech_started")
    assert c.kind("mock.input.ack")["bytes"]==640
    c.send(append)
    c.kind("mock.duplicate")
    c.send(append|{"audio":"AQI="})
    assert c.kind("error")["error"]["code"]=="event_conflict"
    c.send(dict(type="input_audio_buffer.commit",event_id="commit"))
    c.kind("input_audio_buffer.speech_stopped")
    c.kind("input_audio_buffer.committed")
    generate=dict(type="response.create",event_id="generate")
    c.send(generate)
    c.kind("response.created")
    tick(s,35)
    rows=[c.read() for _ in range(4)]
    assert [r["mock"]["scheduled_ms"]-origin for r in rows]==[20,24,30,35]
    assert all(r["mock"]["sent_ms"]==origin+35 for r in rows)
    assert [r["type"] for r in rows]==["response.output_audio_transcript.delta","response.output_audio.delta",
                                      "response.output_text.delta","response.function_call_arguments.done"]
    block=base64.b64decode(rows[1]["delta"])
    assert len(block)==960 and block[0]==2
    c.send({"type":"conversation.item.create","item":{"type":"function_call_output","call_id":"wrong","output":"interrupt"}})
    c.kind("error")
    c.send({"type":"conversation.item.create","item":{"type":"function_call_output","call_id":rows[-1]["call_id"],"output":"interrupt"}})
    assert c.kind("response.done")["response"]["status"]=="cancelled"
    c.send(dict(type="conversation.item.truncate",item_id="item-1",content_index=0,audio_end_ms=12))
    assert c.kind("conversation.item.truncated")["audio_end_ms"]==12
    c.close()
    wait(s,ident,lambda r:r and not r["connected"])
    WS(s,rt,another|{"x-mock-resume":ident},409)
    c=WS(s,rt,resume)
    assert c.kind("mock.resumed")["turn"]==1
    c.send(generate)
    assert c.kind("mock.duplicate")["turn"]==1
    assert wait(s,ident,lambda r:r["connected"])["queue"]==0
    big=base64.b64encode(bytes(8192)).decode()
    for i in range(4):
        c.send({"type":"input_audio_buffer.append","audio":big})
        if i==0:c.kind("input_audio_buffer.speech_started")
        assert c.kind("mock.input.ack")["bytes"]==8192*(i+1)
    c.send({"type":"input_audio_buffer.append","audio":big})
    assert c.kind("error")["error"]["code"]=="audio_limit"
    c.send({"type":"input_audio_buffer.clear"})
    c.kind("input_audio_buffer.cleared")
    c.send(dict(type="session.update",session={"audio":{"input":{"format":fmt,"turn_detection":None}}}))
    assert c.kind("session.updated")["session"]["audio"]["input"]["turn_detection"] is None
    c.send(dict(type="input_audio_buffer.append",audio=audio))
    c.kind("mock.input.ack")
    c.send(dict(type="input_audio_buffer.commit"))
    c.kind("input_audio_buffer.committed")
    c.close()
    c=WS(s,live,key)
    c.send(dict(type="session.start",session={"model":"gpt-live","audio":{"input":{"format":fmt}}}))
    c.kind("session.started")
    c.send(dict(type="session.input_audio.append",audio=audio))
    c.kind("mock.input.ack")
    c.send(dict(type="response.create"))
    c.kind("response.created")
    tick(s,100)
    rows=[c.read() for _ in range(7)]
    assert [x["mock"]["frame"] for x in rows if "delta" in x and x["type"]=="session.output_audio.delta"]==[1,0,3]
    assert rows[-1]["response"]["status"]=="completed"
    c.send({"type":"session.close"})
    c.kind("session.closed")
    c.close()
    g={"x-goog-api-key":s.issue(ttl_seconds=300,provider="gemini",scopes=["realtime"])["test"]}
    for path,setup,data,end in [
        (bidi,{"setup":{"model":"models/gemini-4-live"}},{"realtimeInput":{"audio":{"data":audio,"mimeType":"audio/pcm;rate=16000"}}},{"realtimeInput":{"audioStreamEnd":True}}),
        (interactions,{"event_type":"interaction.start","model":"gemini-live-1"},{"event_type":"input.audio.append","data":audio},{"event_type":"input.audio.stop"})]:
        c=WS(s,path,g)
        c.send(data)
        c.kind("error")
        c.send(setup)
        assert c.read()["mock"]["audio"]["input"]["format"]["rate"]==16000
        c.send(data)
        c.kind("mock.input.ack")
        c.send(end)
        assert c.read()
        tick(s,100)
        rows=[c.read() for _ in range(7)]
        assert [r["mock"]["frame"] for r in rows if r["mock"]["frame"] is not None]==[1,0,3]
        if path==bidi:assert rows[-1]["serverContent"]["turnComplete"]
        else:assert rows[-1]["status"]=="idle"
        c.close()
    configure(s,1,ttl_ms=150,window=1)
    c=WS(s,rt,another)
    slow=c.kind("session.created")["session"]["id"]
    c.send(append)
    c.kind("input_audio_buffer.speech_started")
    c.kind("mock.input.ack")
    c.send({"type":"input_audio_buffer.commit"})
    c.kind("input_audio_buffer.speech_stopped")
    c.kind("input_audio_buffer.committed")
    c.send(generate)
    c.kind("response.created")
    tick(s,100)
    first=c.read()["mock"]["sequence"]
    stats=wait(s,slow,lambda r:r["send_window"]==1)
    assert stats["queue"]==6 and stats["lost"]==1
    c.send(dict(type="mock.ack",sequence=first))
    assert c.read()["mock"]["sequence"]==first+1
    tick(s,50)
    assert c.read() is None
    c.close()
    WS(s,rt,another|{"x-mock-resume":slow},409)
    configure(s,2,websocket=False)
    WS(s,rt,key,404)


def frame(payload):
    headers=b""
    for k,v in [(b":message-type",b"event"),(b":event-type",b"chunk"),(b":content-type",b"application/json")]:
        headers+=bytes([len(k)])+k+b"\x07"+struct.pack(">H",len(v))+v
    data=json.dumps({"bytes":base64.b64encode(json.dumps({"event":payload}).encode()).decode()}).encode()
    prelude=struct.pack(">II",16+len(headers)+len(data),len(headers))
    chunk=prelude+struct.pack(">I",zlib.crc32(prelude))+headers+data
    return chunk+struct.pack(">I",zlib.crc32(chunk))


def aws(s):
    key=s.issue(ttl_seconds=300,scopes=["realtime"],label="demo")["test"]
    u=urlsplit(s.data)
    assert u.hostname=="127.0.0.1"
    sock=socket.create_connection((u.hostname,u.port),timeout=6)
    inp=sock.makefile("rb")
    def send(event,damaged=False):
        raw=frame(event)
        if damaged:raw=raw[:-1]+bytes([raw[-1]^1])
        for block in [raw[:7],raw[7:14],raw[14:]]:
            sock.sendall(f"{len(block):x}\r\n".encode()+block+b"\r\n")
    def read():
        n=int(inp.readline(),16)
        if not n:return None
        data=inp.read(n)
        assert inp.read(2)==b"\r\n"
        length,size,crc=struct.unpack(">III",data[:12])
        assert length==len(data) and zlib.crc32(data[:8])==crc
        assert zlib.crc32(data[:-4])==struct.unpack(">I",data[-4:])[0]
        return json.loads(base64.b64decode(json.loads(data[12+size:-4])["bytes"],validate=True))
    sock.sendall((f"POST {bedrock} HTTP/1.1\r\nHost: {u.netloc}\r\nAuthorization: Bearer {key}\r\n"
        "x-mock-signing-scope: demo/us-east-1/bedrock/aws4_request\r\n"
        "Transfer-Encoding: chunked\r\nContent-Type: application/vnd.amazon.eventstream\r\n\r\n").encode())
    send({"sessionStart":{}})
    status=inp.readline()
    assert b"200" in status,status
    assert b"application/vnd.amazon.eventstream" in b"".join(iter(inp.readline,b"\r\n"))
    assert "sessionStart" in read()["event"]
    send({"promptStart":{"promptName":"demo"}})
    ref={"promptName":"demo","contentName":"voice"}
    send({"contentStart":ref|{"type":"AUDIO"}})
    send({"audioInput":ref|{"content":audio}})
    assert read()["bytes"]==640
    send({"contentEnd":ref})
    assert "completionStart" in read()["event"]
    tick(s,100)
    rows=[read() for _ in range(7)]
    assert rows[-1]["event"]["completionEnd"]["stopReason"]=="END_TURN"
    assert len([r for r in rows if "audioOutput" in r["event"]])==3
    send({"sessionEnd":{}},True)
    assert read() is None
    inp.close()
    sock.close()
    configure(s,3,event_stream=False,websocket=False)
    assert not call(s.control,ctl,s.owner)["sessions"]


if __name__=="__main__":
    with Server(str(Path(sys.argv[1]).resolve())) as peer:
        session(peer)
        aws(peer)
    print("M41: four WS profiles, event-stream duplex, timing, lost frame, interrupt, truncation, lease fencing and expiry passed")
