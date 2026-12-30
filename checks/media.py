"""Independent binary, range, job and cleanup assertions on synthetic data."""
import base64
from copy import deepcopy
import hashlib
import http.client
import io
import json
from pathlib import Path
import subprocess
import sys
from urllib.parse import urlsplit
import wave

from server import Server,call,bearer

exe=str(Path(sys.argv[1]).resolve())
root=Path("fixtures/media")
base="/media/v1/"
control="/control/v1/media"
files=base+"files"
jobs=base+"jobs"
images="/openai/v1/images/"
audio="/openai/v1/audio/"
chart=(root/"chart-64x48.png").read_bytes()
speech=(root/"test.wav").read_bytes()
preview=(root/"chart-16x12.png").read_bytes()
video=(root/"chart.webm").read_bytes()
edited=(root/"flipped.png").read_bytes()


def decode(data,kind):
    command=["ffmpeg","-v","error","-xerror","-protocol_whitelist","pipe","-i","pipe:0",
             "-threads","1","-pix_fmt","rgb24","-f","rawvideo","pipe:1"]
    p=subprocess.run(command,input=data,capture_output=True,timeout=10)
    if kind=="bad":
        assert p.returncode!=0
        return
    assert not p.stderr and p.returncode==0,p.stderr[:128]
    return p.stdout


def inventory():
    manifest=dict(line.split("  ")[::-1] for line in (root/"SHA256SUMS").read_text().splitlines())
    assert sorted(manifest)==sorted(p.name for p in root.iterdir() if p.name!="SHA256SUMS")
    for name,digest in manifest.items():
        assert hashlib.sha256((root/name).read_bytes()).hexdigest()==digest
    rgb=decode(chart,"png")
    assert len(rgb)==64*48*3 and len(decode(preview,"png"))==16*12*3
    flip=b"".join(rgb[3*(y*64+x):3*(y*64+x+1)] for y in range(48) for x in reversed(range(64)))
    assert flip!=rgb and decode(edited,"png")==flip
    assert len(decode(video,"webm"))==8*64*48*3
    with wave.open(io.BytesIO(speech)) as wav:
        assert (wav.getframerate(),wav.getnchannels(),wav.getnframes(),wav.getsampwidth())==(22050,1,17229,2)
        assert len(wav.readframes(17229))==34458


def tick(s,ms=None):
    clock="/control/v1/clock"
    rev=call(s.control,clock,s.owner)["revision"]
    data={"op":"pause"} if ms is None else {"op":"advance","ms":ms}
    call(s.control,clock,s.owner,"POST",data|{"id":f"clock-{rev}","expected":rev})


def scoped(s):
    issued=s.issue(ttl_seconds=300,scopes=["media"])
    return issued["id"],bearer(issued["test"])


def raw(s,path,key,body=None,status=200,headers=None):
    target=urlsplit(s.data)
    assert target.hostname=="127.0.0.1"
    c=http.client.HTTPConnection(target.hostname,target.port,timeout=5)
    try:
        h=key|(headers or {})
        if isinstance(body,dict):
            h["Content-Type"]="application/json"
            body=json.dumps(body).encode()
        c.request("GET" if body is None else "POST",path,body,h)
        r=c.getresponse()
        assert r.status==status,(path,r.status,status)
        assert r.getheader("cache-control")=="no-store"
        content=bytearray()
        while block:=r.read(113):
            content.extend(block)
            assert len(content)<2**20
        return bytes(content),dict(r.getheaders())
    finally:
        c.close()


def form(slot,name,mime,content,**params):
    boundary=b"--Synthetic-M40"
    data=b""
    for k,v in params.items():
        data+=boundary+b'\r\nContent-Disposition: form-data; name="'+k.encode()+b'"\r\n\r\n'+v.encode()+b'\r\n'
    data+=boundary+b'\r\nContent-Disposition: form-data; name="'+slot.encode()+b'"; filename="'+name.encode()+b'"\r\n'
    return data+b"Content-Type: "+mime.encode()+b"\r\n\r\n"+content+b"\r\n"+boundary+b"--\r\n"


multipart={"Content-Type":"multipart/form-data; boundary=Synthetic-M40"}


def download(s,ref,key):
    assert ref["url"]==s.data+files+"/"+ref["id"]+"/content"
    data,h=raw(s,urlsplit(ref["url"]).path,key)
    assert h["content-type"]==ref["mime"] and h["content-disposition"]=="attachment"
    assert len(data)==ref["bytes"]==int(h["content-length"])
    return data


def media(s,key,foreign):
    request=dict(model="fixture-image",prompt="chart")
    url=images+"generations"
    item=call(s.data,url,key,"POST",request)["data"][0]
    assert base64.b64decode(item["b64_json"],validate=True)==chart
    ref=call(s.data,url,key,"POST",request|{"response_format":"url"})["data"][0]
    assert download(s,ref,key)==chart
    call(s.data,files+"/"+ref["id"],foreign,expected=404)
    call(s.data,url,key,"POST",request|{"url":"https://invalid.example"},400)
    rawbytes,h=raw(s,url,key,request|{"stream":True,"partial_images":1})
    assert h["content-type"]=="text/event-stream"
    rows=[json.loads(x[6:]) for x in rawbytes.splitlines() if x.startswith(b"data: ")]
    assert [r["type"] for r in rows]==["image_generation.partial_image","image_generation.completed"]
    assert [base64.b64decode(r["b64_json"]) for r in rows]==[preview,chart]
    edit=form("image","tile.png","image/png",chart,model="fixture-image",prompt="flip")
    assert base64.b64decode(json.loads(raw(s,images+"edits",key,edit,headers=multipart)[0])["data"][0]["b64_json"])==edited
    request=dict(model="fixture-speech",voice="fixture",input="test",response_format="wav")
    payload,h=raw(s,audio+"speech",key,request)
    assert payload==speech and h["content-type"]=="audio/wav"
    for fmt in ["json","verbose_json","srt","vtt"]:
        body=form("file","voice.wav","audio/wav",payload,model="fixture-transcribe",response_format=fmt)
        data,h=raw(s,audio+"transcriptions",key,body,headers=multipart)
        if fmt.endswith("json"):
            assert json.loads(data)["text"]=="test"
            if fmt=="verbose_json":
                assert json.loads(data)["segments"]==[{"id":0,"start":0.0,"end":0.781,"text":"test"}]
        else:
            assert h["content-type"]==("text/vtt" if fmt=="vtt" else "application/x-subrip")
            assert (b"00:00:00.781" if fmt=="vtt" else b"00:00:00,781") in data
    truncated,_=raw(s,audio+"speech",key,request,headers={"x-mock-corrupt":"truncate"})
    assert truncated==speech[:5]
    decode(truncated,"bad")
    predict={"instances":[{"prompt":"chart"}]}
    sync=call(s.data,base+"models/chart:predict",key,"POST",predict)
    assert base64.b64decode(sync["predictions"][0]["bytesBase64Encoded"])==chart
    op=call(s.data,base+"models/chart:predictLongRunning",key,"POST",predict|{"request":"predict"})
    assert not op["done"]
    tick(s,100)
    assert download(s,call(s.data,base+op["name"],key)["response"],key)==chart


def check(s):
    tick(s)
    kid,a=scoped(s)
    _,b=scoped(s)
    call(s.control,control,s.test,expected=401)
    call(s.data,files,s.test,"POST",{},403)
    def admin(action,status=200,**attrs):
        return call(s.control,control,s.owner,"POST",dict(action=action,key_id=kid,**attrs),status)
    def post(path,body,status=200):
        return call(s.data,path,a,"POST",body,status)
    def stats():
        out=call(s.control,control,s.owner)
        assert out["disk_bytes"]==0
        return next((v for v in out["buckets"] if v["key_id"]==kid),{"bytes":0})
    media(s,a,b)
    admin("purge")
    assert stats()["bytes"]==0
    part=form("file","chart.png","image/png",chart,purpose="user_data")
    for data,code in [(part[:-3],400),(part.replace(b"chart.png",b"../bad"),400),
                      (part.replace(b"image/png",b"audio/wav"),415),
                      (part.replace(b"name=\"file\"",b"name=\"file\"; name=\"file\""),400)]:
        raw(s,files,a,data,code,multipart)
    post(files,{"data":"YQ==","mime":"image/png"},415)
    post(files,{"data":"A"*70000,"mime":"text/plain"},413)
    assert stats()["bytes"]==0
    uploaded=json.loads(raw(s,"/openai/v1/files",a,part,headers=multipart)[0])
    assert download(s,uploaded,a)==chart
    path=files+"/"+uploaded["id"]
    assert call(s.data,path,a)==uploaded
    for interval,expected in [("0-7",chart[:8]),("-5",chart[-5:]),("10-",chart[10:]),("12-999",chart[12:])]:
        block,h=raw(s,path+"/content",a,status=206,headers={"Range":"bytes="+interval})
        assert block==expected and h["content-range"].endswith("/"+str(len(chart)))
    for bad in ["1000-","1-0","0-2,4-6","-0"]:
        block,h=raw(s,path+"/content",a,status=416,headers={"Range":"bytes="+bad})
        assert not block and h["content-range"]=="bytes */"+str(len(chart))
    cache=post(base+"cache",dict(file_id=uploaded["id"],ttl_ms=20))
    cached=base+"cache/"+cache["id"]
    assert raw(s,cached,a)[0]==chart
    spec=dict(kind="batch",request="one",files=[uploaded["id"]],ttl_ms=500)
    post(jobs,spec|{"callback":"https://invalid.example"},400)
    call(s.data,jobs,b,"POST",spec,404)
    job=post(jobs,spec)
    assert post(jobs,spec)==job and job["status"]=="queued"
    post(jobs,spec|{"ttl_ms":600},409)
    call(s.data,path,a,"DELETE",expected=409)
    target=jobs+"/"+job["id"]
    admin("checkpoint",409,id=job["id"])
    tick(s,20)
    call(s.data,cached,a,expected=404)
    assert call(s.data,target,a)["status"]=="processing"
    tick(s,80)
    finished=call(s.data,target,a)
    summary=json.loads(download(s,finished["output"],a))
    assert summary["sha256"]==hashlib.sha256(chart).hexdigest()
    post(target+"/cancel",{},409)
    assert call(s.data,path,a,"DELETE")["deleted"]
    call(s.data,path+"/content",a,expected=404)
    cancel=post(jobs,dict(request="cancel",kind="video",ttl_ms=500))
    tick(s,20)
    assert post(jobs+"/"+cancel["id"]+"/cancel",{})["status"]=="canceled"
    fail=post(jobs,dict(request="retry",kind="video",ttl_ms=500,fault="render"))
    failed=jobs+"/"+fail["id"]
    tick(s,100)
    assert call(s.data,failed,a)["status"]=="failed"
    assert post(failed+"/retry",{})["attempt"]==2
    post(failed+"/retry",{},409)
    tick(s,100)
    assert download(s,call(s.data,failed,a)["output"],a)==video
    deliver=post(jobs,dict(request="deliver",kind="video",ttl_ms=500,fault="delivery"))
    delivery=jobs+"/"+deliver["id"]
    tick(s,100)
    assert call(s.data,delivery,a)["delivery"]=="failed"
    for _ in range(2):
        assert post(delivery+"/redeliver",{})["delivery"]=="delivered"
    inbox=call(s.data,base+"inbox",a)["events"]
    assert len(inbox)==len({e["event_id"] for e in inbox}) and sum(e["job_id"]==deliver["id"] for e in inbox)==1
    assert not call(s.data,base+"inbox",b)["events"]
    tick(s,501)
    call(s.data,target,a,expected=404)
    call(s.data,urlsplit(finished["output"]["url"]).path,a,expected=404)
    assert stats()["bytes"]==0
    quota=form("file","big.png","image/png",chart.ljust(262144,b"X"),purpose="batch")
    for _ in range(4):
        raw(s,files,a,quota,headers=multipart)
    raw(s,files,a,quota,413,multipart)
    assert stats()["bytes"]==1048576
    admin("purge")
    assert stats()["bytes"]==0
    short=post(files,dict(mime="text/plain",data=base64.b64encode(b"Test").decode(),ttl_ms=5))
    cached=post(base+"cache",dict(file_id=short["id"],ttl_ms=500))
    expiring=post(jobs,dict(request="expire",kind="batch",files=[short["id"]],ttl_ms=200))
    tick(s,100)
    assert call(s.data,jobs+"/"+expiring["id"],a)["status"]=="failed"
    call(s.data,base+"cache/"+cached["id"],a,expected=404)
    assert stats()["bytes"]==0
    pending=post(jobs,dict(request="interrupted",kind="video",ttl_ms=200))
    tick(s,20)
    assert base64.b64decode(call(s.data,jobs+"/"+pending["id"],a)["preview"])==preview
    packet=admin("checkpoint",id=pending["id"])
    assert "data" not in packet and len(json.dumps(packet))<1024
    return packet,pending["id"]


inventory()
with Server(exe) as s:
    packet,prior=check(s)
    s.proc.kill()
    s.proc.wait()
with Server(exe) as s:
    tick(s)
    kid,key=scoped(s)
    def restore(value,code):
        return call(s.control,control,s.owner,"POST",dict(action="restore",key_id=kid,packet=value),code)
    bad=deepcopy(packet)
    bad["snapshot"]["age"]=99
    restore(bad,400)
    restored=restore(packet,200)["id"]
    assert restored!=prior
    restore(packet,409)
    path=jobs+"/"+restored
    assert call(s.data,path,key)["status"]=="processing"
    tick(s,79)
    assert not call(s.data,path,key)["done"]
    tick(s,1)
    output=call(s.data,path,key)["output"]
    assert download(s,output,key)==video
    tick(s,100)
    call(s.data,urlsplit(output["url"]).path,key,expected=404)
print("M40: five verified assets, binary reads, multipart, job restart, delivery retries, expiry, quotas and cleanup passed")
