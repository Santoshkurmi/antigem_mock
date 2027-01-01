//! The whole method registry is fixture-only. No proxying or arbitrary request echo.
use super::*;
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use http_body_util::{BodyExt, Limited};
use hyper::{HeaderMap, Request, body::Incoming, header::HeaderValue};
use std::io::{Read, Write};

fn response(code: u16, body: impl Into<Bytes>) -> Reply {
    Response::builder()
        .status(code)
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("content-type", "text/plain; charset=utf-8")
        .body(full(body.into()))
        .expect("fixed response")
}
fn set(reply: &mut Reply, name: &'static str, value: &str) {
    if let Ok(v) = HeaderValue::from_str(value) {
        reply.headers_mut().insert(name, v);
    }
}
fn one<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(name)?.to_str().ok()
}
fn options(h: &HeaderMap, s: &Shared, origin: bool) -> Reply {
    let methods = s.profile.methods();
    if one(h, "access-control-request-method").is_some_and(|m| !origin || !methods.contains(&m)) {
        return error(403, "preflight_method");
    }
    let allowed = [
        "authorization",
        "content-type",
        "if-match",
        "if-none-match",
        "if-range",
        "range",
    ];
    if let Some(headers) = one(h, "access-control-request-headers")
        && headers
            .split(',')
            .any(|v| !allowed.iter().any(|a| a.eq_ignore_ascii_case(v.trim())))
    {
        return error(403, "preflight_headers");
    }
    let mut r = response(204, "");
    set(&mut r, "allow", &methods.join(", "));
    if origin {
        set(&mut r, "access-control-allow-methods", &methods.join(", "));
        set(&mut r, "access-control-allow-headers", &allowed.join(", "));
        set(&mut r, "access-control-max-age", "15")
    }
    r
}
fn cors(r: &mut Reply, origin: &str) {
    set(r, "access-control-allow-origin", origin);
    set(r, "access-control-allow-credentials", "true");
    set(
        r,
        "access-control-expose-headers",
        "ETag, Content-Range, X-Sample-Cookie, X-Protocol",
    );
}
pub(super) async fn respond(req: Request<Incoming>, s: &Arc<Shared>) -> Reply {
    let (head, body) = req.into_parts();
    let h = &head.headers;
    let authority = format!("127.0.0.1:{}", s.port);
    if head
        .uri
        .authority()
        .is_some_and(|v| v.as_str() != authority)
        || one(h, "host").is_some_and(|v| v != authority)
        || (head.uri.authority().is_none() && one(h, "host").is_none())
        || head.uri.scheme_str().is_some_and(|v| v != "https")
    {
        return error(421, "wrong_authority");
    }
    let method = head.method.as_str();
    if [
        "host",
        "origin",
        "authorization",
        "range",
        "if-range",
        "content-encoding",
        "content-type",
        "access-control-request-method",
        "access-control-request-headers",
        "if-none-match",
        "if-match",
        "accept-encoding",
        "cookie",
    ]
    .iter()
    .any(|k| {
        let mut it = h.get_all(*k).iter();
        it.next().is_some_and(|v| v.to_str().is_err()) || it.next().is_some()
    }) || h.contains_key("upgrade")
        || h.contains_key("x-http-method-override")
        || h.contains_key("x-method-override")
    {
        return error(400, "unsupported_headers");
    }
    let origin = one(h, "origin");
    if origin.is_some() && origin != s.origin.as_deref() {
        return error(403, "unknown_origin");
    }
    let path = head.uri.path();
    if !PATHS.contains(&path) || head.uri.query().is_some() {
        return error(404, "unknown_fixture");
    }
    let mut r = if method == "OPTIONS" {
        options(h, s, origin.is_some())
    } else if one(h, "authorization").and_then(|v| v.strip_prefix("Bearer ")) != Some(&s.ticket) {
        error(401, DENY.0)
    } else if !s.profile.methods().contains(&method) {
        let mut r = error(405, "method_disabled");
        set(&mut r, "allow", &s.profile.methods().join(", "));
        r
    } else {
        let Ok(buf) = Limited::new(body, LIMIT_BYTES).collect().await else {
            return error(413, "wire_limit");
        };
        if buf.trailers().is_some() {
            return error(400, "unexpected_trailer");
        }
        let data = buf.to_bytes();
        if !s.live() {
            return error(403, DENY.0);
        }
        match input(h, &data) {
            Err((code, reason)) => error(code, reason),
            Ok(n) if n > 0 && matches!(method, "HEAD" | "GET") => error(400, "request_body"),
            Ok(n) => {
                let mut r = match path {
                    "/redirect" => {
                        let mut r = response(307, "");
                        set(&mut r, "location", "/fixture");
                        r
                    }
                    "/parts" => parts(&s.profile),
                    "/slow" if method == "GET" => server::slow(s),
                    "/slow" => response(405, "GET only"),
                    "/broken" => {
                        let mut r = response(200, "{");
                        set(&mut r, "content-type", "application/json");
                        r
                    }
                    _ => resource(s, &head),
                };
                set(&mut r, "x-input-bytes", &n.to_string());
                r
            }
        }
    };
    if let Some(origin) = origin {
        cors(&mut r, origin)
    }
    set(&mut r, "vary", "Origin, Accept-Encoding, Cookie");
    set(
        &mut r,
        "x-protocol",
        if head.version == hyper::Version::HTTP_2 {
            "h2"
        } else {
            "http/1.1"
        },
    );
    if method == "HEAD" {
        use hyper::body::Body;
        if r.status().is_success()
            && let Some(len) = r.body().size_hint().exact()
        {
            set(&mut r, "content-length", &len.to_string())
        }
        *r.body_mut() = full(Bytes::new())
    }
    r
}
fn input(h: &HeaderMap, data: &[u8]) -> std::result::Result<usize, (u16, &'static str)> {
    if let Some(v) = one(h, "content-type") {
        let mut parameters = v.split(';').map(str::trim);
        if !matches!(parameters.next(), Some("text/plain" | "application/json"))
            || parameters.any(|p| !p.eq_ignore_ascii_case("charset=utf-8"))
        {
            return Err((415, "unsupported_charset"));
        }
    }
    let mut raw = vec![];
    let text = match one(h, "content-encoding").unwrap_or("identity") {
        "identity" => data,
        "gzip" => {
            MultiGzDecoder::new(data)
                .take(LIMIT_BYTES as u64 + 1)
                .read_to_end(&mut raw)
                .map_err(|_| (400, "bad_gzip"))?;
            if raw.len() > LIMIT_BYTES {
                return Err((413, "decoded_limit"));
            }
            raw.as_slice()
        }
        _ => return Err((415, "unsupported_encoding")),
    };
    std::str::from_utf8(text).map_err(|_| (400, "invalid_utf8"))?;
    Ok(text.len())
}
fn parts(p: &Profile) -> Reply {
    let boundary = format!("mock_{}", &hash(p.representation.as_bytes())[..16]);
    let body = format!(
        "--{boundary}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{}\r\n--{boundary}\r\nContent-Type: application/json\r\n\r\n{{\"part\":2}}\r\n--{boundary}--\r\n",
        p.representation
    );
    let mut r = response(200, body);
    set(
        &mut r,
        "content-type",
        &format!("multipart/mixed; boundary={boundary}"),
    );
    r
}
fn span(spec: &str, n: usize) -> Option<std::ops::Range<usize>> {
    let (left, right) = spec.strip_prefix("bytes=")?.split_once('-')?;
    let num = |v: &str| {
        if v.bytes().all(|b| b.is_ascii_digit()) {
            v.parse::<usize>().ok()
        } else {
            None
        }
    };
    if left.is_empty() {
        let length = num(right)?;
        return (length > 0).then_some(n.saturating_sub(length)..n);
    }
    let start = num(left)?;
    let end = if right.is_empty() {
        n
    } else {
        num(right)?.saturating_add(1).min(n)
    };
    (start < end).then_some(start..end)
}
fn tag_matches(values: &str, etag: &str, weak: bool) -> bool {
    values.split(',').any(|v| {
        let t = v.trim();
        t == "*" || t == etag || weak && t.strip_prefix("W/") == Some(etag)
    })
}
fn resource(s: &Shared, head: &Parts) -> Reply {
    let h = &head.headers;
    let retrieval = matches!(head.method.as_str(), "HEAD" | "GET");
    let mut bytes = s.profile.representation.as_bytes().to_vec();
    let range = one(h, "range").filter(|_| head.method == "GET");
    let encoding = one(h, "accept-encoding").unwrap_or("");
    let gzip = range.is_none()
        && encoding
            .split(',')
            .any(|v| v.trim().eq_ignore_ascii_case("gzip"));
    if gzip {
        let mut writer = GzEncoder::new(vec![], Compression::fast());
        if writer.write_all(&bytes).is_err() {
            return error(500, "compression_failed");
        }
        let Ok(result) = writer.finish() else {
            return error(500, "compression_failed");
        };
        bytes = result;
    }
    let etag = format!("\"{}\"", hash(&bytes));
    if one(h, "if-match").is_some_and(|v| !tag_matches(v, &etag, false)) {
        return error(412, "if_match");
    }
    let unchanged = one(h, "if-none-match").is_some_and(|v| tag_matches(v, &etag, true));
    let len = bytes.len();
    let mut r = if unchanged {
        if !retrieval {
            return error(412, "if_none_match");
        }
        response(304, "")
    } else if let Some(spec) = range
        && one(h, "if-range").is_none_or(|v| v == etag)
    {
        let Some(bounds) = span(spec, len) else {
            let mut r = response(416, "");
            set(&mut r, "content-range", &format!("bytes */{len}"));
            return r;
        };
        let mut r = response(206, bytes[bounds.clone()].to_vec());
        set(
            &mut r,
            "content-range",
            &format!("bytes {}-{}/{len}", bounds.start, bounds.end - 1),
        );
        r
    } else {
        response(200, bytes)
    };
    if gzip {
        set(&mut r, "content-encoding", "gzip")
    }
    set(&mut r, "etag", &etag);
    set(&mut r, "accept-ranges", "bytes");
    if retrieval {
        set(
            &mut r,
            "cache-control",
            &format!("private, max-age={}", s.profile.max_age),
        )
    }
    let seen = one(h, "cookie").is_some_and(|v| v.split(';').any(|c| c.trim() == "fixture=blue"));
    set(
        &mut r,
        "x-sample-cookie",
        if seen { "present" } else { "absent" },
    );
    if !seen && !unchanged {
        set(
            &mut r,
            "set-cookie",
            "fixture=blue; Path=/fixture; SameSite=None; Secure; HttpOnly; Partitioned; Max-Age=60",
        )
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_byte_ranges() {
        assert_eq!(span("bytes=-9", 4), Some(0..4));
        assert_eq!(span("bytes=0-0", 4), Some(0..1));
        assert_eq!(span("bytes=2-", 4), Some(2..4));
        for v in [
            "bytes=4-",
            "bytes=-0",
            "bytes=1-0",
            "bytes=0-1,2-3",
            "bits=0-1",
            "bytes=+1-",
        ] {
            assert!(span(v, 4).is_none())
        }
    }
}
