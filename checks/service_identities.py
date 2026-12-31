"""Application identities are synthetic, scoped and distinct from host access."""
import base64
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import http.client
import json
from pathlib import Path
import socket
import sys
import tempfile
from urllib.parse import urlsplit
from server import Server, call, bearer, raw
from services import manage, inspect
from accounts import advance, control

exe = str(Path(sys.argv[1]).resolve())
example = json.loads(Path("examples/service-identities.json").read_text())
admin = "/control/v1/service-identities"
prefix = "/services/v1/shop"
orders = "/shops/north/buyers/ada/orders"
auth = "/_auth/"


def exercise(s):
    control(s, "pause")
    # Same requests can be simulated by handle-free claims in review and tests.
    sample = dict(method="GET", target=prefix + orders, account="default",
                  principal=dict(subject="ada", scheme="bearer"))
    spec = deepcopy(example)
    spec["services"].append(dict(kind="ai", id="provider"))
    policy = spec["services"][0]["identity"]
    alice = policy["subjects"]["ada"]
    policy["subjects"]["bad"] = dict(alice, audience="other")
    policy["subjects"]["limited"] = dict(alice, scopes=[])
    policy["subjects"]["other"] = dict(alice, roles=["guest"])
    def preview(code, **changes):
        return manage(s,"preview",code,expected=0,project=spec,sample=dict(sample,**changes))
    preview(403,target=prefix+orders.replace("ada","ben"))
    preview(401,principal=None)
    preview(401,principal=dict(subject="bad",scheme="bearer"))
    draft=preview(200)
    assert json.loads(base64.b64decode(draft["response"]["base64"])) == dict(buyer="ada",shop="north",via="bearer")
    manage(s,"activate",expected=0,project=spec,reviewed=draft["review"])
    tokens=[]
    def operator(action,status=200,**params):
        return call(s.control,admin,s.owner,"POST",dict(params,action=action),status)

    def issue(subject,key=1,ttl=90000,version=1):
        item=operator("provision",service="shop",subject=subject,key_id=key,expected=version,ttl_ms=ttl)
        assert set(item)=={"handle","revision","expires_ms"}
        credentials=operator("reveal",expected=version,handle=item["handle"])
        operator("reveal",403,expected=version,handle=item["handle"])
        basic=base64.b64encode((credentials["username"]+":"+credentials["password"]).encode()).decode()
        tokens.extend([basic,*credentials.values()])
        return item["handle"],{"Authorization":"Basic "+basic},{"X-Api-Key":credentials["api_key"]}

    def send(target,fields=None,status=200,key=None):
        endpoint=urlsplit(s.data)
        client=http.client.HTTPConnection(endpoint.hostname,endpoint.port,timeout=6)
        try:
            headers={"X-Mock-Service-Key":key or s.keys["test"],**(fields or {})}
            client.request("POST" if target.startswith(auth) else "GET",prefix+target,headers=headers)
            response=client.getresponse()
            result=json.loads(response.read())
            if status is not None:
                assert response.status==status,(target,response.status,status)
            if response.status==401 and not key:
                assert response.getheader("www-authenticate") and result["error"]["code"]=="login_required"
            if response.status==429:
                assert result["error"]["code"]=="try_later" and response.getheader("retry-after")=="1"
            return response.status,result,response.getheader("set-cookie")
        finally:
            client.close()

    def credentials(result):
        _,data,cookie=result
        assert "HttpOnly" in cookie and "SameSite=Strict" in cookie
        tokens.extend([cookie.split(";")[0],data["access_token"],data["refresh_token"]])
        return bearer(data["access_token"]),bearer(data["refresh_token"]),{"Cookie":cookie.split(";")[0]}

    call(s.control,admin,s.test,"POST",dict(action="identities"),401)
    call(s.data,admin,s.test,"POST",dict(action="identities"),404)
    assert send("/welcome")[1]=={"guest":True}
    send(orders,status=401)
    send(orders,{"Authorization":"Basic invalid"},401)
    handle,basic,api=issue("ada")
    send(orders,dict(basic,**api),401)
    send(orders,api,key=s.issue(scopes=["service"],label="default",ttl_seconds=60)["test"],status=401)
    assert send(orders,basic)[1]["via"]=="basic"
    assert send(orders,api)[1]["via"]=="api_key"
    send(orders.replace("ada","ben"),basic,403)
    send(orders.replace("north","south"),basic,403)
    for name,code in [("hold",403),("limited",403),("other",403),("bad",401)]:
        _,denied,_=issue(name)
        send(orders.replace("ada",name),denied,code)
    login=send(auth+"login",basic)
    access,refresh,cookie=credentials(login)
    assert send(orders,access)[1]["via"]=="bearer"
    assert send(orders,cookie)[1]["via"]=="cookie"
    send(orders,dict(access,**cookie),401)
    send(orders,refresh,401)
    call(s.control,admin,access,"POST",dict(action="identities"),401)
    send(orders,key=login[1]["access_token"],status=401)
    call(s.data,"/openai/v1/models",access,expected=401)
    call(s.data,"/openai/v1/models",s.test,expected=403)
    call(s.data,"/openai/v1/models",dict(access,**{"X-Mock-Service-Key":s.keys["test"]}),expected=401)
    call(s.control,admin,dict(s.owner,**{"X-Mock-Service-Key":s.keys["test"]}),"POST",dict(action="identities"),401)
    advance(s,4999)
    send(orders,access)
    advance(s,1)
    send(orders,access,401)
    send(orders,cookie,401)
    with ThreadPoolExecutor(2) as workers:
        responses=list(workers.map(lambda _:send(auth+"refresh",refresh,None),range(2)))
    assert sorted(code for code,_,_ in responses)==[200,401]
    newer,rotation,new_cookie=credentials(next(v for v in responses if v[0]==200))
    send(orders,newer)
    send(auth+"refresh",refresh,401)
    # Rotate and discard the reply. Old proofs are unusable. Start a fresh login.
    with raw(s,f"POST {prefix}{auth}refresh HTTP/1.1\r\nHost: HOST\r\nX-Mock-Service-Key: KEY\r\n"
             f"Authorization: {rotation['Authorization']}\r\nContent-Length: 0\r\n\r\n") as sock:
        assert sock.recv(16,socket.MSG_PEEK).startswith(b"HTTP/1.1 200")
    send(auth+"refresh",rotation,401)
    send(orders,new_cookie,401)
    send(orders,newer,401)
    access,refresh,cookie=credentials(send(auth+"login",api))
    # A truncated logout must not change the session.
    with raw(s,f"POST {prefix}{auth}logout HTTP/1.1\r\nHost: HOST\r\nX-Mock-Service-Key: KEY\r\n"
             f"Authorization: {access['Authorization']}\r\nContent-Length: 4\r\n\r\nx") as sock:
        sock.shutdown(socket.SHUT_WR)
        sock.recv(4096)
    send(orders,cookie)
    assert "Max-Age=0" in send(auth+"logout",cookie)[2]
    send(orders,access,401)
    send(auth+"refresh",refresh,401)
    _,expiring,_=issue("ben")
    _,expired_refresh,_=credentials(send(auth+"login",expiring))
    advance(s,30000)
    send(auth+"refresh",expired_refresh,401)
    assert operator("revoke",expected=1,handle=handle)["revoked"]
    send(orders,api,401)
    stale,basic2,_=issue("ada",ttl=100)
    access2,refresh2,_=credentials(send(auth+"login",basic2))
    advance(s,100)
    send(orders,access2,401)
    send(auth+"refresh",refresh2,401)
    assert stale not in str(operator("identities"))
    assert operator("revoke_issuer",expected=1,service="shop")["revoked"]>0
    assert not operator("identities")["entries"]
    snapshot=json.dumps(inspect(s))
    assert not any(token in snapshot for token in tokens)
    files="/control/v1/service-files"
    def file_request(action,status=200,**kwargs):
        return call(s.control,files,s.owner,"POST",dict(slot="saved",action=action,**kwargs),status)
    file_request("project_create",project=spec)
    safe=file_request("project_open")
    assert not any(t in json.dumps(safe) for t in tokens)
    for marker in (tokens[0],tokens[1],tokens[-2]):
        rejected=file_request("project_draft",400,expected=1,changes=[dict(op="put",kind="tests",
            value=dict(id="leak",request="absent",status=200,json=marker))])
        assert rejected["error"]["code"]=="invalid_project_file"
    assert file_request("project_open")==safe
    tampered=deepcopy(spec)
    tampered["services"][0]["document"]["routes"][0]["response"]["records"]=[tokens[0]]
    manage(s,"preview",400,expected=1,project=tampered)
    assert "mock-test-app-" not in json.dumps(inspect(s))
    rate=deepcopy(example)
    rate["services"][0]["identity"]["quota"]=dict(calls=2,window_ms=900)
    draft=manage(s,"preview",expected=1,project=rate)
    manage(s,"activate",expected=1,project=rate,reviewed=draft["review"])
    _,limited,_=issue("ada",version=2)
    send(orders,limited)
    send(orders,limited)
    send(orders,limited,429)
    advance(s,900)
    send(orders,limited)
    manage(s,"restore",expected=2)
    send(orders,limited,401)
    assert not operator("identities")["entries"]


with tempfile.TemporaryDirectory() as tmp:
    with Server(exe,"--services","--service-root",tmp) as server:
        exercise(server)
        server.shutdown()
print("M51A: host separation, login, roles, cross-tenant denial, expiry, competing refresh, logout and quotas passed")
