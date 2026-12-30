use super::*;
use serde::{Deserialize, Serialize};

const FIXTURE: &[u8] = include_bytes!("../../../../../fixtures/retrieval.json");
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Document {
    id: String,
    text: String,
    vector: Vec<f64>,
    metadata: BTreeMap<String, String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    schema: String,
    collection: String,
    dimensions: usize,
    documents: Vec<Document>,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Create {
        dimensions: usize,
    },
    Rebuild {},
    Upsert {
        expected: u64,
        document: Document,
    },
    Remove {
        expected: u64,
        id: String,
    },
    Search {
        vector: Vec<f64>,
        filter: Option<BTreeMap<String, String>>,
        limit: Option<usize>,
        cursor: Option<String>,
    },
    FileSearch {
        query: String,
        limit: Option<usize>,
    },
    Citation {
        id: String,
        revision: u64,
        start: usize,
        end: usize,
        quote: String,
    },
}
struct Collection {
    dimensions: usize,
    docs: BTreeMap<String, Document>,
    revision: u64,
}
#[derive(Default)]
pub(super) struct Tenant {
    collections: BTreeMap<String, Collection>,
    receipts: BTreeMap<String, ([u8; 32], Value)>,
}
fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
fn valid(v: &[f64], n: usize) -> Result<()> {
    if v.len() != n {
        return Err(DIM);
    }
    if !(2..=64).contains(&n)
        || v.iter().any(|x| !x.is_finite() || x.abs() > 1e6)
        || norm(v) < 1e-12
    {
        return Err(BAD);
    }
    Ok(())
}
fn similarity(left: &[f64], right: &[f64]) -> f64 {
    (left.iter().zip(right).map(|(x, y)| x * y).sum::<f64>() / (norm(left) * norm(right)))
        .clamp(-1.0, 1.0)
}
fn metadata(m: &BTreeMap<String, String>) -> bool {
    m.len() <= 8 && m.iter().all(|(k, v)| safe(k) && safe(v))
}
impl Collection {
    fn insert(&mut self, d: Document) -> Result<()> {
        if !safe(&d.id)
            || !metadata(&d.metadata)
            || d.text.trim().is_empty()
            || d.text.len() > 512
            || mock_core::pack::sensitive(&d.text)
        {
            return Err(BAD);
        }
        valid(&d.vector, self.dimensions)?;
        if self.docs.len() >= 64 && !self.docs.contains_key(&d.id) {
            return Err(LIMIT);
        }
        self.docs.insert(d.id.clone(), d);
        Ok(())
    }
    fn search(
        &self,
        scope: (u64, &str),
        query: Vec<f64>,
        filter: BTreeMap<String, String>,
        limit: Option<usize>,
        cursor: Option<String>,
    ) -> Result<Value> {
        valid(&query, self.dimensions)?;
        if !metadata(&filter) {
            return Err(BAD);
        }
        let limit = limit.unwrap_or(10);
        if !(1..=32).contains(&limit) {
            return Err(BAD);
        }
        let sig = format!(
            "{:x}",
            Sha256::digest(json!([scope, self.revision, query, filter, limit]).to_string())
        );
        let start = match cursor {
            None => 0,
            Some(token) => {
                let (prefix, offset) = token.split_once(':').ok_or(BAD)?;
                if prefix != sig {
                    return Err(STALE);
                }
                let n = offset.parse::<usize>().map_err(|_| BAD)?;
                if n == 0 || !n.is_multiple_of(limit) || n.to_string() != offset {
                    return Err(BAD);
                }
                n
            }
        };
        let mut found: Vec<_> = self
            .docs
            .values()
            .filter(|d| filter.iter().all(|(k, v)| d.metadata.get(k) == Some(v)))
            .map(|d| (d, similarity(&query, &d.vector)))
            .collect();
        found.sort_by(|(d, a), (e, b)| b.total_cmp(a).then(d.id.cmp(&e.id)));
        if start > found.len() {
            return Err(BAD);
        }
        let rows:Vec<_>=found.iter().skip(start).take(limit).map(|(d,score)|json!({
            "id":d.id,"score":score,"metadata":d.metadata,"citation":{"id":d.id,"revision":self.revision,
                "start":0,"end":d.text.len(),"quote":d.text}})).collect();
        let offset = start + rows.len();
        Ok(
            json!({"revision":self.revision,"matches":rows,"next":(offset<found.len()).then(||format!("{sig}:{offset}")),"synthetic":true}),
        )
    }
}
impl Tenant {
    pub fn apply(&mut self, tenant: u64, v: Value) -> Result<Value> {
        fields(&v, &["collection", "request", "command"])?;
        let name = key(&v["collection"])?;
        let command: Command = serde_json::from_value(v["command"].clone()).map_err(|_| BAD)?;
        let current = self.collections.get(name);
        match command {
            Command::Search {
                vector,
                filter,
                limit,
                cursor,
            } => {
                return current.ok_or(MISSING)?.search(
                    (tenant, name),
                    vector,
                    filter.unwrap_or_default(),
                    limit,
                    cursor,
                );
            }
            Command::FileSearch { query, limit } => {
                let c = current.ok_or(MISSING)?;
                if query.trim().is_empty() || query.len() > 2048 {
                    return Err(BAD);
                }
                return c.search(
                    (tenant, name),
                    vector(&query, c.dimensions),
                    BTreeMap::new(),
                    limit,
                    None,
                );
            }
            Command::Citation {
                id,
                revision,
                start,
                end,
                quote,
            } => {
                let c = current.ok_or(MISSING)?;
                let d = c.docs.get(&id).ok_or(MISSING)?;
                if revision != c.revision {
                    return Err(STALE);
                }
                if start >= end || d.text.get(start..end) != Some(quote.as_str()) {
                    return Err(Diagnostic("citation_mismatch"));
                }
                return Ok(json!({"verified":true,"id":id,"revision":revision}));
            }
            _ => {}
        }
        let token = key(&v["request"])?;
        let fingerprint = Sha256::digest(v.to_string()).into();
        if let Some((old, receipt)) = self.receipts.get(token) {
            return if *old == fingerprint {
                Ok(receipt.clone())
            } else {
                Err(STALE)
            };
        }
        if self.receipts.len() >= 256 || current.is_none() && self.collections.len() >= 8 {
            return Err(LIMIT);
        }
        let revision = current.map_or(1, |v| v.revision + 1);
        match command {
            Command::Create { dimensions } => {
                if current.is_some() {
                    return Err(STALE);
                }
                if !(2..=64).contains(&dimensions) {
                    return Err(DIM);
                }
                self.collections.insert(
                    name.into(),
                    Collection {
                        dimensions,
                        docs: BTreeMap::new(),
                        revision,
                    },
                );
            }
            Command::Rebuild {} => {
                let seed: Snapshot = mock_core::parse(FIXTURE, Format::Json)?;
                if name != seed.collection || seed.schema != "antigem.index/v1" {
                    return Err(BAD);
                }
                let mut fresh = Collection {
                    dimensions: seed.dimensions,
                    docs: BTreeMap::new(),
                    revision,
                };
                for d in seed.documents {
                    fresh.insert(d)?
                }
                self.collections.insert(name.into(), fresh);
            }
            Command::Upsert { expected, document } => {
                let c = self.collections.get_mut(name).ok_or(MISSING)?;
                if c.revision != expected {
                    return Err(STALE);
                }
                c.insert(document)?;
                c.revision = revision;
            }
            Command::Remove { expected, id } => {
                let c = self.collections.get_mut(name).ok_or(MISSING)?;
                if c.revision != expected {
                    return Err(STALE);
                }
                c.docs.remove(&id).ok_or(MISSING)?;
                c.revision = revision;
            }
            _ => return Err(BAD),
        }
        let receipt = json!({"collection":name,"revision":revision,"documents":self.collections[name].docs.len()});
        self.receipts
            .insert(token.to_owned(), (fingerprint, receipt.clone()));
        Ok(receipt)
    }
}
pub(super) fn rerank(v: &Value) -> Result<Value> {
    fields(v, &["query", "documents"])?;
    let query = vector(text(&v["query"])?, 2);
    let mut rows = vec![];
    for (i, d) in array(&v["documents"], 64)?.iter().enumerate() {
        rows.push((i, similarity(&query, &vector(text(d)?, 2))))
    }
    rows.sort_by(|(i, a), (j, b)| b.total_cmp(a).then(i.cmp(j)));
    Ok(
        json!({"synthetic":true,"results":rows.into_iter().map(|(i,score)|json!({"index":i,"relevance_score":score})).collect::<Vec<_>>()}),
    )
}
