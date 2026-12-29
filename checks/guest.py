"""Boot a disposable offline Linux host with only the runtime and fixtures.

No network adapter, disks, host shares, external boot downloads or elevated
privileges. The guest sends a serial report and the test terminates QEMU.
"""
from pathlib import Path
import hashlib
import json
import os
import re
import selectors
import shutil
import stat
import subprocess
import sys
import tempfile
import time

binary=Path(sys.argv[1]).resolve()
kernel=Path(sys.argv[2]).resolve()
assert binary.is_file() and kernel.is_file()
qemu=shutil.which("qemu-system-x86_64")
assert qemu
pack=Path("examples/conversation.pack.json")
source=Path("examples/conversation.recording.json")
expected=subprocess.check_output([binary,"pack","run",pack],timeout=10).strip()
assert json.loads(expected)["pass"]
rules=subprocess.check_output([binary,"pack","rules",pack],timeout=10).strip()
manifest=subprocess.check_output([binary,"pack","inspect",pack],timeout=10).strip()
assert b"mock-test-" not in pack.read_bytes()
image=bytearray()
seen=set()


def entry(path,data=b"",mode=stat.S_IFREG|0o644,device=(0,0)):
    name=path.lstrip("/")
    if name in seen:return
    assert ".." not in Path(name).parts
    parent=Path(name).parent
    if str(parent)!=".":entry(str(parent),mode=stat.S_IFDIR|0o755)
    seen.add(name)
    raw=name.encode()+b"\0"
    fields=(len(seen),mode,0,0,1,0,len(data),0,0,*device,len(raw),0)
    image.extend(b"070701"+"".join(f"{n:08x}" for n in fields).encode()+raw)
    image.extend(b"\0"*(-len(image)%4))
    image.extend(data)
    image.extend(b"\0"*(-len(image)%4))


def program(file,dest):
    entry(dest,file.read_bytes(),stat.S_IFREG|0o755)
    for line in subprocess.check_output(["ldd",str(file)],text=True,timeout=8).splitlines():
        for name in re.findall(r"(?<!\S)(/[^ ]+)",line):
            assert name.startswith(("/lib","/usr/lib"))
            entry(name,Path(name).read_bytes(),stat.S_IFREG|0o755)


entry("dev/console",mode=stat.S_IFCHR|0o600,device=(5,1))
entry("dev/null",mode=stat.S_IFCHR|0o666,device=(1,3))
entry("tmp",mode=stat.S_IFDIR|0o700)
program(binary,"mock")
program(Path("/bin/sh"),"bin/sh")
entry("sample.pack",pack.read_bytes())
entry("source.json",source.read_bytes())
entry("init",b"""#!/bin/sh
export LD_LIBRARY_PATH=/usr/lib:/lib64:/usr/lib64:/lib
exec </dev/console >/dev/console 2>&1
set -e
echo PACK_HOST_READY
/mock pack inspect /sample.pack
/mock pack run /sample.pack
/mock pack rules /sample.pack
/mock pack seal /source.json --reviewed --out /tmp/copy.pack
/mock pack run /tmp/copy.pack
echo PACK_HOST_DONE
while read -r line;do :;done
""",stat.S_IFREG|0o700)
entry("TRAILER!!!",mode=0)
image.extend(b"\0"*(-len(image)%512))
with tempfile.TemporaryDirectory() as tmp:
    initrd=Path(tmp)/"guest.cpio"
    initrd.write_bytes(image)
    cmd=[qemu,"-machine","accel=tcg","-cpu","max","-smp","1","-m","640M",
        "-nodefaults","-no-user-config","-nic","none","-monitor","none","-display","none",
        "-serial","stdio","-no-reboot","-kernel",str(kernel),"-initrd",str(initrd),
        "-append","console=ttyS0 quiet loglevel=2 rdinit=/init panic=1"]
    before=time.monotonic()
    with subprocess.Popen(cmd,cwd=tmp,env={"PATH":"/usr/bin:/bin","HOME":tmp},stdin=subprocess.PIPE,
                           stdout=subprocess.PIPE,stderr=subprocess.STDOUT) as child:
        buf=b""
        try:
            with selectors.DefaultSelector() as selector:
                selector.register(child.stdout,selectors.EVENT_READ)
                while b"PACK_HOST_DONE" not in buf and time.monotonic()-before<120:
                    if not selector.select(1):continue
                    part=os.read(child.stdout.fileno(),65536)
                    if not part:break
                    buf+=part
                    assert len(buf)<2*1024*1024
        finally:
            child.terminate()
            try:child.wait(5)
            except subprocess.TimeoutExpired:child.kill();child.wait()
    if b"PACK_HOST_DONE" not in buf:
        print(buf[-800:].decode(errors="replace"))
        raise AssertionError("guest did not complete")
    lines=buf.replace(b"\r",b"").splitlines()
    first=lines.index(b"PACK_HOST_READY")+1
    assert lines[first:first+5]==[manifest,expected,rules,manifest,expected]
    print("Offline Linux guest matched host inspection, rule bytes, re-seal and two replay digests",
          json.loads(expected)["digest"],f"elapsed={time.monotonic()-before:.2f}s",
          "kernel_sha256="+hashlib.sha256(kernel.read_bytes()).hexdigest())
