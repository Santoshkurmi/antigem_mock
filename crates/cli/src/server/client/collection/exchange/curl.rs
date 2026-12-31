//! A small data grammar for one request. No shell, process, path or environment access.
use super::*;

fn words(input: &str) -> Result<Vec<String>> {
    let mut args = vec![];
    let mut quote = None;
    let mut word = String::new();
    let mut started = false;
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\0' {
            return Err(SHELL);
        }
        if let Some(delimiter) = quote {
            if c == delimiter {
                quote = None
            } else if delimiter == '\'' {
                word.push(c)
            } else {
                match c {
                    '$' | '`' => return Err(SHELL),
                    '\\' => match chars.next().ok_or(SHELL)? {
                        '\n' => (),
                        ch @ ('"' | '\\' | '$' | '`') => word.push(ch),
                        ch => {
                            word.push('\\');
                            word.push(ch)
                        }
                    },
                    _ => word.push(c),
                }
            }
        } else {
            match c {
                ' ' | '\t' => {
                    if started {
                        args.push(std::mem::take(&mut word));
                        started = false
                    }
                }
                '\'' | '"' => {
                    quote = Some(c);
                    started = true
                }
                '\\' => match chars.next().ok_or(SHELL)? {
                    '\n' => (),
                    '\r' if chars.next() == Some('\n') => (),
                    ch => {
                        word.push(ch);
                        started = true
                    }
                },
                '\r' | '\n' | '$' | '`' | '|' | ';' | '&' | '<' | '>' | '(' | ')' | '#' | '*'
                | '~' | '{' | '}' | '[' | ']' => return Err(SHELL),
                _ => {
                    word.push(c);
                    started = true
                }
            }
        }
        if args.len() > 160 || word.len() > 65536 {
            return Err(LIMIT);
        }
    }
    if quote.is_some() {
        return Err(SHELL);
    }
    if started {
        args.push(word)
    }
    Ok(args)
}
fn encode(value: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for c in value.bytes() {
        if c.is_ascii_alphanumeric() || b"-_.~".contains(&c) {
            out.push(c as char)
        } else {
            write!(out, "%{c:02X}").unwrap()
        }
    }
    out
}
pub(super) fn parse(input: &Input, origin: &str, report: &mut Report) -> Result<Value> {
    let mut args = words(input.text.trim())?.into_iter();
    if args.next().as_deref() != Some("curl") {
        return Err(INVALID_FORMAT);
    }
    let mut url = None;
    let mut verb = None;
    let mut headers = vec![];
    let mut media = None;
    let mut data = vec![];
    let mut parts = vec![];
    let mut binary = None;
    while let Some(flag) = args.next() {
        let mut next = || args.next().ok_or(INVALID_FORMAT);
        match flag.as_str() {
            "-q" | "--disable" | "--globoff" | "-g" | "--silent" | "-s" | "--show-error" | "-S"
            | "-sS" => (),
            "-X" | "--request" if verb.is_none() => verb = Some(next()?),
            "--url" if url.is_none() => url = Some(next()?),
            "-H" | "--header" => {
                let field = next()?;
                if field.starts_with('@') {
                    return Err(FILE);
                }
                let (k, v) = field.split_once(':').ok_or(INVALID_FORMAT)?;
                if request::private_name(k) || k.eq_ignore_ascii_case("proxy-authorization") {
                    return Err(SECRET);
                }
                if v.trim().is_empty() || field.contains(['\r', '\n']) {
                    return Err(INVALID_FORMAT);
                }
                if k.eq_ignore_ascii_case("content-type") {
                    if media.replace(v.trim().to_owned()).is_some() {
                        return Err(INVALID_FORMAT);
                    }
                } else {
                    headers.push((k.to_owned(), v.trim().to_owned()))
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-urlencode" => {
                let value = next()?;
                if flag == "--data-binary" && value == "@-" && binary.is_none() {
                    let b = input.stdin_base64.as_deref().ok_or(FILE)?;
                    STANDARD.decode(b).map_err(|_| INVALID_FORMAT)?;
                    binary = Some(b);
                    continue;
                }
                if flag != "--data-raw" && value.starts_with('@') {
                    return Err(FILE);
                }
                if flag == "--data-urlencode" {
                    let (k, v) = value.split_once('=').ok_or(FILE)?;
                    if !identifier(k) || request::private_name(k) {
                        return Err(SECRET);
                    }
                    data.push(format!("{k}={}", encode(v)));
                } else {
                    data.push(value)
                }
            }
            "-F" | "--form" | "--form-string" => {
                let item = next()?;
                let (key, value) = item.split_once('=').ok_or(INVALID_FORMAT)?;
                if value.starts_with(['@', '<']) || flag != "--form-string" && value.contains(';') {
                    return Err(FILE);
                }
                if !identifier(key) || request::private_name(key) {
                    return Err(SECRET);
                }
                parts.push(json!({"name":key,"value":value}));
            }
            "-u" | "--user" | "--oauth2-bearer" | "-b" | "--cookie" => return Err(SECRET),
            "--config" | "-K" | "--upload-file" | "-T" | "--output" | "-o" | "--cookie-jar" => {
                return Err(FILE);
            }
            value if !value.starts_with('-') && url.is_none() => url = Some(flag),
            _ => return Err(UNSUPPORTED),
        }
    }
    let url = relative(
        url.as_deref().ok_or(INVALID_FORMAT)?,
        &input.service,
        origin,
    )?;
    let count = usize::from(!parts.is_empty())
        + usize::from(!data.is_empty())
        + usize::from(binary.is_some());
    if count > 1 || input.stdin_base64.is_some() != binary.is_some() {
        return Err(INVALID_FORMAT);
    }
    let method = verb.unwrap_or_else(|| {
        if count > 0 {
            "POST".into()
        } else {
            "GET".into()
        }
    });
    let mut request = json!({"method":method,"url":url,"headers":headers});
    if count != 0 {
        let default = "application/x-www-form-urlencoded";
        request["body"] = if !parts.is_empty() {
            if media.is_some() {
                return Err(UNSUPPORTED);
            }
            report.loss("/body", "multipart_boundary_is_regenerated");
            json!({"kind":"multipart","parts":parts})
        } else if let Some(bytes) = binary {
            json!({"kind":"binary","media":media.as_deref().unwrap_or(default),"base64":bytes})
        } else {
            let raw = data.join("&");
            let content = media.as_deref().unwrap_or(default);
            if content == default
                && form_urlencoded::parse(raw.as_bytes())
                    .any(|(k, v)| request::private_name(&k) || credentials_in(&v))
            {
                return Err(SECRET);
            }
            json!({"kind":"raw","media":content,"value":raw})
        }
    } else if media.is_some() {
        return Err(UNSUPPORTED);
    }
    report.mapped("/command", "single_request_with_ordered_headers");
    report.loss("/status", "default_200_review_expected_status");
    Ok(json!({"id":"request","status":200,"request":request}))
}
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}
pub(super) fn export(
    s: &State,
    c: &Collection,
    env: &str,
    id: &str,
    report: &mut Report,
) -> Result<Value> {
    let step = c.step(id)?;
    let mut spec = step.request.clone();
    let mut values = c.resolved(env, &Variables::new())?.0;
    values.extend(spec.variables);
    spec.variables = values;
    spec.url = format!("/services/v1/{}{}", c.service, spec.url);
    let prepared = spec.prepare(s, false, None)?;
    let mut command = format!(
        "curl -q --globoff -X {} --url {}",
        quote(&prepared.method),
        quote(text(&prepared.preview["url"])?)
    );
    for pair in list(&prepared.preview, "headers")? {
        command += &format!(
            " -H {}",
            quote(&format!("{}: {}", text(&pair[0])?, text(&pair[1])?))
        )
    }
    let mut stdin = None;
    if let request::Body::Multipart { parts } = &spec.body {
        for part in parts {
            if part.media.is_some() || part.filename.is_some() || part.base64.is_some() {
                return Err(FILE);
            }
            let v = spec.resolve(part.value.as_deref().ok_or(FILE)?, false)?;
            if v.starts_with(['@', '<']) {
                return Err(FILE);
            }
            command += &format!(" --form-string {}", quote(&format!("{}={v}", part.name)));
        }
        report.loss("/body", "multipart_boundary_is_regenerated")
    } else if let Some(content) = prepared.preview["media"].as_str() {
        command += &format!(" -H {}", quote(&format!("Content-Type: {content}")));
        if let Ok(value) = std::str::from_utf8(&prepared.data)
            && !value.contains('\0')
            && !matches!(
                spec.body,
                request::Body::Binary { .. } | request::Body::Multipart { .. }
            )
        {
            command += &format!(" --data-raw {}", quote(value));
        } else {
            stdin = Some(STANDARD.encode(&prepared.data));
            command += " --data-binary @-";
            report.mapped("/stdin_base64", "supply_original_bytes_explicitly");
        }
    }
    report.loss("/auth", "credentials_omitted");
    report.loss("/steps", "single_request_without_workflow");
    Ok(json!({"command":command,"stdin_base64":stdin,"environment":env,"request_id":id}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quote_round_trip() {
        for value in [
            "plain",
            "with space",
            "that's right",
            "\n`literal`$",
            "@literal",
            "",
        ] {
            assert_eq!(
                words(&format!("curl {}", quote(value))).unwrap(),
                vec!["curl", value]
            );
        }
        for bad in [
            "curl \"$x\"",
            "curl $(test)",
            "curl | other",
            "curl ; other",
            "curl > out",
            "curl 'bad",
        ] {
            assert!(words(bad).is_err())
        }
    }
}
