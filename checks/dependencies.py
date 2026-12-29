"""Inventory all targets in the locked Rust dependency graph for notice review."""
from pathlib import Path
import json
import subprocess
import sys

result = subprocess.check_output(["cargo", "metadata", "--format-version=1",
                                  "--all-features", "--offline", "--locked"])
packages = json.loads(result)["packages"]
inventory = "package\tversion\tlicense\n"
for item in sorted(packages, key=lambda p: (p["name"],p["version"])):
    if item["source"] is None:
        continue
    if not item["license"]:
        sys.exit(f"Review missing license for {item['name']}")
    inventory += f"{item['name']}\t{item['version']}\t{item['license']}\n"
path = Path("release/dependencies.tsv")
if sys.argv[1:] == ["--write"]:
    path.write_text(inventory)
elif path.read_text() != inventory:
    sys.exit("Dependency inventory has changed. Review notices before regenerating.")
print(f"Reviewed inventory matches {len(inventory.splitlines()) - 1} packages")
