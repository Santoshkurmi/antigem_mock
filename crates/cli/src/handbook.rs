//! The allowlist is checked against Git before publishing. No runtime file lookup.
use mock_core::{Diagnostic, Result};
use serde_json::json;
use std::io::{self, Write};

pub static PAGES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/documents.rs"));

pub fn exact(path: &str) -> Option<&'static str> {
    PAGES
        .binary_search_by_key(&path, |p| p.0)
        .ok()
        .map(|n| PAGES[n].1)
}

fn resolve(name: &str) -> Result<(&'static str, &'static str)> {
    if let Ok(i) = PAGES.binary_search_by_key(&name, |p| p.0) {
        return Ok(PAGES[i]);
    }
    let key = name.strip_suffix(".md").unwrap_or(name);
    let mut items = PAGES.iter().copied().filter(|(path, _)| {
        let stem = path.strip_suffix(".md").unwrap();
        stem.eq_ignore_ascii_case(key) || stem.rsplit('/').next().unwrap().eq_ignore_ascii_case(key)
    });
    let first = items.next().ok_or(Diagnostic("doc_not_found"))?;
    if items.next().is_some() {
        return Err(Diagnostic("use_full_doc_path"));
    }
    Ok(first)
}

pub fn command(args: &[String]) -> Result<()> {
    let (args, machine) = match args.split_last() {
        Some((flag, rest)) if flag == "--json" => (rest, true),
        _ => (args, false),
    };
    let mut out = io::stdout().lock();
    let err = |_| Diagnostic("output_io");
    let list = args.is_empty() || args == ["list"];
    if list {
        if machine {
            let pages: Vec<_> = PAGES
                .iter()
                .map(|(path, text)| json!({"path":path,"bytes":text.len()}))
                .collect();
            return writeln!(out, "{}", json!({"version":crate::VERSION,"pages":pages}))
                .map_err(err);
        }
        for (path, _) in PAGES {
            writeln!(out, "{path}").map_err(err)?
        }
        return Ok(());
    }
    if args[0] == "search" {
        let query = args[1..].join(" ").trim().to_lowercase();
        if query.is_empty() || query.len() > 256 {
            return Err(Diagnostic("invalid_doc_query"));
        }
        let mut matches = vec![];
        for (path, body) in PAGES {
            for (index, line) in body.lines().enumerate() {
                let lower = line.to_lowercase();
                let Some(pos) = lower.find(&query) else {
                    continue;
                };
                let skip = lower[..pos].chars().count().saturating_sub(50);
                let snippet: String = line.chars().skip(skip).take(220).collect();
                matches.push(json!({"path":path,"line":index+1,"text":snippet}));
                if !machine {
                    writeln!(out, "{path}:{}: {snippet}", index + 1).map_err(err)?;
                }
                if matches.len() == 50 {
                    break;
                }
            }
            if matches.len() == 50 {
                break;
            }
        }
        if machine {
            writeln!(out, "{}", json!({"matches":matches,"limit":50})).map_err(err)?
        }
        return Ok(());
    }
    let name = match args {
        [name] => name,
        [cmd, name] if cmd == "get" => name,
        _ => return Err(Diagnostic("usage_docs_list_get_search")),
    };
    let (path, body) = resolve(name)?;
    if machine {
        writeln!(out, "{}", json!({"path":path,"markdown":body})).map_err(err)
    } else {
        out.write_all(body.as_bytes()).map_err(err)
    }
}

static EXAMPLES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/examples.rs"));

pub fn example(args: &[String]) -> Result<()> {
    let mut out = io::stdout().lock();
    let err = |_| Diagnostic("output_io");
    match args {
        [] => {
            for (path, _) in EXAMPLES {
                writeln!(out, "{path}").map_err(err)?;
            }
        }
        [key] => {
            let (_, data) = EXAMPLES
                .iter()
                .find(|(path, _)| *path == key || path.rsplit('/').next() == Some(key))
                .ok_or(Diagnostic("example_not_found"))?;
            out.write_all(data.as_bytes()).map_err(err)?;
        }
        _ => return Err(Diagnostic("usage_example")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_is_local() {
        assert_eq!(resolve("user_guide").unwrap().0, "docs/user_guide.md");
        assert!(exact("README.md").is_some());
        assert!(resolve("../README.md").is_err());
        assert!(exact("file:///etc/passwd").is_none());
        assert!(PAGES.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
