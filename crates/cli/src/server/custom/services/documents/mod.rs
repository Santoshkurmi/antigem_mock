//! Stateless inert document fixtures. No remote imports or active HTML origins.
use super::*;
mod xml;
const BAD: Diagnostic = Diagnostic("invalid_document");
const MEDIA: Diagnostic = Diagnostic("document_media");
const DENY: Diagnostic = Diagnostic("document_denied");
const SIZE: Diagnostic = Diagnostic("document_size");
const KINDS: [&str; 7] = ["text", "html", "csv", "custom", "xml", "soap11", "soap12"];
const MAX: usize = 131072;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema: String,
    wsdl: Option<Vec<u8>>,
    custom_mime: String,
    binary_refs: Vec<String>,
    templates: BTreeMap<String, String>,
    mirror: xml::Lines,
}
pub(super) struct Profile {
    custom: String,
    refs: BTreeSet<String>,
    examples: BTreeMap<String, String>,
}
struct Output {
    status: u16,
    body: String,
    fields: Value,
}

impl Profile {
    pub(super) fn compile(v: &Value) -> Result<Self> {
        files::screen(v)?;
        let mut c: Config = serde_json::from_value(v.clone()).map_err(|_| BAD)?;
        if c.schema != "antigem.documents/v1"
            || !c
                .custom_mime
                .strip_prefix("application/vnd.")
                .is_some_and(|s| {
                    !s.is_empty()
                        && s.len() <= 48
                        && s.bytes().all(|b| {
                            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.'
                        })
                })
            || c.binary_refs.len() > 16
            || c.binary_refs
                .iter()
                .any(|r| !r.strip_prefix("cid:").is_some_and(safe))
            || c.templates.len() != 4
            || c.templates.values().any(|t| t.len() > 8192)
        {
            return Err(BAD);
        }
        xml::review(c.wsdl.as_deref().unwrap_or(xml::WSDL.as_bytes()))?;
        for kind in ["xml", "soap11", "soap12"] {
            c.templates
                .insert(kind.into(), c.mirror.render(kind, false));
        }
        let p = Self {
            custom: c.custom_mime,
            refs: c.binary_refs.into_iter().collect(),
            examples: c.templates,
        };
        for kind in KINDS {
            let sample = p.examples.get(kind).ok_or(BAD)?;
            if sample.len() > 16384 || p.process(kind, sample, Some(xml::ACTION))?.status != 200 {
                return Err(BAD);
            }
        }
        Ok(p)
    }
    fn mime<'a>(&'a self, kind: &str) -> Result<&'a str> {
        Ok(match kind {
            "text" => "text/plain",
            "html" => "text/html",
            "csv" => "text/csv",
            "xml" => "application/xml",
            "custom" => &self.custom,
            "soap11" => "text/xml",
            "soap12" => "application/soap+xml",
            _ => return Err(MISS),
        })
    }
    fn process(&self, kind: &str, text: &str, action: Option<&str>) -> Result<Output> {
        if text.len() > MAX {
            return Err(SIZE);
        }
        if text.is_empty() || text.contains('\0') || text.starts_with('\u{feff}') {
            return Err(BAD);
        }
        let fields = match kind {
            "text" | "html" | "custom" => json!({"text":text}),
            "csv" => csv_fields(text)?,
            "xml" | "soap11" | "soap12" => return xml::handle(kind, text, &self.refs, action),
            _ => return Err(MISS),
        };
        Ok(Output {
            status: 200,
            body: text.into(),
            fields,
        })
    }
    fn reply(&self, kind: &str, head: &Parts, bytes: &[u8]) -> Result<Reply> {
        if head.method != "POST" {
            return Ok(error(405, "document_post_required"));
        }
        if head.uri.query().is_some() || head.headers.contains_key("content-encoding") {
            return Err(MEDIA);
        }
        let single = |name: &str| -> Result<Option<&str>> {
            let mut all = head.headers.get_all(name).iter();
            let v = all
                .next()
                .map(|v| v.to_str().map_err(|_| MEDIA))
                .transpose()?;
            if all.next().is_some() {
                return Err(MEDIA);
            }
            Ok(v)
        };
        let mime = self.mime(kind)?;
        let mut params = single("content-type")?.ok_or(MEDIA)?.split(';');
        if !params
            .next()
            .unwrap_or_default()
            .trim()
            .eq_ignore_ascii_case(mime)
        {
            return Err(MEDIA);
        }
        let soap_header = single("soapaction")?.map(unquote).transpose()?;
        let mut action = if kind == "soap11" { soap_header } else { None };
        let mut encoding = false;
        for param in params {
            let (k, v) = param.trim().split_once('=').ok_or(MEDIA)?;
            let value = unquote(v.trim())?;
            match k.trim().to_ascii_lowercase().as_str() {
                "charset" if !encoding && value.eq_ignore_ascii_case("utf-8") => encoding = true,
                "action" if kind == "soap12" && action.is_none() => action = Some(value),
                _ => return Err(MEDIA),
            }
        }
        // Zeep also carries a SOAPAction header on SOAP 1.2. Accept it only
        // when it agrees with the mandatory media type parameter.
        if soap_header.is_some() && soap_header != action {
            return Err(MEDIA);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| BAD)?;
        let output = self.process(kind, text, action)?;
        let mut reply = Response::builder()
            .status(output.status)
            .header("content-type", format!("{mime}; charset=utf-8"))
            .header("cache-control", "no-store")
            .header("x-content-type-options", "nosniff")
            .header("content-security-policy", "default-src 'none'; sandbox");
        if matches!(kind, "html" | "custom" | "csv") {
            reply = reply.header("content-disposition", "attachment")
        }
        reply.body(full(Bytes::from(output.body))).map_err(|_| BAD)
    }
}
fn unquote(v: &str) -> Result<&str> {
    if let Some(s) = v.strip_prefix('"') {
        s.strip_suffix('"').ok_or(MEDIA)
    } else if v.contains('"') {
        Err(MEDIA)
    } else {
        Ok(v)
    }
}

// The csv crate accepts an unfinished quoted field at EOF. Require a complete
// quote pair and reject garbage after it before decoding the table.
fn csv_fields(text: &str) -> Result<Value> {
    let mut quoted = false;
    let mut closed = false;
    let mut start = true;
    let mut iter = text.bytes().peekable();
    while let Some(b) = iter.next() {
        if quoted {
            if b == b'"' {
                if iter.peek() == Some(&b'"') {
                    iter.next();
                } else {
                    quoted = false;
                    closed = true
                }
            }
        } else if matches!(b, b',' | b'\r' | b'\n') {
            start = true;
            closed = false;
        } else if closed || (b == b'"' && !start) {
            return Err(BAD);
        } else {
            quoted = b == b'"';
            start = false
        }
    }
    if quoted {
        return Err(BAD);
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.as_bytes());
    let mut rows = Vec::<Vec<String>>::new();
    for item in reader.records() {
        let record = item.map_err(|_| BAD)?;
        if rows.len() > 128 || record.len() > 16 || record.iter().any(|s| s.len() > 4096) {
            return Err(SIZE);
        }
        rows.push(record.iter().map(String::from).collect())
    }
    if rows.len() < 2 || rows[0].iter().any(|v| v.is_empty()) {
        return Err(BAD);
    }
    let columns = rows.remove(0);
    Ok(json!({"columns":columns,"rows":rows}))
}
fn failure(e: Diagnostic) -> Reply {
    error(
        match e {
            STALE_PROJECT => 409,
            DENY => 403,
            MISS => 404,
            SIZE => 413,
            MEDIA => 415,
            _ => 400,
        },
        e.0,
    )
}
pub(in crate::server) fn route(
    state: &State,
    g: &Grant,
    head: &Parts,
    bytes: &[u8],
) -> Option<Reply> {
    let (id, kind) = head.uri.path().strip_prefix(PREFIX)?.split_once('/')?;
    let profile = {
        let b = state.services.as_ref()?.lock().unwrap();
        let p = b.active.as_ref()?.documents_profiles.get(id)?.clone();
        if let Err(e) = authorize_service(g, &b, DENY) {
            return Some(failure(e));
        }
        p
    };
    Some(profile.reply(kind, head, bytes).unwrap_or_else(failure))
}

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "documents_status")]
    Status {},
    #[serde(rename = "documents_check")]
    Check {
        service: String,
        expected: u64,
        key_id: u64,
        kind: String,
        body: String,
        assertions: BTreeMap<String, Value>,
        action_name: Option<String>,
    },
}
fn execute(s: &State, a: Action, owner: bool) -> Result<Value> {
    let registry = s.services.as_ref().ok_or(MISS)?;
    let Action::Check {
        service,
        expected,
        key_id,
        kind,
        body,
        assertions,
        action_name,
    } = a
    else {
        let b = registry.lock().unwrap();
        let profiles = b
            .active
            .iter()
            .flat_map(|p| &p.documents_profiles)
            .map(|(id, p)| {
                let media = KINDS
                    .into_iter()
                    .map(|k| (k, p.mime(k).unwrap_or_default()))
                    .collect::<BTreeMap<_, _>>();
                json!({"service":id,"media":media,"examples":p.examples,"refs":p.refs})
            })
            .collect::<Vec<_>>();
        return Ok(
            json!({"revision":b.revision,"profiles":profiles,"action_name":xml::ACTION,
            "wsdl":xml::WSDL,"wsdl_sha256":hash(xml::WSDL.as_bytes())}),
        );
    };
    if !owner {
        return Err(DENY);
    }
    let key = s.keys.lock().unwrap().by_id(key_id).ok_or(DENY)?;
    let p = {
        let b = registry.lock().unwrap();
        if expected != b.revision {
            return Err(STALE_PROJECT);
        }
        authorize_service(&key, &b, DENY)?;
        b.active
            .as_ref()
            .and_then(|p| p.documents_profiles.get(&service))
            .cloned()
            .ok_or(MISS)?
    };
    if body.len() > 16384 || assertions.len() > 16 {
        return Err(SIZE);
    }
    let output = p.process(&kind, &body, action_name.as_deref())?;
    let mut failed = vec![];
    for (selector, value) in &assertions {
        if !selector.starts_with('/')
            || selector.len() > 64
            || selector.matches('/').count() > 3
            || selector
                .split('/')
                .skip(1)
                .any(|t| t.is_empty() || !t.bytes().all(|c| c.is_ascii_alphanumeric()))
            || !value.is_string()
        {
            return Err(BAD);
        }
        if output.fields.pointer(selector) != Some(value) {
            failed.push(selector)
        }
    }
    Ok(
        json!({"passed":failed.is_empty()&&(output.status==200||assertions.contains_key("/fault")),
        "failed":failed,"fields":output.fields,"status":output.status,"response":output.body,"media":p.mime(&kind)?}),
    )
}
pub(in crate::server) fn manage(s: &State, bytes: &[u8], owner: bool) -> Reply {
    parse(bytes, Format::Json)
        .map_err(|_| BAD)
        .and_then(|a| execute(s, a, owner))
        .map_or_else(failure, |v| json_reply(200, v))
}
