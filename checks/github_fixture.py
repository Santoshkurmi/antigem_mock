"""Disposable GitHub REST responses and a real bare Git smart HTTP backend."""
import json
from pathlib import Path
import subprocess
import sys
import threading
from urllib.parse import urlsplit
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"support"))
from github_broker import Broker

GIT="/usr/bin/git"
NAME="fixture/shop"


def environment():
    return dict(PATH="/usr/bin:/bin",LC_ALL="C",GIT_CONFIG_GLOBAL="/dev/null",GIT_CONFIG_NOSYSTEM="1")


class GitHub:
    def __init__(self,root,existing=False):
        self.root=root
        self.repo=root/"shop.git"
        self.auth=True
        self.protected=False
        self.private=True
        self.wrong=False
        self.stale=False
        self.fault=""
        self.pushes=0
        self.reads=0
        self.posts=[]
        self.server=Broker(self.request,"fixture",NAME,["main","parallel"])
        self.keys=self.server.keys
        if existing:
            self.create()
        self.thread=threading.Thread(target=self.server.serve_forever,daemon=True)
        self.thread.start()

    def create(self):
        subprocess.run([GIT,"init","--quiet","--bare","--initial-branch=main",str(self.repo)],
                       check=True,env=environment(),timeout=4)
        self.git("config","http.receivepack","true")

    def git(self,*args):
        return subprocess.check_output([GIT,"--git-dir="+str(self.repo),*args],env=environment(),
                                       timeout=4).decode().strip()

    def head(self,branch="main"):
        if not self.repo.exists():
            return ""
        return self.git("for-each-ref","--format=%(objectname)","refs/heads/"+branch)

    def profile(self,name="broker",push=True,create=True):
        return self.server.issue(self.root/(name+".json"),push=push,create=create)

    def __enter__(self):
        return self

    def __exit__(self,*args):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=3)

    def rest(self,method,path,body):
        self.reads+=1
        if not self.auth:
            return 401,{}
        if method=="GET" and path=="/user":
            return 200,dict(login="other" if self.wrong else "fixture")
        repo=dict(full_name=NAME,private=self.private)
        if method=="POST" and path=="/user/repos":
            if json.loads(body)!=dict(name="shop",private=True) or self.repo.exists():
                return 409,{}
            self.posts.append(json.loads(body))
            self.create()
            return 201,repo
        if not self.repo.exists() or method!="GET":
            return 404,{}
        if path=="/repos/"+NAME:
            return 200,repo
        if path.startswith("/repos/"+NAME+"/branches/"):
            branch=path.split("/")[-1]
            head=self.head(branch)
            if head:
                return 200,dict(name=branch,protected=self.protected,commit=dict(sha="1"*40 if self.stale else head))
        return 404,{}

    def request(self,method,host,path,headers,body):
        assert "Authorization" not in headers
        if host=="api.github.com":
            code,data=self.rest(method,path,body)
            return code,"application/json",json.dumps(data).encode()
        assert host=="github.com" and path.startswith("/fixture/shop.git/")
        uri=urlsplit(path)
        push=method=="POST" and uri.path.endswith("/git-receive-pack")
        if push and self.fault=="before":
            self.fault=""
            return 503,"",b""
        env=environment()
        env.update(GIT_PROJECT_ROOT=str(self.root),GIT_HTTP_EXPORT_ALL="1",PATH_INFO=uri.path.removeprefix("/fixture"),
                   QUERY_STRING=uri.query,REQUEST_METHOD=method,CONTENT_LENGTH=str(len(body)),
                   CONTENT_TYPE=headers.get("Content-Type",""),REMOTE_USER="fixture",REMOTE_ADDR="127.0.0.1")
        output=subprocess.check_output([GIT,"http-backend"],input=body,env=env,timeout=6,stderr=subprocess.DEVNULL)
        header,payload=output.split(b"\r\n\r\n",1)
        fields=dict(line.split(": ",1) for line in header.decode().split("\r\n"))
        if push:
            self.pushes+=1
            if self.fault=="after":
                self.fault=""
                return 503,"",b""
        return 200,fields["Content-Type"],payload


if __name__=="__main__":
    root=Path(sys.argv[1])
    with GitHub(root,existing=True) as fixture:
        config=fixture.profile()
        print(json.dumps(dict(profile=str(config),repository=NAME)),flush=True)
        sys.stdin.readline()
