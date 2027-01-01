//! The XML document profile and the two literal Mirror bindings share a schema.
use super::*;
use roxmltree::{Document, Node, ParsingOptions};
const NS: &str = "urn:antigem:documents";
const S11: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const S12: &str = "http://www.w3.org/2003/05/soap-envelope";
const BAD_XML: Diagnostic = Diagnostic("document_xml");
const BAD_HEADER: Diagnostic = Diagnostic("document_header");
const VERSION: Diagnostic = Diagnostic("document_version");
const BAD_ACTION: Diagnostic = Diagnostic("document_operation");
pub(super) const ACTION: &str = "urn:antigem:Mirror";
pub(super) const WSDL: &str = include_str!("mirror.wsdl");
fn ns(kind: &str) -> &'static str {
    if kind == "soap11" { S11 } else { S12 }
}

fn parsed(text: &str) -> Result<Document<'_>> {
    if let Some(start) = text.strip_prefix("<?xml") {
        let (declaration, _) = start.split_once("?>").ok_or(BAD_XML)?;
        let clean = declaration
            .to_ascii_lowercase()
            .replace([' ', '\t', '\n', '\r'], "")
            .replace('\'', "\"");
        if !matches!(
            clean.as_str(),
            "version=\"1.0\"" | "version=\"1.0\"encoding=\"utf-8\""
        ) {
            return Err(BAD_XML);
        }
    }
    if text.contains("<!DOCTYPE") || text.contains("<!ENTITY") {
        return Err(BAD_XML);
    }
    let doc = Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 512,
            ..Default::default()
        },
    )
    .map_err(|_| BAD_XML)?;
    if doc.descendants().any(|v| {
        v.is_pi()
            || v.is_comment()
            || v.ancestors().take(12).count() > 10
            || v.attributes().len() > 8
    }) {
        return Err(BAD_XML);
    }
    Ok(doc)
}
pub(super) fn review(raw: &[u8]) -> Result<()> {
    if raw.len() > 4096 || raw != WSDL.as_bytes() {
        return Err(Diagnostic("unsupported_wsdl"));
    }
    let d = parsed(WSDL)?;
    let root = d.root_element();
    if root.attribute("targetNamespace") != Some(NS)
        || root
            .descendants()
            .any(|n| matches!(n.tag_name().name(), "import" | "include" | "redefine"))
    {
        return Err(BAD_XML);
    }
    Ok(())
}
fn group<'a, 'b>(node: Node<'a, 'b>) -> Result<Vec<Node<'a, 'b>>> {
    if node.attributes().len() > 0
        || node
            .children()
            .any(|n| n.is_text() && n.text().is_some_and(|t| !t.trim().is_empty()))
    {
        return Err(BAD_XML);
    }
    Ok(node.children().filter(Node::is_element).collect())
}
fn literal(node: Node<'_, '_>) -> Result<String> {
    if node.attributes().len() > 0 || node.children().any(|v| !v.is_text()) {
        return Err(BAD_XML);
    }
    let text = node.children().filter_map(|v| v.text()).collect::<String>();
    if text.len() > 4096 {
        return Err(BAD_XML);
    }
    Ok(text)
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Lines {
    pub trace: String,
    pub lines: Vec<String>,
    pub reference: Option<String>,
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
}
impl Lines {
    fn validate(&self, refs: &BTreeSet<String>) -> Result<()> {
        if !safe(&self.trace) {
            return Err(BAD_HEADER);
        }
        if !(1..=16).contains(&self.lines.len())
            || self.lines.iter().any(|v| v.len() > 4096)
            || self.reference.as_ref().is_some_and(|r| !refs.contains(r))
        {
            return Err(BAD_XML);
        }
        Ok(())
    }
    pub fn render(&self, kind: &str, reply: bool) -> String {
        let env = ns(kind);
        let operation = if reply { "MirrorResponse" } else { "Mirror" };
        let mut content = String::new();
        for v in &self.lines {
            content += &format!("<d:Line>{}</d:Line>", esc(v))
        }
        if let Some(r) = &self.reference {
            content += &format!("<d:Reference>{}</d:Reference>", esc(r))
        }
        if kind == "xml" {
            return format!(r#"<d:Mirror xmlns:d="{NS}">{content}</d:Mirror>"#);
        }
        let mut header = String::new();
        if !reply {
            header = format!(
                "<e:Header><d:Trace>{}</d:Trace></e:Header>",
                esc(&self.trace)
            )
        }
        format!(
            r#"<e:Envelope xmlns:e="{env}" xmlns:d="{NS}">{header}<e:Body><d:{operation}>{content}</d:{operation}></e:Body></e:Envelope>"#
        )
    }
}
fn read(kind: &str, body: &str, refs: &BTreeSet<String>) -> Result<Lines> {
    let doc = parsed(body)?;
    let root = doc.root_element();
    let (payload, trace) = if kind == "xml" {
        (root, "document".to_string())
    } else {
        let env = ns(kind);
        if !root.has_tag_name((env, "Envelope")) {
            return Err(VERSION);
        }
        let children = group(root)?;
        let [head, b] = children.as_slice() else {
            return Err(BAD_HEADER);
        };
        if !head.has_tag_name((env, "Header")) || !b.has_tag_name((env, "Body")) {
            return Err(BAD_HEADER);
        }
        let contents = group(*head)?;
        let [trace] = contents.as_slice() else {
            return Err(BAD_HEADER);
        };
        if !trace.has_tag_name((NS, "Trace")) {
            return Err(BAD_HEADER);
        }
        let operations = group(*b)?;
        let [op] = operations.as_slice() else {
            return Err(BAD_ACTION);
        };
        (*op, literal(*trace)?)
    };
    if !payload.has_tag_name((NS, "Mirror")) {
        return Err(BAD_ACTION);
    }
    let mut lines = Vec::new();
    let mut reference = None;
    for part in group(payload)? {
        if reference.is_some() {
            return Err(BAD_XML);
        }
        if part.has_tag_name((NS, "Line")) {
            lines.push(literal(part)?)
        } else if part.has_tag_name((NS, "Reference")) {
            reference = Some(literal(part)?)
        } else {
            return Err(BAD_XML);
        }
    }
    let payload = Lines {
        trace,
        lines,
        reference,
    };
    payload.validate(refs)?;
    Ok(payload)
}
pub(super) fn handle(
    kind: &str,
    text: &str,
    refs: &BTreeSet<String>,
    action: Option<&str>,
) -> Result<Output> {
    let result = if kind != "xml" && action != Some(ACTION) {
        Err(BAD_ACTION)
    } else {
        read(kind, text, refs)
    };
    match result {
        Ok(payload) => {
            let body = if kind == "xml" {
                text.into()
            } else {
                payload.render(kind, true)
            };
            let fields = json!({"lines":payload.lines,"reference":payload.reference,"trace":if kind=="xml"{None}else{Some(&payload.trace)}});
            Ok(Output {
                status: 200,
                body,
                fields,
            })
        }
        Err(e) if kind == "xml" => Err(e),
        Err(e) => {
            let env = ns(kind);
            let message = e.0;
            let code = if e == VERSION {
                "VersionMismatch"
            } else if kind == "soap11" {
                "Client"
            } else {
                "Sender"
            };
            let detail = if kind == "soap11" {
                format!("<faultcode>e:{code}</faultcode><faultstring>{message}</faultstring>")
            } else {
                format!(
                    r#"<e:Code><e:Value>e:{code}</e:Value></e:Code><e:Reason><e:Text xml:lang="en">{message}</e:Text></e:Reason>"#
                )
            };
            let body = format!(
                r#"<e:Envelope xmlns:e="{env}"><e:Body><e:Fault>{detail}</e:Fault></e:Body></e:Envelope>"#
            );
            Ok(Output {
                status: 500,
                body,
                fields: json!({"fault":message,"code":code}),
            })
        }
    }
}
