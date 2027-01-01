"""Independent CSV and XML readers, Zeep bindings and real interrupted HTTP bodies."""
from copy import deepcopy
import csv
import http.client
import io
import json
from pathlib import Path
import socket
import sys
import tempfile
from urllib.parse import urlsplit
from xml.etree import ElementTree as ET

from server import Server, call, raw
from services import exe, cli, manage, inspect
from service_behavior import install
sys.path.insert(0, str(Path("target/protocol-clients").resolve()))
from lxml import etree
# Restrict urllib3's import-time interface probe to the IPv4-only test profile.
# The external syscall observer still sees every process and socket.
ipv6 = socket.has_ipv6
try:
    socket.has_ipv6 = False
    import zeep
    import requests
    from zeep.transports import Transport
finally:
    socket.has_ipv6 = ipv6

project = json.loads(Path("examples/service-documents.json").read_text())
base = project["services"][0]["config"]
prefix = "/services/v1/paper/"
ctl = "/control/v1/service-documents"
namespace = "{urn:antigem:documents}"
action = "urn:antigem:Mirror"
wsdl = Path("crates/cli/src/server/custom/services/documents/mirror.wsdl").read_bytes()


def op(s, kind, body, assertions, status=200, expected=1, key_id=1):
    return call(s.control, ctl, s.owner, "POST", dict(action="documents_check", service="paper",
                key_id=key_id, expected=expected, body=body, kind=kind, assertions=assertions, action_name=action), status)


def report(s):
    return call(s.control, ctl, s.owner, "POST", dict(action="documents_status"))


def send(s, kind, text, media, status=200, headers=None):
    uri = urlsplit(s.data)
    c = http.client.HTTPConnection(uri.hostname, uri.port, timeout=4)
    try:
        c.request("POST", prefix+kind, text.encode() if isinstance(text,str) else text,
                  {**s.test, "Content-Type": media, **(headers or {})})
        r = c.getresponse()
        body = r.read()
        assert r.status == status, (kind, r.status, status, body[:96])
        assert r.getheader("x-content-type-options") == "nosniff"
        if status in (200,500):
            assert "sandbox" in r.getheader("content-security-policy")
            assert r.getheader("content-type").split(";")[0] == media.split(";")[0]
            if kind in ("html","custom","csv"):
                assert r.getheader("content-disposition") == "attachment"
        return body
    finally:
        c.close()


def documents(s, ready):
    status = report(s)
    assert status["wsdl"].encode() == wsdl
    profile, = status["profiles"]
    templates, media = profile["examples"], profile["media"]
    for key in ["text", "custom", "html", "csv", "xml"]:
        v = templates[key]
        assert send(s, key, v, media[key]+'; charset="UTF-8"') == v.encode()
    # The html response remains a download and Studio shows it as text.
    inert = "<script>window.documentMarker = true</script>"
    assert send(s, "html", inert, "text/html") == inert.encode()
    csv_text = templates["csv"]
    rows = list(csv.reader(io.StringIO(csv_text, newline=""), strict=True))
    assert rows[0] == ["id", "label", "label"] and rows[1][2] == 'Cold "brew"'
    assert rows[2][1] == "Milk\nand tea"
    checks = {"/rows/0/2": rows[1][2], "/columns/2":"label", "/rows/1/2": "कफी"}
    result = op(s, "csv", csv_text, checks)
    assert result["fields"] == dict(columns=rows[0], rows=rows[1:]) and result["passed"]
    assert op(s, "csv", csv_text, {"/rows/0/1":"wrong"})["failed"] == ["/rows/0/1"]
    op(s, "text", "ok", {"/rows/../bad":"x"}, 400)
    op(s, "text", "ok", {}, 409, expected=0)
    op(s, "text", "ok", {}, 403, key_id=900)
    for bad in ['a,b\n"unfinished,y', 'a,b\nx', 'a,b\nx"y,z', 'a,b\n"x"y,z']:
        send(s,"csv",bad,"text/csv",400)
    xml = templates["xml"].replace("<d:", "<m:").replace("</d:", "</m:").replace("xmlns:d=", "xmlns:m=")
    parsed = ET.fromstring(send(s,"xml",xml,"application/xml"))
    assert parsed.tag == namespace+"Mirror"
    assert [v.text for v in parsed.findall(namespace+"Line")] == base["mirror"]["lines"]
    args = dict(action="documents_check", service="paper", key_id=1, kind="xml", expected=1,
                body=xml, assertions={"/lines/0":"  Mug & tea  ", "/reference":"cid:blue_mug"})
    assert cli(ready, "POST", ctl, json.dumps(args))["passed"]
    for bad in [xml[:-5], xml.replace("urn:antigem:documents","urn:other"),
                xml.replace("blue_mug","other"), "<?xml version='1.0' encoding='latin1'?>"+xml,
                '<!DOCTYPE x SYSTEM "https://example.invalid/test">'+xml,
                '<!DOCTYPE x [<!ENTITY a "a"><!ENTITY b "&a;&a;">]>'+xml.replace("कफी","&b;"),
                xml.replace("कफी","<unknown/>"), xml.replace("कफी","<?test x?>")]:
        send(s, "xml", bad, "application/xml", 400)
    for bad in [b"\xff", b"text\x00", b"broken\xe2\x82"]:
        send(s, "text", bad, "text/plain", 400)
    for mime in ["text/plain; charset=latin1", "text/plain; charset=utf-8; charset=utf-8","text/xml"]:
        send(s, "text", "x", mime, 415)
    send(s,"text",b"x"*131073,"text/plain",413)
    header = ("POST "+prefix+"text HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
              "Content-Type: text/plain\r\nContent-Length: 131072\r\nConnection: close\r\n\r\n")
    with raw(s, header) as sock:
        sock.sendall(b"x"*65536)
        sock.shutdown(socket.SHUT_WR)
        assert not sock.recv(1024).startswith(b"HTTP/1.1 200")
    assert send(s,"text",b"y"*131072,"text/plain") == b"y"*131072
    assert report(s) == status
    call(s.control, ctl, s.test, "POST", dict(action="documents_status"), 401)


def soap(s):
    assert zeep.__version__ == "4.3.1"
    with requests.Session() as session:
        session.trust_env=False
        session.headers.update(s.test)
        client = zeep.Client(io.BytesIO(wsdl), settings=zeep.Settings(forbid_dtd=True, forbid_entities=True,
                             forbid_external=True), transport=Transport(session=session, operation_timeout=4))
        for version in ("11","12"):
            kind = "soap"+version
            service = client.create_service(namespace+"Mirror"+version, s.data+prefix+kind)
            lines = ["  Tea & <coffee>  ", "चिया", "line1\nline2"]
            header = etree.Element(namespace+"Trace")
            header.text = "north"
            v = service.Mirror(Line=lines, Reference="cid:blue_mug", _soapheaders=[header])
            assert v.Line == lines and v.Reference == "cid:blue_mug"
            for opts, code in [({"_soapheaders":[header], "Reference":"cid:missing"}, "document_xml"),
                               ({}, "document_header")]:
                try:
                    service.Mirror(Line=lines, **opts)
                    raise AssertionError("SOAP fault missing")
                except zeep.exceptions.Fault as e:
                    assert e.message == code, e.message
            template = report(s)["profiles"][0]["examples"][kind]
            media, headers = ("text/xml",{"SOAPAction": '"'+action+'"'}) if version=="11" else (
                'application/soap+xml; action="'+action+'"', {})
            if version=="12":
                send(s, kind, template, media, 415, {"SOAPAction":"urn:other"})
            assert op(s, kind, template, {"/trace":"north","/lines/1":"कफी"})["passed"]
            for wrong, code in [(template.replace("d:Mirror","d:Other"),"document_operation"),
                                (template.replace("e:Envelope", "e:Invalid"), "document_version"),
                                (template.replace("d:Trace","d:Unknown"),"document_header"),
                                (template[:-5], "document_xml")]:
                fault = ET.fromstring(send(s, kind, wrong, media, 500, headers))
                assert code in "".join(fault.itertext())
                assert op(s,kind,wrong,{"/fault":code})["passed"]


def run():
    with tempfile.TemporaryDirectory() as tmp:
        ready = Path(tmp)/"ready.json"
        with Server(exe, "--services", "--ready", str(ready)) as s:
            if not inspect(s)["websocket"]:
                manage(s, "preview", 400, expected=0, project=project)
                call(s.control, ctl, s.owner, "POST", dict(action="documents_status"), 404)
                print("M57E: non-realtime build refused document services")
                return
            changed = deepcopy(project)
            config = changed["services"][0]["config"]
            for invalid in [wsdl.replace(b"<types>", b'<types><import location="https://example.invalid"/>'),
                            wsdl.replace(b'literal', b'encoded'), wsdl[:-5]]:
                config["wsdl"] = list(invalid)
                manage(s, "preview", 400, expected=0, project=changed)
            config["wsdl"] = list(wsdl)
            install(s, changed)
            documents(s, ready)
            soap(s)
            config["custom_mime"] = "application/vnd.changed"
            install(s, changed)
            send(s, "custom", "card", "application/vnd.changed")
            send(s, "custom", "card", base["custom_mime"], 415)
            manage(s, "restore", expected=2)
            send(s, "custom", "card", base["custom_mime"])
            send(s, "custom", "card", "application/vnd.changed", 415)
    print("M57E: Zeep 4.3.1 SOAP 1.1 and 1.2, CSV and XML readers, fault envelopes, inert media, cancellation and rollback passed")


if __name__ == "__main__":
    run()
