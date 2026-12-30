"""Independent incremental clients for L01–L04. No response-size output files."""
from contextlib import closing
import hashlib
import http.client
import json
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit
from server import Server, call

EXE=str(Path(sys.argv[1]).resolve())
CATALOG=str(Path("fixtures/large-catalog.json").resolve())
CHAT="/openai/v1/chat/completions"
NDJSON="/openai/v1/generate"
MODEL="long-text"
MIB=1<<20
GIB=1<<30
GOLD="e25d8f719da1f672a853e5765928c5f92f338bcb25c8c4441c33868030f7e55a"
LONG="Emit the large ledger"
ACTIVE="/control/v1/generators"
workload=sys.argv[2] if len(sys.argv)>2 else "short"


def recipe(program,cap=GIB):
    return {"schema":"antigem.rules/v1","id":"probe","revision":1,"on_miss":"fail",
            "limits":{"payload_bytes_per_reply":cap,"wall_ms":300000,"loop_steps_per_reply":3_000_000,"private_spool_bytes":2*MIB},
            "generators":{"body":program},
            "rules":[{"id":"test","priority":1,"when":{"field":"model","eq":MODEL},
                      "actions":[{"generate":"body"},{"finish":"stop"}]}]}


def repeated(size,chunk=16384,tick=0,lines=False,varied=False):
    if lines:
        assert size%1024==0
        op={"fixed_line":{"bytes_including_lf":1024,"prefix":"entry=${row} ","suffix":" end=${row}",
                          "fill":"varied-ascii" if varied else "x"}}
        count=size//1024
    else:
        count=size//4096
        op={"text":"x"*4096}
    body={"repeat":{"times":count,"index":"row","body":[op]}}
    if not lines and size%4096:
        body={"repeat":{"times":1,"index":"outer","body":[body,{"text":"x"*(size%4096)}]}}
    return recipe(dict(body,kind="utf8_text",exact_bytes=size,emit={"target_chunk_bytes":chunk,"tick_ms":tick}))


def publish(s,configuration):
    ctl="/control/v1/scenario"
    current=call(s.control,ctl,s.owner)["revision"]
    configuration["revision"]=current+1
    call(s.control,ctl,s.owner,"POST",{"expected":current,"scenario":configuration})


def request(msg="run",stream=True):
    return {"model":MODEL,"messages":[{"role":"user","content":msg}],"stream":stream}


def connection(s,url,body,headers=None):
    c=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=15)
    c.request("POST",url,json.dumps(body),(headers or s.test)|{"Content-Type":"application/json"})
    r=c.getresponse()
    assert r.status==200,(r.status,r.read(300))
    return c,r


def rss(s,field="VmRSS"):
    for line in Path(f"/proc/{s.proc.pid}/status").read_text().splitlines():
        if line.startswith(field+":"):return int(line.split()[1])
    raise AssertionError(field)


def handles(s):
    return len(list(Path(f"/proc/{s.proc.pid}/fd").iterdir()))


def read_lines(r):
    pending=b""
    while True:
        chunk=r.read1(131072)
        if not chunk:break
        rows=(pending+chunk).split(b"\n")
        pending=rows.pop()
        assert len(pending)<500000
        yield from rows
    assert not pending


def wire(s):
    return call(s.control,"/control/v1/metrics",s.owner)["data_http_bytes_written"]


def measure(s,url,body,size,expected=None):
    initial=wire(s)
    start=time.monotonic()
    c,r=connection(s,url,body)
    total=0
    chunks=0
    digest=hashlib.sha256()
    high=rss(s)
    done=0
    with closing(c),closing(r):
        for line in read_lines(r):
            assert len(line)<500000
            if url==CHAT:
                if line.strip()==b"data: [DONE]":
                    done+=1
                    continue
                if not line.startswith(b"data: "):continue
                record=json.loads(line[6:])
                if not record["choices"]:continue
                data=record["choices"][0]["delta"].get("content","").encode()
            else:
                record=json.loads(line)
                if "done" in record:
                    assert record["done"]["sha256"]==digest.hexdigest()
                    done+=1
                    continue
                assert record["offset"]==total
                data=record["text"].encode()
            total+=len(data)
            chunks+=1
            digest.update(data)
            if chunks%256==0:high=max(high,rss(s))
    assert total==size and done==1,(total,done)
    if expected:assert digest.hexdigest()==expected
    written=wire(s)-initial
    assert written>total
    records=call(s.control,"/control/v1/requests",s.owner)["records"]
    retained=len(json.dumps(records,separators=(",",":")).encode())
    assert len(records)<=64 and retained<=524288
    log=records[-1]
    assert log["delivery"]=="completed" and log["progress"]["sha256"]==digest.hexdigest()
    assert log["progress"]["bytes"]==total and log["progress"]["complete"]
    peak=rss(s,"VmHWM")
    assert max(peak,high)<65536,peak
    print(f"{url} bytes={total} wire={written} retained={retained} chunks={chunks} sampled={high}KiB peak={peak}KiB settled={rss(s)}KiB elapsed={time.monotonic()-start:.3f}s sha256={digest.hexdigest()}",flush=True)
    return digest.hexdigest()


def cli(file,name,opts=(),status=0):
    r=subprocess.run([EXE,"generate",str(file),name,*opts],capture_output=True,timeout=90)
    assert r.returncode==status,(r.returncode,r.stderr[:200])
    return r


def files_and_resume(path):
    path.write_text(json.dumps(repeated(65536)))
    reference=cli(path,"body")
    for n in (4,517,32768):
        assert cli(path,"body",["--chunk",str(n)]).stdout==reference.stdout
    checkpoint=path.parent/"position"
    stem=cli(path,"body",["--pause-after","2"],3)
    checkpoint.write_bytes(stem.stderr)
    suffix=cli(path,"body",["--resume",str(checkpoint)])
    assert stem.stdout+suffix.stdout==reference.stdout
    bad=json.loads(stem.stderr)
    bad["sha256"]="0"*64
    checkpoint.write_text(json.dumps(bad))
    assert not cli(path,"body",["--resume",str(checkpoint)],2).stdout
    artifact=path.parent/"artifact"
    cli(path,"body",["--artifact",str(artifact),"--pause-after","1"],3)
    assert not artifact.exists()
    cli(path,"body",["--artifact",str(artifact)])
    assert artifact.stat().st_mode&0o777==0o600
    cli(path,"body",["--artifact",str(artifact)],2)
    assert artifact.read_bytes()==reference.stdout
    artifact.unlink()
    over=repeated(4096)
    over["limits"]["payload_bytes_per_reply"]=4095
    path.write_text(json.dumps(over))
    assert not cli(path,"body",["--artifact",str(artifact)],2).stdout
    assert not artifact.exists()
    print("L01: protected artifact, chunk invariance, pause and validated resume passed")


def simple(s):
    for size in [0,1,4095,4096,4097,MIB]+([64*MIB] if workload=="full" else []):
        publish(s,repeated(size))
        hash_=hashlib.sha256()
        for p in range(0,size,MIB):hash_.update(b"x"*min(MIB,size-p))
        measure(s,NDJSON,request(),size,hash_.hexdigest())
    call(s.data,CHAT,s.test,"POST",request()|{"max_tokens":1},400)
    body={"kind":"utf8_text","repeat":{"times":32,"index":"r","body":[{"text":'ā́ "🌲" \\\n'}]},
          "emit":{"target_chunk_bytes":5}}
    publish(s,recipe(body))
    expected=body["repeat"]["body"][0]["text"]*32
    assert call(s.data,CHAT,s.test,"POST",request(stream=False))["choices"][0]["message"]["content"]==expected
    measure(s,CHAT,request(),len(expected.encode()),hashlib.sha256(expected.encode()).hexdigest())
    anthropic={"x-api-key":s.keys["test"],"anthropic-version":"2026-10-21"}
    messages="/anthropic/v1/messages"
    am=request(stream=False)|{"max_tokens":1000}
    assert call(s.data,messages,anthropic,"POST",am)["content"][0]["text"]==expected
    c,r=connection(s,messages,am|{"stream":True},anthropic)
    with closing(c),closing(r):
        deltas=[json.loads(line[6:]) for line in r if line.startswith(b"data: ")]
    assert "".join(v["delta"]["text"] for v in deltas if v["type"]=="content_block_delta")==expected
    assert deltas[-1]["type"]=="message_stop"
    gg={"x-goog-api-key":s.keys["test"]}
    gemini="/gemini/v1beta/models/long-text:"
    msg={"contents":[{"parts":[{"text":"run"}]}]}
    assert call(s.data,gemini+"generateContent",gg,"POST",msg)["candidates"][0]["content"]["parts"][0]["text"]==expected
    for suffix in ["","?alt=sse"]:
        c,r=connection(s,gemini+"streamGenerateContent"+suffix,msg,gg)
        with closing(c),closing(r):
            records=[json.loads(l[6:]) for l in r if l.startswith(b"data: ")] if suffix else json.load(r)
        assert "".join(v["candidates"][0]["content"]["parts"][0]["text"] for v in records[:-1])==expected
    print("L01: Unicode, quoting and JSON/SSE/array readers passed")


def huge(s):
    initial=handles(s)
    for size in [MIB,64*MIB,GIB]:
        publish(s,repeated(size,lines=True))
        measure(s,CHAT,request(),size,GOLD if size==GIB else None)
        if size==MIB:base=rss(s)
    for n in [65536,16384]:
        publish(s,repeated(GIB,n,lines=True,varied=True))
        digest=measure(s,NDJSON,request(),GIB)
        if n==65536:high=digest
        else:assert high==digest and high!=GOLD
    time.sleep(.2)
    assert handles(s)==initial
    assert rss(s)-base<8192 and rss(s,"VmHWM")-base<16384
    print("L03 plateau passed",initial,"file descriptors after cooldown")


def structured(s,full):
    n=100000 if full else 1000
    recipe_doc=recipe({"kind":"json","exact_items":n,"repeat":{"times":n,"index":"row","body":[
        {"record":{"id":{"$index":"row"},"note":"row-${row} 🌲\n\""}}]}})
    digests=[]
    for chunk in [4095,65536]:
        recipe_doc["generators"]["body"]["emit"]={"target_chunk_bytes":chunk}
        publish(s,recipe_doc)
        initial=wire(s)
        logical=0
        terminal=False
        c,r=connection(s,NDJSON,request())
        parser=json.JSONDecoder()
        pending=""
        digest=hashlib.sha256()
        count=0
        start=True
        with closing(c),closing(r):
            for line in read_lines(r):
                assert not terminal
                packet=json.loads(line)
                if "done" in packet:
                    assert packet["done"]["sha256"]==digest.hexdigest()
                    terminal=True
                    continue
                piece=packet["text"]
                logical+=len(piece.encode())
                digest.update(piece.encode())
                pending+=piece
                if start:
                    assert pending.startswith("[")
                    pending=pending[1:]
                    start=False
                pos=0
                while pos<len(pending) and pending[pos]!="]":
                    if count:
                        assert pending[pos]==","
                    try:row,end=parser.raw_decode(pending,pos+int(count>0))
                    except json.JSONDecodeError:break
                    pos=end
                    count+=1
                    assert row=={"id":count,"note":f'row-{count} 🌲\n"'}
                pending=pending[pos:]
                assert len(pending)<256
        written=wire(s)-initial
        assert terminal and count==n and pending=="]" and written>logical>0
        print(f"L02 chunk={chunk} logical={logical} wire={written}",flush=True)
        digests.append(digest.hexdigest())
    assert digests[0]==digests[1]
    print(f"L02 parsed {n} records, matching digest {digests[0]}",flush=True)
    if full:
        # Validate every header, row and marker, independently from the generator.
        def fields(line,index):
            chapter=(index//10)+1
            slot=index%10
            if slot==0:assert line==f"## Survey {chapter}\n"
            elif slot==9:assert line==f"[END-{chapter}]\n"
            else:
                label,rest=line.split(" / ")
                assert label in {"Hill","Lake","हिमाल"} and rest==f"{chapter}.{slot} — reading {chapter} 🌲\n"
        for chunk in [1024,8191]:
            out=cli("examples/long-run.yaml","notes",["--chunk",str(chunk)])
            report=json.loads(out.stderr)
            assert report["steps"]==280000 and report["items"]==180000
            assert report["sha256"]==hashlib.sha256(out.stdout).hexdigest()
            for i,line in enumerate(out.stdout.decode().splitlines(True)):fields(line,i)
            assert i==99999
            if chunk==1024:earlier=report["sha256"]
            else:assert report["sha256"]==earlier
        print("L02 report 10000 headers, 80000 rows, 10000 markers, 280000 steps",earlier,flush=True)


def controls(s):
    baseline=handles(s)
    publish(s,repeated(65536,chunk=1024,tick=12))
    def state():return call(s.control,ACTIVE,s.owner)
    def command(i,cmd):
        return call(s.control,ACTIVE,s.owner,"POST",{"id":i,"command":cmd})
    def settled():
        start=time.monotonic()
        while state():
            assert time.monotonic()-start<3.0
            time.sleep(.02)
        return time.monotonic()-start
    durations=[]
    for end in [1,32,64]:
        # Cancel after a complete content chunk but before the next terminal.
        c,r=connection(s,NDJSON,request())
        for i in range(end):assert json.loads(r.readline())["offset"]==1024*i
        if end==32:
            key=int(r.getheader("x-mock-request-id"))
            command(key,"pause")
            time.sleep(.07)
            current=state()
            assert current[0]["paused"]
            call(s.data,NDJSON,s.test,"POST",request(),429)
            # An abandoned inspector connection has no generation authority.
            observer,view=connection(s,"/openai/v1/inspect",request())
            view.close()
            observer.close()
            time.sleep(.05)
            assert state()==current
            command(key,"resume")
            assert "offset" in json.loads(r.readline())
        r.close()
        c.close()
        durations.append(settled())
        records=call(s.control,"/control/v1/requests",s.owner)["records"]
        address=int(r.getheader("x-mock-request-id"))
        assert next(x for x in records if x["id"]==address)["delivery"]=="canceled"
    c,r=connection(s,NDJSON,request())
    key=int(r.getheader("x-mock-request-id"))
    command(key,"cancel")
    try:r.read()
    except http.client.IncompleteRead:pass
    else:raise AssertionError("cancel did not abort")
    r.close();c.close()
    durations.append(settled())
    publish(s,repeated(16*MIB))
    c,r=connection(s,NDJSON,request())
    time.sleep(.12)
    assert state()
    command(int(r.getheader("x-mock-request-id")),"cancel")
    durations.append(settled())
    c.close();r.close()
    time.sleep(.1)
    assert handles(s)==baseline,(handles(s),baseline)
    assert not list(Path(s.temp.name).iterdir())
    print(f"L04: first, middle, last, paused and stalled cancellations in {max(durations):.3f}s max, handles={baseline}",flush=True)


if __name__=="__main__":
    if workload=="full":
        with Server(EXE,"--scenario",str(Path("examples/one-gib.yaml").resolve()),"--catalog",CATALOG,"--connection-timeout","300") as s:
            measure(s,CHAT,request(LONG),GIB,GOLD)
            s.shutdown()
    with tempfile.TemporaryDirectory() as tmp:
        files_and_resume(Path(tmp)/"input.json")
    with Server(EXE,"--catalog",CATALOG,"--connection-timeout","300") as s:
        simple(s)
        structured(s,workload=="full")
        controls(s)
        if workload=="full":huge(s)
        s.shutdown()
