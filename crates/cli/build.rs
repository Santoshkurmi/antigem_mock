//! Embed only the reviewed local studio entry, stylesheet and lazy views.
use std::{env, fs, path::PathBuf};
fn main() {
    handbook();
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_STUDIO").is_none() {
        return;
    }
    let dist = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../studio/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    let mut assets = vec![];
    for f in fs::read_dir(&dist).expect("Run pnpm --dir studio run build first") {
        let f = f.unwrap();
        let name = f.file_name().into_string().expect("asset name");
        assert!(f.file_type().unwrap().is_file(), "regular files only");
        let (route, mime) = match name.as_str() {
            "index.html" => ("/".into(), "text/html; charset=utf-8"),
            "studio.css" => ("/studio.css".into(), "text/css"),
            "studio.js" => ("/studio.js".into(), "text/javascript"),
            n if n.starts_with("view-")
                && n.ends_with(".js")
                && n[..n.len() - 3]
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)) =>
            {
                (format!("/{n}"), "text/javascript")
            }
            _ => panic!("unreviewed asset name"),
        };
        assets.push(format!("{route:?} => ({mime:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/../../studio/dist/{name}\"))),"));
    }
    assets.sort();
    assert!(assets.len() >= 3, "missing studio build");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("assets.rs");
    fs::write(
        out,
        format!("match path {{ {} _ => return None }}", assets.join("\n")),
    )
    .unwrap();
}
fn handbook() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    embed(&root, &out, "documents", &[".md"]);
    embed(&root, &out, "examples", &[".yaml", ".json"]);
    let file = root.join("version.json");
    println!("cargo:rerun-if-changed={}", file.display());
    let meta: serde_json::Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    let version = meta["version"].as_str().unwrap();
    let numbers: Vec<_> = version.split('.').collect();
    assert!(
        numbers.len() == 3
            && numbers
                .iter()
                .all(|v| v.parse::<u32>().is_ok_and(|n| n.to_string() == *v))
    );
    println!("cargo:rustc-env=ANTIGEM_VERSION={version}");
    println!(
        "cargo:rustc-env=ANTIGEM_TARGET={}",
        env::var("TARGET").unwrap()
    );
}

fn embed(root: &std::path::Path, out: &std::path::Path, list: &str, extensions: &[&str]) {
    let mut index = String::from("&[\n");
    let mut previous = "";
    let manifest = root.join(format!("release/{list}.txt"));
    println!("cargo:rerun-if-changed={}", manifest.display());
    let inventory = fs::read_to_string(manifest).unwrap();
    for name in inventory.lines() {
        assert!(
            name > previous
                && extensions.iter().any(|suffix| name.ends_with(suffix))
                && !name.starts_with('/')
                && !name.contains("..")
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_./-".contains(&c))
        );
        previous = name;
        let path = root.join(name);
        assert!(
            path.symlink_metadata().unwrap().is_file()
                && path
                    .canonicalize()
                    .unwrap()
                    .starts_with(root.canonicalize().unwrap())
        );
        println!("cargo:rerun-if-changed={}", path.display());
        index.push_str(&format!(
            "({name:?},include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/../../{name}\"))),\n"
        ));
    }
    index.push_str("]\n");
    fs::write(out.join(format!("{list}.rs")), index).unwrap();
}
