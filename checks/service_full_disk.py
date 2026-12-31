"""Run only inside the test's private 128 KiB tmpfs and disposable network namespace."""
import errno
import os
from pathlib import Path
import sys
import tempfile
from service_data import exe,request,start_project,info
from server import Server

volume=Path(sys.argv[2])
assert volume.is_mount() and os.statvfs(volume).f_blocks*os.statvfs(volume).f_frsize<=128*1024
with tempfile.TemporaryDirectory(dir=volume) as home,tempfile.TemporaryDirectory() as root:
    os.environ["HOME"]=home
    opts=start_project(Path(root))
    with Server(exe,*opts) as s:
        original=request(s,"products/p1")[0]
        state=info(s)
        fill=Path(home)/"synthetic"
        with fill.open("wb",buffering=0) as f:
            try:
                for _ in range(34):
                    f.write(bytes(4096))
            except OSError as e:
                assert e.errno==errno.ENOSPC
            else:
                raise AssertionError("missing full-disk control")
        assert os.statvfs(volume).f_bavail==0
        request(s,"products/p1","PATCH",{"price":730},503)
        fill.unlink()
        assert request(s,"products/p1")[0]==original
        assert info(s)==state
        assert request(s,"products/p1","PATCH",{"price":888})[0]["price"]==888
        s.shutdown()
    with Server(exe,*opts) as s:
        assert request(s,"products/p1")[0]["price"]==888 and info(s)["events"]==1
        s.shutdown()
print("M52B: real full-volume rollback, write recovery and restart passed")
