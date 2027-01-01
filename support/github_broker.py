"""Host adapter for the simulator's GitHub broker profile.

The host supplies an authenticated, bounded transport. It owns credentials,
outbound policy and cancellation. No live transport, listener or credential
discovery starts on import. See docs/service-sync.md.
"""
from http.server import BaseHTTPRequestHandler,HTTPServer
import json
import os
import re
import secrets
import time

LIMIT=16*1024*1024
NULL="0"*40
API="api.github.com"
GIT="github.com"


class Refused(Exception):
    def __init__(self,status):
        self.status=status


def require(condition,status=403):
    if not condition:
        raise Refused(status)


def oid(value):
    return isinstance(value,str) and re.fullmatch("[0-9a-f]{40}",value)


class Broker(HTTPServer):
    def __init__(self,request,account,repository,branches,revoke=None):
        owner,repo=repository.split("/")
        require(all(re.fullmatch("[A-Za-z0-9_][A-Za-z0-9_-]{0,63}",part)
                    for part in (owner,repo,account,*branches)))
        require(1<=len(branches)<=16)
        self.request_host=request
        self.account=account
        self.repository=repository
        self.branches=frozenset(branches)
        self.revoke=revoke
        self.keys={}
        self.permits={}
        super().__init__(("127.0.0.1",0),Handler)

    def issue(self,path,*,create=False,push=False):
        """Write one private launch profile outside every checkout."""
        require(not create or self.repository.startswith(self.account+"/"))
        key=secrets.token_hex(32)
        data=dict(schema="antigem.github/v1",account=self.account,repository=self.repository,
                  branches=sorted(self.branches),create=create,push=push,key=key,port=self.server_port)
        with os.fdopen(os.open(path,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600),"w") as output:
            json.dump(data,output)
        self.keys[key]=data
        return path

    def rest(self,path,create=None,optional=False):
        method="POST" if create else "GET"
        body=json.dumps(create).encode() if create else b""
        status,_,raw=self.request_host(method,API,path,{"Accept":"application/vnd.github+json",
                                                    "Content-Type":"application/json"},body)
        if status==404 and optional:
            return None
        require(status==(201 if create else 200),status if status in [401,403,409] else 503)
        require(len(raw)<=1024*1024,503)
        result=json.loads(raw)
        require(isinstance(result,dict))
        return result

    def inspect(self,branch):
        require(self.rest("/user").get("login")==self.account,401)
        path="/repos/"+self.repository
        repo=self.rest(path,optional=True)
        if repo is None:
            return dict(exists=False,private=True,protected=False,tip="")
        require(repo.get("full_name")==self.repository and isinstance(repo.get("private"),bool))
        ref=self.rest(path+"/branches/"+branch,optional=True)
        if ref is None:
            return dict(exists=True,private=repo["private"],protected=False,tip="")
        require(ref["name"]==branch and oid(ref["commit"]["sha"]) and isinstance(ref["protected"],bool))
        return dict(exists=True,private=repo["private"],protected=ref["protected"],tip=ref["commit"]["sha"])

    def control(self,key,scope):
        require(key in self.keys,401)
        profile=self.keys[key]
        require(set(scope)=={"account","repository","branch","op","base","commit","review","private"})
        require(scope["account"]==self.account and scope["repository"]==self.repository)
        branch,op=scope["branch"],scope["op"]
        require(branch in self.branches and isinstance(scope["private"],bool))
        now=time.monotonic()
        self.permits={k:v for k,v in self.permits.items() if v[2]>now}
        if op=="revoke":
            if self.revoke:
                self.revoke()
            del self.keys[key]
            self.permits={k:v for k,v in self.permits.items() if v[0]!=key}
            return dict(revoked=True)
        state=self.inspect(branch)
        if op=="inspect":
            return state
        if op in ("create","push"):
            require(re.fullmatch("[0-9a-f]{64}",scope["review"]))
        if op=="create":
            require(profile["create"] and scope["private"] and not state["exists"] and not scope["commit"] and not scope["base"])
            repo=self.rest("/user/repos",dict(name=self.repository.split("/")[1],private=True))
            require(repo.get("private") is True and repo.get("full_name")==self.repository)
            return dict(created=True)
        require(op in ("confirm","fetch","push") and state["exists"])
        require(scope["base"]==state["tip"] and state["private"]==scope["private"],409)
        if op=="push":
            require(profile["push"] and oid(scope["commit"]) and scope["commit"]!=NULL)
            require(not state["protected"],423)
        elif op=="fetch":
            require(oid(state["tip"]))
        require(len(self.permits)<128,503)
        permit=secrets.token_hex(32)
        self.permits[permit]=(key,scope,now+15)
        return dict(permit=permit)

    def transfer(self,token,method,path,body):
        require(token in self.permits,401)
        key,scope,until=self.permits[token]
        require(until>time.monotonic() and key in self.keys,401)
        op=scope["op"]
        service="git-receive-pack" if op=="push" else "git-upload-pack"
        prefix="/"+self.repository+".git/"
        headers={}
        if method=="GET":
            require(path==prefix+"info/refs?service="+service and not body)
            if op=="confirm":
                del self.permits[token]
        else:
            require(method=="POST" and path==prefix+service and op!="confirm")
            del self.permits[token]
            if op=="push":
                state=self.inspect(scope["branch"])
                require(state["tip"]==scope["base"] and state["private"]==scope["private"],409)
                require(not state["protected"],423)
                end=int(body[:4],16)
                require(body[end:end+4]==b"0000")
                require(body[4:end].split(b"\0",1)[0].split()==[
                    (scope["base"] or NULL).encode(),scope["commit"].encode(),
                    ("refs/heads/"+scope["branch"]).encode()])
            else:
                # Git v0. Every requested object must be the approved tip.
                offset=0
                wants=[]
                while offset<len(body):
                    n=int(body[offset:offset+4],16)
                    if not n:
                        break
                    require(n>=4 and offset+n<=len(body))
                    line=body[offset+4:offset+n]
                    if line.startswith(b"want "):
                        wants.append(line.split()[1])
                    offset+=n
                require(wants==[scope["base"].encode()])
            headers["Content-Type"]="application/x-"+service+"-request"
        status,mime,raw=self.request_host(method,GIT,path,headers,body)
        expected="application/x-"+service+("-advertisement" if method=="GET" else "-result")
        require(status==200 and mime==expected and len(raw)<=LIMIT,503)
        return mime,raw


class Handler(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(10)

    def log_message(self,*args):
        pass

    def route(self):
        require(self.headers.get("Host")=="127.0.0.1:"+str(self.server.server_port))
        require(not self.headers.get("Transfer-Encoding"),413)
        size=int(self.headers.get("Content-Length",0))
        require(0<=size<=LIMIT,413)
        auth=self.headers.get("Authorization","")
        require(auth.startswith("Bearer "),401)
        key=auth[7:]
        body=self.rfile.read(size)
        require(len(body)==size,400)
        if self.path=="/v1/github" and self.command=="POST":
            require(size<=16384,413)
            scope=json.loads(body)
            data=self.server.control(key,scope)
            return "application/json",json.dumps(dict(scope=scope,data=data)).encode()
        return self.server.transfer(key,self.command,self.path,body)

    def do_POST(self):
        status=200
        try:
            mime,body=self.route()
        except Refused as error:
            status,mime,body=error.status,"application/json",b"{}"
        except Exception:
            status,mime,body=503,"application/json",b"{}"
        self.send_response(status)
        self.send_header("Content-Type",mime)
        self.send_header("Content-Length",str(len(body)))
        self.send_header("Cache-Control","no-store")
        self.send_header("Connection","close")
        self.end_headers()
        self.wfile.write(body)

    do_GET=do_POST
