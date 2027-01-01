"""Repeat saturated teardown with partial TCP input and held UDP replies on Linux."""
from contextlib import ExitStack
from copy import deepcopy
from pathlib import Path
import socket
import time
from server import Server
from service_behavior import install
from service_peers import exe, observed, op, permit, project, source, until

with Server(exe,"--services") as s:
    proc=Path("/proc")/str(s.proc.pid)
    def info():
        return (len(list((proc/"fd").iterdir())),int((proc/"status").read_text().split("VmRSS:")[1].split()[0]))
    doc=deepcopy(project)
    for row in doc["services"]:row["config"].update(capacity=16,idle_ms=3000)
    doc["services"][1]["config"].update(reverse_pairs=True)
    install(s,doc)
    baseline=info()
    settled=[]
    for i in range(20):
        op(s,"start")
        op(s,"start","beacon")
        with ExitStack() as pool:
            for j in range(16):
                tcp_peer=pool.enter_context(source())
                tcp_peer.sendall(permit(s,tcp_peer)+b"\x04\x00"+b"A"*1023)
                udp_peer=pool.enter_context(source(socket.SOCK_DGRAM))
                udp_peer.send(permit(s,udp_peer,"beacon")+b"B"*1024)
            until(lambda:[v["active"] for v in op(s,"status")["listeners"]]==[16,16])
            assert observed(s,"meter","partial") and observed(s,"beacon","held")
            with source() as over:
                op(s,"permit","meter",status=429,source_port=over.getsockname()[1])
            op(s,"stop","meter")
            op(s,"stop","beacon")
            assert op(s,"status")["listeners"]==[]
        time.sleep(.05)
        settled.append(info())
    assert max(x[0] for x in settled)<=baseline[0]+1,settled
    assert max(x[1] for x in settled[5:])-min(x[1] for x in settled[5:])<2048,settled
    print("20 cycles, 320 partial TCP messages and 320 held UDP replies. Descriptors, RSS KiB baseline",baseline,"settled",settled)
