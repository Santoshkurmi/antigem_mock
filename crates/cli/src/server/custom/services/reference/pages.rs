use super::*;
use std::fmt::Write;

struct Section {
    anchor: String,
    title: String,
    body: String,
    parent: Option<String>,
}

fn printable(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn pdf(title: &str, sections: &[Section]) -> String {
    // No embedded links, actions, external files or dynamic fonts. All stream
    // offsets and lengths are byte counts, including the final newline.
    let mut lines = vec![];
    for s in sections {
        for b in printable(&s.title).as_bytes().chunks(92) {
            lines.push((true, std::str::from_utf8(b).unwrap().to_string()));
        }
        for l in s.body.lines() {
            for b in printable(l).as_bytes().chunks(92) {
                lines.push((false, std::str::from_utf8(b).unwrap().to_string()));
            }
        }
        lines.push((false, String::new()));
    }
    let total = lines.len().div_ceil(51);
    let kids = (0..total)
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Count {total} /Kids [{kids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_owned(),
    ];
    let literal = |v: &str| {
        v.replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)")
    };
    for (i, chunk) in lines.chunks(51).enumerate() {
        let mut stream = format!(
            "BT /F1 10 Tf 36 801 Td ({}    {}/{total}) Tj 0 -26 Td\n",
            literal(&printable(title)),
            i + 1
        );
        for (strong, l) in chunk {
            let size = if *strong && l.len() < 80 { 10 } else { 9 };
            writeln!(&mut stream, "/F1 {size} Tf ({}) Tj 0 -14 Td", literal(l)).unwrap();
        }
        stream.push_str("ET\n");
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",5+2*i));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    let mut out = "%PDF-1.4\n".to_owned();
    let mut offsets = vec![];
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        writeln!(&mut out, "{} 0 obj\n{obj}\nendobj", i + 1).unwrap();
    }
    let start = out.len();
    let count = objects.len() + 1;
    writeln!(&mut out, "xref\n0 {count}\n0000000000 65535 f ").unwrap();
    for offset in offsets {
        writeln!(&mut out, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        &mut out,
        "trailer\n<< /Root 1 0 R /Size {count} >>\nstartxref\n{start}\n%%EOF"
    )
    .unwrap();
    out
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
const SEARCH: &str = r#"const input=document.querySelector('input'),panels=[...document.querySelectorAll('section')];function reset(){input.value='';filter()}function filter(){let n=0;for(const p of panels){p.hidden=!p.textContent.toLowerCase().includes(input.value.toLowerCase());if(!p.hidden)n++}document.querySelector('output').textContent=n+' sections'}input.addEventListener('input',filter);document.querySelector('button').addEventListener('click',reset);for(const a of document.links)a.addEventListener('click',reset);filter()"#;
pub(super) fn render(index: &Value, files: &mut BTreeMap<String, String>) -> Result<()> {
    let title = format!(
        "{} API reference, revision {}",
        index["project"].as_str().ok_or(BAD_DOC)?,
        index["revision"]
    );
    let mut sections = vec![Section {
        anchor: "limits".into(),
        title: "Scope and export limits".into(),
        parent: None,
        body: format!(
            "{}\nSource {}\nDeclared and simulated behavior only.\n{}",
            GENERATOR,
            index["source"],
            index["losses"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        ),
    }];
    for (key, anchor) in [
        ("services", "service"),
        ("operations", "op"),
        ("events", "event"),
    ] {
        for v in index[key].as_array().unwrap() {
            let id = v["id"].as_str().ok_or(BAD_DOC)?;
            let heading = if key == "operations" {
                format!(
                    "{} {}",
                    v["method"].as_str().unwrap(),
                    v["path"].as_str().unwrap()
                )
            } else {
                format!("{anchor} {id}")
            };
            let mut body = String::new();
            for (field, value) in v.as_object().unwrap() {
                if !value.is_null() && value != &json!({}) {
                    writeln!(body, "{field}  {value}").unwrap();
                }
            }
            sections.push(Section {
                anchor: format!("{anchor}-{id}"),
                title: heading,
                body,
                parent: v["service"].as_str().map(|s| format!("service-{s}")),
            });
        }
    }
    let digest = STANDARD.encode(Sha256::digest(SEARCH.as_bytes()));
    let mut html = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none';style-src 'unsafe-inline';script-src 'sha256-{digest}';base-uri 'none';form-action 'none'">
<title>{title}</title><style>body{{max-width:76rem;margin:auto;padding:3vw;font:1rem/1.55 system-ui;color:#162c38;background:#f7faf9;overflow-wrap:anywhere}}a{{color:#005f71}}section{{border-top:1px solid #98b6ba;margin-top:1.4rem}}pre{{white-space:pre-wrap;overflow-wrap:anywhere;font-size:.94rem;background:white;border-radius:.45rem;padding:1rem}}nav ul{{columns:18rem}}input,button{{max-width:100%;padding:.45em;font:inherit}}:focus-visible{{outline:3px solid #b45400}}@media print{{nav,aside,section a{{display:none}}section[hidden]{{display:block}}}}</style></head><body><main><h1>{title}</h1><aside><label>Search reference <input type="search"></label> <button>Clear</button> <output aria-live="polite"></output></aside><nav aria-label="Sections"><ul>"#
    );
    let mut md = format!("# {title}\n\n");
    for s in &sections {
        write!(
            html,
            "<li><a href=\"#{}\">{}</a></li>",
            s.anchor,
            escape(&s.title)
        )
        .unwrap();
        writeln!(md, "- [{}](#{})", escape(&s.title), s.anchor).unwrap();
    }
    html.push_str("</ul></nav>");
    for s in &sections {
        write!(
            html,
            "<section id=\"{}\"><h2>{}</h2>",
            s.anchor,
            escape(&s.title)
        )
        .unwrap();
        write!(
            md,
            "\n<a id=\"{}\"></a>\n\n## {}\n\n",
            s.anchor,
            escape(&s.title)
        )
        .unwrap();
        if let Some(parent) = &s.parent {
            write!(html, "<a href=\"#{parent}\">Service and workflow rules</a>").unwrap();
            write!(md, "[Service and workflow rules](#{parent})\n\n").unwrap();
        }
        write!(html, "<pre>{}</pre></section>", escape(&s.body)).unwrap();
        for line in s.body.lines() {
            writeln!(md, "    {line}").unwrap();
        }
    }
    write!(html, "</main><script>{SEARCH}</script></body></html>").unwrap();
    files.insert("markdown".into(), md);
    files.insert("html".into(), html);
    files.insert("pdf".into(), pdf(&title, &sections));
    Ok(())
}
