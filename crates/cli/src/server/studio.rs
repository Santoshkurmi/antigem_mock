use super::routes::{Reply, full};
use hyper::{Response, body::Bytes};

pub fn asset(path: &str) -> Option<Reply> {
    let (mime, asset): (&str, &'static [u8]) = match path {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../../../../studio/dist/index.html"),
        ),
        "/studio.css" => (
            "text/css",
            include_bytes!("../../../../studio/dist/studio.css"),
        ),
        "/studio.js" => (
            "text/javascript",
            include_bytes!("../../../../studio/dist/studio.js"),
        ),
        _ => return None,
    };
    Some(Response::builder().header("content-type",mime)
        .header("content-security-policy","default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'")
        .header("referrer-policy","no-referrer")
        .header("cache-control","no-store")
        .header("x-content-type-options","nosniff")
        .body(full(Bytes::from_static(asset))).expect("static headers"))
}
