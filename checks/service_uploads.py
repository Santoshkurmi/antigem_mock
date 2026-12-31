"""Independent multipart bytes, images, receipt reconciliation and access checks."""
import base64
import hashlib
import http.client
import json
import socket
import struct
import subprocess
import sys
from copy import deepcopy
from pathlib import Path
from urllib.parse import urlsplit
import zlib

from accounts import advance, control
from server import Server, raw, bearer, call
from services import manage, inspect

exe = str(Path(sys.argv[1]).resolve())
example = json.loads(Path("examples/service-uploads.json").read_text())
prefix = "/services/v1/listings"
boundary = "fixtureBoundaryM51B"
multipart = "multipart/form-data; boundary=" + boundary
png = Path("fixtures/media/chart-16x12.png").read_bytes()
jpeg = subprocess.check_output(["ffmpeg", "-nostdin", "-loglevel", "error", "-f", "lavfi",
                                "-i", "color=c=blue:s=24x16", "-frames:v", "1", "-c:v", "mjpeg",
                                "-threads", "1", "-f", "image2pipe", "pipe:1"],timeout=8)
doc1 = b"%PDF-1.4\nSYNTH_DOCUMENT_01\n%%EOF"
doc2 = b"fixture\r\n--fixtureBoundaryM51BXcontent"
octets = "application/octet-stream"


def parts(photo=png, mime="image/png", filename="test.png", document="other.bin", extra=None):
    values = [("metadata", None, "application/json", b'{"title":"Lamp"}'),
              ("tag", None, None, b"one"), ("photo", filename, mime, photo),
              ("document", "guide.pdf", "application/pdf", doc1),
              ("tag", None, "text/plain", b"two"), ("document", document, octets, doc2)]
    return values+(extra or [])


def encode(entries):
    data = bytearray()
    for name, filename, mime, body in entries:
        head = f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"'
        if filename is not None:
            head += f'; filename="{filename}"'
        if mime:
            head += "\r\nContent-Type: "+mime
        data.extend(head.encode()+b"\r\n\r\n"+body+b"\r\n")
    return bytes(data)+f"--{boundary}--\r\n".encode()


def request(s, verb, path, status, data=b"", mime=None, op=None, key=None, run="day", chunks=False, download=False):
    addr=urlsplit(s.data)
    conn=http.client.HTTPConnection(addr.hostname,addr.port,timeout=6)
    headers={**(key or s.test),"x-mock-run":run}
    if op:
        headers["x-mock-operation"]=op
    if mime:
        headers["Content-Type"]=mime
    try:
        body=(data[n:n+3] for n in range(0,len(data),3)) if chunks else data
        conn.request(verb,prefix+path,body=body,headers=headers,encode_chunked=chunks)
        reply=conn.getresponse()
        payload=reply.read()
        assert reply.status==status,(verb,path,reply.status,status,payload[:96])
        if download:
            assert reply.getheader("content-disposition")=="attachment"
            assert reply.getheader("content-type")==octets
            assert reply.getheader("x-content-type-options")=="nosniff"
            return payload
        if op and status in (200,201):
            assert reply.getheader("x-service-upload")==op
        return json.loads(payload)
    finally:
        conn.close()


def activate(s,project):
    reviewed=manage(s,"preview",expected=0,project=project)
    manage(s,"activate",expected=0,reviewed=reviewed["review"],project=project)


def exercise(s):
    control(s,"pause")
    definition=deepcopy(example)
    service=definition["services"][0]
    for name,settings in [("raw",dict(mode="raw",field="data",ttl_ms=30000)),
                          ("inline",dict(mode="base64",field="data",media="image/png",ttl_ms=30000))]:
        service["document"]["routes"].append(dict(id=name,path="/"+name,method="POST",auth="default",
            extract=dict(size="file.data.size",ref="file.data.id"),
            response=dict(status=201,framing="json",records=[{"size":{"$get":"size"},"ref":{"$get":"ref"}}])))
        service["uploads"][name]=settings
    fixture=service["uploads"]["photo"]["fixtures"][0]
    original=dict(method="POST",account="default",target=prefix+"/photo",fixture=fixture)
    check=manage(s,"preview",expected=0,project=definition,sample=original)
    assert json.loads(base64.b64decode(check["response"]["base64"]))==dict(pixels=192,format="png",label="synthetic-chart")
    for bad in [dict(fixture,sha256="0"*64),dict(fixture,source="https://example.invalid/p.png")]:
        manage(s,"preview",400,expected=0,project=definition,sample=dict(original,fixture=bad))
    activate(s,definition)
    sample=encode(parts())
    info=request(s,"POST","/listing",201,sample,multipart,"one",chunks=True)
    assert (info["title"],info["width"],info["height"],info["tags"])==("Lamp",16,12,["one","two"])
    assert info["names"]==["guide.pdf","other.bin"]
    metadata=request(s,"GET","/_files/receipts/one",200)
    assert [row["index"] for row in metadata["files"]]==[2,3,5]
    assert [row["sha256"] for row in metadata["files"]]==[hashlib.sha256(data).hexdigest() for data in (png,doc1,doc2)]
    file_path="/_files/"+info["photo"]
    assert request(s,"GET",file_path,200,download=True)==png
    assert request(s,"GET","/_files/"+info["attachments"][1],200,download=True)==doc2
    assert request(s,"POST","/listing",201,sample,multipart,"one")==info
    request(s,"POST","/listing",409,sample.replace(b"Lamp",b"Desk"),multipart,"one")
    foreign=bearer(s.issue(scopes=["service"],label="default",ttl_seconds=120)["test"])
    for method in ("GET","DELETE","PUT"):
        request(s,method,file_path,404,key=foreign)
    request(s,"GET",file_path,404,run="elsewhere")
    request(s,"GET","/_files/receipts/one",404,key=foreign)
    image=request(s,"POST","/photo",200,jpeg,"image/jpeg","jpeg")
    assert image==dict(format="jpeg",pixels=384,label=None)
    inline=json.dumps(dict(data=base64.b64encode(png).decode())).encode()
    assert request(s,"POST","/inline",201,inline,"application/json","inline")["size"]==len(png)
    request(s,"POST","/inline",400,b'{"data":"invalid!"}',"application/json","broken")
    request(s,"POST","/photo",400,jpeg[:-2],"image/jpeg","broken")
    request(s,"POST","/photo",400,png[:-9],"image/png","broken")
    large=bytearray(png)
    large[16:24]=struct.pack(">II",1024,1024)
    large[29:33]=struct.pack(">I",zlib.crc32(large[12:29]))
    request(s,"POST","/photo",413,large,"image/png","broken")
    for case in [parts(photo=png[:-3]),parts(mime="image/jpeg"),parts(filename="../image.png"),
                 parts(filename="bad\\name.png"),parts(document="GUIDE.pdf"),parts(photo=b"bad")]:
        request(s,"POST","/listing",400,encode(case),multipart,"broken")
    request(s,"POST","/listing",413,encode(parts(extra=[("more",None,None,b"x")]*11)),multipart,"broken")
    request(s,"POST","/listing",400,sample[:-4],multipart,"broken")
    request(s,"GET","/_files/receipts/broken",404)
    # Close at a part boundary. No first file may be published.
    def packet(op):
        return (f"POST {prefix}/listing HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
                f"X-Mock-Run: day\r\nX-Mock-Operation: {op}\r\nContent-Type: {multipart}\r\n"
                f"Content-Length: {len(sample)}\r\n\r\n")
    with raw(s,packet("partial")) as sock:
        sock.sendall(sample.split(b'filename="guide.pdf"')[0])
        sock.shutdown(socket.SHUT_WR)
        sock.recv(4096)
    request(s,"GET","/_files/receipts/partial",404)
    with raw(s,packet("unseen")) as sock:
        sock.sendall(sample)
        assert sock.recv(16,socket.MSG_PEEK).startswith(b"HTTP/1.1 201")
    assert len(request(s,"GET","/_files/receipts/unseen",200)["files"])==3
    replaced=Path("fixtures/media/chart-64x48.png").read_bytes()
    assert request(s,"PUT",file_path,200,replaced,"image/png")["pixels"]==3072
    request(s,"PUT",file_path,415,jpeg,"image/jpeg")
    assert request(s,"GET",file_path,200,download=True)==replaced
    request(s,"DELETE",file_path,200)
    request(s,"GET",file_path,404)
    request(s,"POST","/listing",409,sample,multipart,"one")
    status=json.dumps(inspect(s)["decisions"])
    assert all(value not in status for value in ("test.png","SYNTH_DOCUMENT","Lamp","guide.pdf",info["photo"],"image/png"))
    advance(s,30000)
    request(s,"GET","/_files/receipts/one",404)
    assert manage(s,"attachments")["bytes"]==0
    renewed=request(s,"POST","/listing",201,sample,multipart,"one")
    assert renewed["photo"]!=info["photo"]
    assert all(a!=b for a,b in zip(renewed["attachments"],info["attachments"]))
    request(s,"GET","/_files/"+info["attachments"][0],404)
    assert manage(s,"attachments")["files"]==3
    assert manage(s,"purge_uploads",expected=1,key_id=1,run="day",service="listings")["purged"]==1
    assert manage(s,"attachments")["files"]==0
    request(s,"POST","/raw",413,b"x"*262145,octets,"limit")
    for i in range(4):
        request(s,"POST","/raw",201,b"x"*262144,octets,"limit"+str(i))
    request(s,"POST","/raw",413,b"z",octets,"full")
    assert request(s,"DELETE","/_files/",200)["purged"]==4
    ref=request(s,"POST","/raw",201,b"z",octets,"ok")["ref"]
    return definition,ref


def isolated_subjects(s):
    identity=json.loads(Path("examples/service-identities.json").read_text())["services"][0]["identity"]
    identity["routes"]={name:{"schemes":["api_key"]} for name in ("photo","listing")}
    source=deepcopy(example)
    source["services"][0]["identity"]=identity
    activate(s,source)
    ctl="/control/v1/service-identities"
    def actor(subject):
        handle=call(s.control,ctl,s.owner,"POST",dict(action="provision",expected=1,
                    key_id=1,service="listings",subject=subject,ttl_ms=60000))["handle"]
        key=call(s.control,ctl,s.owner,"POST",dict(action="reveal",expected=1,handle=handle))["api_key"]
        return {"X-Api-Key":key,"X-Mock-Service-Key":s.keys["test"]}
    ada,ben=actor("ada"),actor("ben")
    request(s,"POST","/photo",200,png,"image/png","private",key=ada)
    handle=request(s,"GET","/_files/receipts/private",200,key=ada)["files"][0]["id"]
    request(s,"GET","/_files/"+handle,404,key=ben)
    request(s,"GET","/_files/"+handle,404)
    assert request(s,"GET","/_files/"+handle,200,key=ada,download=True)==png


with Server(exe,"--services") as s:
    isolated_subjects(s)
    s.shutdown()
with Server(exe,"--services") as s:
    spec,ref=exercise(s)
    s.shutdown()
with Server(exe,"--services") as s:
    activate(s,spec)
    request(s,"GET","/_files/"+ref,404)
    request(s,"POST","/raw",201,b"x"*262144,octets,"first")
    s.shutdown()
print("M51B: streamed multipart, synthetic media, quota, identity, expiry, mutation, interruption and recovery passed")
