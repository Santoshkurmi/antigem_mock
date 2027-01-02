"""Create unsigned, deterministic review archives from explicit, verified inputs."""
import hashlib
import io
import json
from pathlib import Path
import platform
import re
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ARCH = {"x86_64":("x86_64-unknown-linux-gnu",62),"aarch64":("aarch64-unknown-linux-gnu",183)}
PROFILES = {"minimal": [], "studio": ["distribution", "yaml", "server", "studio", "realtime",
                                     "extensions", "development", "scripting", "commands", "updates"]}
EXPECTED_JS = {"solid-js":"1.9.21","csstype":"3.2.4","seroval":"1.6.12","seroval-plugins":"1.6.12"}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encoded(value):
    return (json.dumps(value, sort_keys=True, indent=2)+"\n").encode()


def index(files):
    return "".join(f"{digest(files[k])}  {k}\n" for k in sorted(files)).encode()


def inputs():
    files = {}
    for line in Path("release/inputs.sha256").read_text().splitlines():
        expected, name = line.split("  ")
        path = Path(name)
        require(re.fullmatch(r"[a-zA-Z0-9_./-]+",name) and not path.is_absolute()
                and path.resolve()==ROOT/path and ".." not in path.parts
                and name not in files and path.is_file(), "unapproved input")
        data = path.read_bytes()
        require(digest(data)==expected, "changed input "+name)
        files[name]=data
    require({p.as_posix() for p in Path("studio/dist").iterdir()}==
            {k for k in files if k.startswith("studio/dist/")}, "unreviewed Studio asset")
    return files


def notices():
    packages = json.loads(subprocess.check_output(["cargo","metadata","--format-version=1",
        "--all-features","--locked","--offline"]))["packages"]
    external = [p for p in packages if p["source"]]
    inventory = ["package\tversion\tlicense"]
    texts = [b"Rust inventory includes build, optional and other target packages.\n"]
    apache = next(Path(p["manifest_path"]).parent/"LICENSE-APACHE" for p in external if p["name"]=="serde")
    for pkg in sorted(external,key=lambda p:(p["name"],p["version"])):
        name, version, license_id = (pkg[k] for k in ("name","version","license"))
        inventory.append(f"{name}\t{version}\t{license_id}")
        folder = Path(pkg["manifest_path"]).parent
        found = sorted(p for p in folder.iterdir() if p.is_file() and not p.is_symlink()
                       and re.search("LICEN[CS]E|COPYRIGHT|COPYING|NOTICE", p.name, re.I))
        if name in {"rquickjs-core","rquickjs-sys"}:
            # These subcrates share the binding license in the matching rquickjs archive.
            binding = next(p for p in external if p["name"]=="rquickjs" and p["version"]==version)
            require(binding["license"]==license_id=="MIT","review changed JavaScript license")
            found = [Path(binding["manifest_path"]).parent/"LICENSE"]
            if name=="rquickjs-sys":
                found.append(folder/"quickjs/LICENSE")
        if name=="asn1-rs-impl" and not found:
            # The helper crate omits the license files from its parent workspace.
            parent = next(p for p in external if p["name"]=="asn1-rs")
            require(parent["repository"]==pkg["repository"] and license_id=="MIT/Apache-2.0",
                    "review changed ASN.1 helper license")
            found = [Path(parent["manifest_path"]).parent / f for f in ("LICENSE-APACHE","LICENSE-MIT")]
        if not found:
            # These dual-licensed archives omit their repository-root LICENSE.
            require(name in {"r-efi","wasmparser","wasmi","wasmi_core","wasmi_collections","wasmi_ir"}
                    and "Apache-2.0" in license_id, "missing license "+name)
            found = [apache]
        texts.append(f"\n{name} {version} | {license_id} | {pkg.get('repository') or ''}\n".encode())
        for path in found:
            texts.extend([path.name.encode()+b"\n",path.read_bytes(),b"\n"])
    require("\n".join(inventory)+"\n"==Path("release/dependencies.tsv").read_text(),"Rust notices changed")
    return b"".join(texts)


def frontend():
    parts=[]
    for name,version in sorted(EXPECTED_JS.items()):
        folder, = Path("studio/node_modules/.pnpm").glob(name+"@"+version+"*/node_modules/"+name)
        pkg=json.loads((folder/"package.json").read_text())
        require(pkg["name"]==name and pkg["version"]==version and pkg["license"]=="MIT",name)
        parts.extend([f"{name} {version}\n".encode(),(folder/"LICENSE").read_bytes(),b"\n"])
    return b"".join(parts)


def payload(profile, binary, shared, files):
    target, machine = ARCH[platform.machine()]
    require(binary.is_file() and not binary.is_symlink(), "missing binary")
    body=binary.read_bytes()
    require(body[:6]==b"\x7fELF\x02\x01" and int.from_bytes(body[18:20],"little")==machine, "wrong ELF target")
    help_text=subprocess.check_output([binary,"--help"],timeout=10)
    require((b"serve" in help_text)==(profile=="studio"), "profile mismatch")
    probe=subprocess.run([binary,"workspace","probe"],capture_output=True,timeout=10)
    require(probe.returncode==2 and json.loads(probe.stdout)["reason"]=="effects_feature_or_target_unavailable",
            "unexpected real worker")
    version=json.loads(Path("version.json").read_bytes())["version"]
    require(re.fullmatch(r"\d+\.\d+\.\d+",version),"unreviewed version")
    identity = subprocess.check_output([binary, "--version"], timeout=10).decode().split()
    require(identity == ["antigem-mock", version, target], "wrong version or architecture")
    out={"bin/antigem-mock":body,"HELP.txt":help_text,"NOTICES.txt":shared}
    for name,data in files.items():
        if name.startswith("studio/") or (profile=="minimal" and (
                name.endswith(".yaml") or name.startswith("examples/starters/") or name=="examples/service-data.json")):
            continue
        path={"release/PACKAGE.md":"README.md","release/dependencies.tsv":"RUST.tsv"}.get(name,name)
        out[path]=data
    features=PROFILES[profile]
    manifest=dict(schema="antigem.package/v1",profile=profile,target=target,version=version,
                  release=False,features=features,worker=False,system=["glibc","libgcc_s"],
                  inputs=digest(Path("release/inputs.sha256").read_bytes()),
                  sha256=digest(body),rustc=Path("checks/rustc.version").read_text().strip())
    manifest["embedded"] = {kind: digest(files["release/"+kind+".txt"]) for kind in ("documents", "examples")}
    if profile=="studio":
        out["UI-NOTICES.txt"]=frontend()
        out["UI.lock"]=files["studio/pnpm-lock.yaml"]
        manifest["frontend"]=EXPECTED_JS
        manifest["sqlite"]="bundled"
        manifest["assets"]={Path(k).name:digest(v) for k,v in files.items() if k.startswith("studio/dist/")}
    out["PACKAGE.json"]=encoded(manifest)
    out["SHA256SUMS"]=index(out)
    return f"antigem-mock-{version}-{target}-{profile}.tar",out


def archive(files):
    buffer=io.BytesIO()
    with tarfile.open(fileobj=buffer,mode="w",format=tarfile.USTAR_FORMAT) as tar:
        for path,body in sorted(files.items()):
            info=tarfile.TarInfo(path)
            info.size=len(body)
            info.mode=0o755 if path=="bin/antigem-mock" else 0o644
            tar.addfile(info,io.BytesIO(body))
    return buffer.getvalue()


def prepare(out):
    require(platform.system()=="Linux" and platform.machine() in ARCH,"unreviewed host")
    require(subprocess.check_output(["rustc","--version"])==Path("checks/rustc.version").read_bytes(),
            "compiler changed")
    require(not out.exists() and not out.is_symlink(),"output must be new")
    # A failed build leaves no selectable, half-populated package directory.
    with tempfile.TemporaryDirectory(dir=out.parent) as staging:
        draft=Path(staging)/"complete"
        draft.mkdir(mode=0o700)
        build(draft)
        draft.rename(out)


def build(out):
    files=inputs()
    shared=notices()
    artifacts={}
    for profile in PROFILES:
        name,contents=payload(profile,Path("target/review")/profile,shared,files)
        artifacts[name]=archive(contents)
        require(archive(dict(reversed(list(contents.items()))))==artifacts[name],"unstable archive")
        (out/name).write_bytes(artifacts[name])
        print("M48 package",name,len(artifacts[name]),digest(artifacts[name]),digest(contents["bin/antigem-mock"]),flush=True)
    (out/"SHA256SUMS").write_bytes(index(artifacts))


if __name__=="__main__":
    require(Path.cwd()==ROOT and len(sys.argv)==2,"use release/package.py NEW_OUTPUT_DIRECTORY at repo root")
    prepare(Path(sys.argv[1]))
