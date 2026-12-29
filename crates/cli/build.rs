//! Embed only the reviewed local studio entry, stylesheet and lazy views.
use std::{env, fs, path::PathBuf};
fn main() {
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
