"""Verify transcript rotation and fork equivalence across four isolated actors."""
from pathlib import Path
import json
import subprocess
import sys
import tempfile
exe=str(Path(sys.argv[1]).resolve())
def run(*args):return json.loads(subprocess.check_output([exe,*args],timeout=200))
with tempfile.TemporaryDirectory() as temp:
    target=Path(temp)
    n=16400
    doc={"schema":"antigem.rules/v1","id":"retention","revision":1,"limits":{"turns":n},
         "on_miss":"demo","rules":[{"id":"quick","catch_all":True,"priority":1,
         "actions":[{"text":"ok"},{"finish":"stop"}]}],
         "driver":{"history":{"strategy":"rolling","maximum_messages":3},
            "actors":["blue","green","amber","cyan"],"checkpoint":{"keep":3,"every_turns":50},
            "repeat":{"index":"turn","times":n,"user":{"every":2,"then":"A","otherwise":"B"}}}}
    recipe=target/"case.json"
    recipe.write_text(json.dumps(doc))
    db=target/"run.db"
    result=run("run",recipe,"--journal",db)
    assert set(result["actors"].values())=={4100}
    assert result["completed"]==n
    view=run("transcript",db,"--limit","20")
    assert view["gap"] and view["first_available"]==17 and view["records"][0]["turn"]==17
    assert view["next"]==37 and view["checkpoints"]==[16300,16350,16400]
    other=run("run",recipe,"--journal",db,"--resume","16350","--fork",target/"fork.db")
    assert other["digest"]==result["digest"]
    print("rotated",n,view["first_available"],result["actors"],db.stat().st_size,result["digest"])
