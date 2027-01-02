"""Exercise the README pipe with synthetic OS reports and offline release assets."""
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import tempfile

# A reader should be able to copy the binary installer before any collapsed
# sections or source-build instructions. Test the same command we advertise.
command = "curl -fsSL https://raw.githubusercontent.com/antigem/antigem_api_mock/main/installer.sh | sh"
readme = Path("README.md").read_text(encoding="utf-8")
assert "```sh\n" + command + "\n```" in readme.split("<details", 1)[0].split("git clone", 1)[0]
assert command in Path("docs/quick_start.md").read_text(encoding="utf-8")
script = Path("installer.sh").read_bytes()
base = "https://github.com/antigem/antigem_api_mock/releases/"
fake = b"test executable\n"
digest = sha256(fake).hexdigest()
with tempfile.TemporaryDirectory() as work:
    home = Path(work) / "private home"
    home.mkdir()
    env = dict(HOME=str(home), PATH=work + ":/usr/bin:/bin", OS="Linux", CPU="x86_64")
    for name, shell in {
        "uname":'case "$1" in -s) echo "$OS";; -m) echo "$CPU";; -o) echo "$OS";; esac',
        "curl":r'''test "$1" = --disable
while [ "$1" != --output ]; do shift; done
case "$3" in
    "$URL/SHA256SUMS") printf '%s\n' "$SUMS" > "$2";;
    "$URL/$ASSET") [ "$FAULT" != unavailable ]; printf '%s\n' "$DATA" > "$2";;
    *) exit 3;;
esac''',
    }.items():
        f = Path(work) / name
        f.write_text("#!/bin/sh\nset -eu\n" + shell + "\n")
        f.chmod(0o700)

    def install(target="x86_64-unknown-linux-gnu", fault="", fail=False, **options):
        asset = "antigem-mock-" + target
        line = digest + "  " + asset
        lines = {"missing":"", "duplicate":line+"\n"+line, "invalid":"z"+line[1:]}.get(fault,line)
        url = base + ("download/v0.1.1" if "ANTIGEM_VERSION" in options else "latest/download")
        data = "bad" if fault == "corrupt" else fake.decode().strip()
        done = subprocess.run(["sh"], input=script, capture_output=True, cwd=work, timeout=8,
                              env={**env, **options, "ASSET":asset, "SUMS":lines, "FAULT":fault,
                                   "DATA":data, "URL":url})
        assert bool(done.returncode) == (fail or bool(fault)), (target, fault, done.stderr)
        dest = Path(options.get("ANTIGEM_INSTALL_DIR",Path(options.get("PREFIX",home/".local"))/"bin"))
        out = dest/("antigem-mock.exe" if target.endswith(".exe") else "antigem-mock")
        assert not list(home.rglob(".antigem-install.*"))
        if not done.returncode:
            assert out.read_bytes() == fake and os.access(out, os.X_OK)
            out.unlink()
        return out

    exe = install()
    install("aarch64-unknown-linux-gnu", CPU="arm64")
    install("aarch64-apple-darwin", OS="Darwin", CPU="arm64")
    install("x86_64-apple-darwin", OS="Darwin")
    install("aarch64-linux-android", CPU="aarch64", TERMUX_VERSION="1", PREFIX=str(home/"termux"))
    install("x86_64-pc-windows-msvc.exe", OS="MINGW64_NT")
    install(ANTIGEM_VERSION="v0.1.1", ANTIGEM_INSTALL_DIR=str(home/"custom bin"))
    exe.write_text("previous")
    for fault in ("missing", "invalid", "duplicate", "corrupt", "unavailable"):
        install(fault=fault)
        assert exe.read_text() == "previous"
    for bad in ({"CPU":"i686"}, {"OS":"Unknown"}, {"ANTIGEM_VERSION":"latest/other"},
                {"ANTIGEM_INSTALL_DIR":"relative"}, {"ANDROID_ROOT":"1"}):
        install(fail=True, **bad)
    assert exe.read_text() == "previous"
    exe.unlink()
    exe.symlink_to(home/"unchanged")
    install(fail=True)
    assert exe.is_symlink() and not exe.exists()
print("Installer passed for all six assets, pinned version, interrupted and corrupt downloads, and link refusal")
