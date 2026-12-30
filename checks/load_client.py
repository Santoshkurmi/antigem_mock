"""Independent HTTP/1.1 reader for synthetic runs. The only endpoints come from Server."""
import asyncio
from collections import defaultdict
import json
from time import monotonic
from urllib.parse import urlsplit

from measure import elapsed
from tools import tool

CHAT = "/openai/v1/chat/completions"
ANSWER = "Hello, local client! 🌲"


def authority(url):
    u = urlsplit(url)
    assert u.scheme == "http" and 0 < u.port < 65536
    assert url == f"http://127.0.0.1:{u.port}"
    return u.port


def request(protocol, profile, key, history):
    question = "Notes" if profile == "tools" else "Hello"
    body = {"model": "demo-a", "messages": history + [{"role": "user", "content": question}]}
    auth = "Authorization: Bearer " + key
    if protocol == "gemini":
        return ("/gemini/v1beta/models/demo-a:generateContent", "x-goog-api-key: " + key,
                {"contents": [{"parts": [{"text": question}]}]})
    if protocol == "messages":
        return ("/anthropic/v1/messages", "x-api-key: " + key + "\r\nanthropic-version: 2026-10-21",
                body | {"max_tokens": 60})
    if protocol == "responses":
        return "/openai/v1/responses", auth, {"model": "demo-a", "input": question, "store": False}
    assert protocol == "chat"
    if profile == "tools":
        body.update(tools=[tool], model="demo-b")
    body["stream"] = profile not in ("mixed", "scripts")
    return CHAT, auth, body


def check_json(protocol, profile, value):
    if protocol == "gemini":
        parts = value["candidates"][0]["content"]["parts"]
    elif protocol == "messages":
        parts = value["content"]
    elif protocol == "responses":
        assert value["status"] == "completed"
        parts = value["output"][0]["content"]
    else:
        choice = value["choices"][0]
        assert choice["finish_reason"] == "stop"
        text = choice["message"]["content"]
        if profile == "scripts":
            obj = json.loads(text)
            assert obj["original"] == "Hello" and obj["edition"] == 2 and len(obj["stations"]) == 3
        else:
            assert text == ANSWER
        return
    assert "".join(p["text"] for p in parts) == ANSWER


async def chunks(reader):
    while True:
        n = int(await reader.readuntil(b"\r\n"), 16)
        assert 0 <= n <= 1 << 20
        data = await reader.readexactly(n)
        assert await reader.readexactly(2) == b"\r\n"
        if not n:
            return
        yield data


async def stream(reader, profile, result, start, delay):
    pending, done, pieces = b"", False, []
    arguments = defaultdict(str)
    calls, stamps = {}, []
    async for block in chunks(reader):
        pending += block
        assert len(pending) < 65536
        while b"\n\n" in pending:
            event, pending = pending.split(b"\n\n", 1)
            if event.startswith(b":"):
                continue
            assert not done and event.startswith(b"data: ")
            stamps.append(elapsed(start))
            if event == b"data: [DONE]":
                done = True
                continue
            choice = json.loads(event[6:])["choices"][0]
            delta = choice["delta"]
            if delta.get("content"):
                result.setdefault("content_ms", stamps[-1])
                pieces.append(delta["content"])
                if profile == "abort":
                    result["prefix_bytes"] = len(delta["content"].encode())
                    result["cancelled"] = True
                    return
            for call in delta.get("tool_calls", []):
                index = call["index"]
                if "id" in call:
                    assert index not in calls and call["function"]["name"] == "read_note"
                    calls[index] = call["id"]
                assert index in calls
                arguments[index] += call["function"].get("arguments", "")
            if choice["finish_reason"]:
                assert choice["finish_reason"] == ("tool_calls" if profile == "tools" else "stop")
                result["finish"] = True
            if delay:
                await asyncio.sleep(delay)
    assert done and not pending and result["finish"]
    result["gaps_ms"] = [b - a for a, b in zip(stamps, stamps[1:])]
    if profile == "tools":
        assert "".join(pieces) == "Checking both notes."
        assert len(set(calls.values())) == 2
        assert dict(arguments) == {0: '{"id":12}', 1: '{"id":13}'}
    else:
        assert "".join(pieces) == ANSWER and not calls


async def fetch(s, profile, protocol, key, history, delay=0):
    port = authority(s.data)
    path, auth, body = request(protocol, profile, key, history)
    payload = json.dumps(body).encode()
    headers = (f"POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}\r\n"
               f"Content-Type: application/json\r\nContent-Length: {len(payload)}\r\n\r\n")
    start = monotonic()
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    result = {"connected_ms": elapsed(start), "protocol": protocol, "cancelled": False}
    try:
        writer.write(headers.encode() + payload)
        await writer.drain()
        first = await reader.readexactly(1)
        result["byte_ms"] = elapsed(start)
        data = first + await reader.readuntil(b"\r\n\r\n")
        assert data.startswith(b"HTTP/1.1 200 "), (profile, protocol, data[:12])
        if body.get("stream"):
            assert b"text/event-stream" in data and b"chunked" in data
            await stream(reader, profile, result, start, delay)
        else:
            payload = await reader.read(65537)
            while block := await reader.read(65537):
                payload += block
                assert len(payload) <= 65536
            result["content_ms"] = elapsed(start)
            check_json(protocol, profile, json.loads(payload))
        result["duration_ms"] = elapsed(start)
        assert 0 < result["byte_ms"] <= result["content_ms"] <= result["duration_ms"]
        return result
    finally:
        writer.close()
        await writer.wait_closed()


async def observe(s, ready, pages, delay=0):
    port = authority(s.control)
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    try:
        writer.write((f"GET /control/v1/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
                      f"Authorization: Bearer {s.keys['owner']}\r\n\r\n").encode())
        await writer.drain()
        header = await reader.readuntil(b"\r\n\r\n")
        assert header.startswith(b"HTTP/1.1 200 ") and b"chunked" in header
        async for block in chunks(reader):
            if block.startswith(b"id: "):
                value = json.loads(block.split(b"\ndata: ")[1])
                assert len(value["records"]) <= value["capacity"] == 64
                pages.append((value["total"], value["gap"]))
                ready.set()
                if delay:
                    await asyncio.sleep(delay)
    finally:
        writer.close()
        await writer.wait_closed()
