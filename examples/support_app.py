"""Example application under test. No provider, network, plugin or host file access."""
import json
import re
import subprocess
import sys


class Support:
    def __init__(self):
        self.orders = {}
        self.transfers = {}
        self.received = {}
        self.operations = {}
        self.retries = 0

    def handle(self, request):
        actor, turn = request["actor"], request["turn"]
        text = request["messages"][-1]["content"]
        # The application reads only what the adapter actually delivered.
        for row in request["messages"]:
            fact = re.search(r"\[fact:order=([A-Za-z0-9_-]+)\]", row["content"])
            if fact:
                self.orders[actor] = fact[1]
        intent = {
            "Open a ticket":"open", "टिकट खोल्नुहोस्":"open",
            "Please correct the order":"correct", "Find my order":"search",
            "Transfer to a specialist":"handoff", "Ask a supervisor":"escalate",
            "Fix the receipt":"repair", "Hold on":"interrupt",
            "Any update?":"follow_up", "के भयो?":"follow_up", "Goodbye":"leave"
        }[text]
        operation = request["operation"]
        if operation in self.received:
            self.retries += 1
            return self.received[operation]
        order = self.orders.get(actor)
        if intent in ("handoff","escalate"):
            self.transfers[turn] = (actor, order)
        if intent in ("correct","repair") and request["approval"]:
            self.operations[operation] = (intent, order)
        result = dict(actor=actor,turn=turn,intent=intent,operation=operation,forwarded=order)
        self.received[operation] = result
        return result


def run(app, executable, pack, *options, disconnect=None):
    command = [executable,"journey",pack,"--stdio",*options]
    with subprocess.Popen(command,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
        try:
            for line in p.stdout:
                request = json.loads(line)
                if request["type"] == "report":
                    assert p.wait(timeout=8) == int(request["status"]=="interrupted")
                    return request
                if disconnect == (request["turn"], request["attempt"]):
                    p.stdin.close()
                    continue
                answer = app.handle(request)
                p.stdin.write(json.dumps(answer).encode()+b"\n")
                p.stdin.flush()
            raise ValueError(p.stderr.read(128).decode().strip())
        finally:
            if p.poll() is None:
                p.kill()


if __name__ == "__main__":
    print(json.dumps(run(Support(), *sys.argv[1:]), indent=2))
