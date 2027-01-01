//! All access follows the existing collection projection, actor, cursor and receipt rules.
use super::*;
use query::{Compiled, Field};
struct Resolver<'a> {
    profile: &'a Profile,
    store: &'a mut data::Store,
    model: &'a data::Model,
    actor: data::Actor,
    now: u64,
    path: Vec<Value>,
    errors: Vec<Value>,
    budget: usize,
    calls: usize,
}
impl Resolver<'_> {
    fn db(&mut self, path: &str, method: &str, value: Value, key: Option<&str>) -> Result<Value> {
        self.calls = self.calls.checked_sub(1).ok_or(COST)?;
        let mut req = hyper::Request::builder()
            .uri(format!("/{}/{path}", self.model.mount))
            .method(method)
            .header("content-type", "application/json");
        if let Some(k) = key {
            req = req.header("idempotency-key", k)
        }
        let (head, ()) = req.body(()).map_err(|_| ARG)?.into_parts();
        let body = if value.is_null() {
            Vec::new()
        } else {
            value.to_string().into_bytes()
        };
        let v = self.store.request(
            self.model,
            &self.actor,
            path.split('?').next().ok_or(BAD)?,
            &head,
            &body,
            self.now,
        )?;
        let mut result = json!(v);
        if result["status"].as_u64().is_none_or(|n| n >= 400) {
            return Err(BAD);
        }
        Ok(result["body"].take())
    }
    fn read(&mut self, table: &str, id: &Value) -> Result<Value> {
        let id = id.as_str().filter(|s| safe(s)).ok_or(ARG)?;
        self.db(&format!("{table}/{id}"), "GET", Value::Null, None)
    }
    fn resolve(&mut self, ty: &str, parent: &Value, f: &Field) -> Result<Value> {
        let a = &f.args;
        match (ty, f.name.as_str()) {
            (_, "__typename") => Ok(json!(ty)),
            ("Query", "__schema") => Ok(
                json!({"queryType":{"name":"Query"},"types":self.profile.types.keys().filter(|n|!n.starts_with("__")).map(|n|json!({"name":n})).collect::<Vec<_>>()}),
            ),
            ("Query", "product") | ("Subscription", "productChanged") => {
                self.read("products", &a["id"])
            }
            ("Query", "order") => self.read("orders", &a["id"]),
            ("Query", "products") => {
                let mut path = format!(
                    "products?filter[price][lte]={}&sort=price&limit={}",
                    a["maxPrice"], a["first"]
                );
                if let Some(cursor) = a.get("after").and_then(Value::as_str) {
                    path.push_str("&cursor=");
                    path.push_str(cursor)
                }
                let mut page = self.db(&path, "GET", Value::Null, None)?;
                Ok(
                    json!({"nodes":page["data"].take(),"total":page["total"],"endCursor":page["next"],"hasNextPage":!page["next"].is_null()}),
                )
            }
            ("Mutation", "purchase") => {
                let mut body = json!({"items":[{"id":a["id"],"quantity":a["quantity"]}]});
                if let Some(coupon) = a.get("coupon").and_then(Value::as_str) {
                    body["coupon"] = json!(coupon)
                }
                self.db("orders", "POST", body, a["key"].as_str())
            }
            ("Order", "totalCents") => Ok(parent["total_cents"].clone()),
            ("Line", "product") => self.read("products", &parent["id"]),
            ("Product", "lineTotal") => {
                let qty = a["quantity"]
                    .as_u64()
                    .filter(|n| (1..=100).contains(n))
                    .ok_or(ARG)?;
                let price = parent["price"].as_u64().ok_or(BAD)?;
                Ok(json!(price.checked_mul(qty).ok_or(ARG)?))
            }
            _ => Ok(parent[&f.name].clone()),
        }
    }
    fn object(&mut self, ty: &str, parent: &Value, fields: &[Field]) -> Result<Value> {
        let mut data = json!({});
        for f in fields {
            self.budget = self.budget.checked_sub(1).ok_or(COST)?;
            self.path.push(json!(f.key));
            let n = self.errors.len();
            let r = self
                .resolve(ty, parent, f)
                .and_then(|v| self.complete(f, v));
            let value = match r {
                Ok(val) => val,
                Err(e) => {
                    if self.errors.len() == n {
                        self.errors.push(json!({"message":"Field could not be resolved","path":self.path,"extensions":{"code":e.0}}));
                    }
                    self.path.pop();
                    if f.output.ends_with('!') {
                        return Err(e);
                    }
                    data[&f.key] = Value::Null;
                    continue;
                }
            };
            self.path.pop();
            data[&f.key] = value;
        }
        Ok(data)
    }
    fn complete(&mut self, f: &Field, v: Value) -> Result<Value> {
        if v.is_null() {
            return if f.output.ends_with('!') {
                Err(BAD)
            } else {
                Ok(Value::Null)
            };
        }
        let target = schema::base(&f.output);
        if f.output.starts_with('[') {
            let values = v.as_array().filter(|vs| vs.len() <= 32).ok_or(COST)?;
            let mut rows = vec![];
            for (i, item) in values.iter().enumerate() {
                self.path.push(json!(i));
                let child = self.object(target, item, &f.children);
                self.path.pop();
                rows.push(child?)
            }
            return Ok(Value::Array(rows));
        }
        match target {
            "Int" if v.as_i64().is_some_and(|i| i32::try_from(i).is_ok()) => Ok(v),
            "String" | "ID" if v.as_str().is_some_and(|s| s.len() <= 512) => Ok(v),
            "Boolean" if v.is_boolean() => Ok(v),
            _ if v.is_object() && self.profile.types.contains_key(target) => {
                self.object(target, &v, &f.children)
            }
            _ => Err(BAD),
        }
    }
}
pub(super) fn run(b: &mut Registry, id: &str, g: &Grant, op: &Compiled, now: u64) -> Result<Value> {
    let plan = b.active.as_ref().ok_or(MISS)?;
    let p = plan.graphql_profiles.get(id).ok_or(MISS)?;
    if p.journey_read {
        let receipt = b.journeys.receipt(g).ok_or(DENY)?;
        if op.root != "Query"
            || op.fields.iter().any(|f| {
                f.name != "order" || f.args.get("id").and_then(Value::as_str) != Some(receipt)
            })
        {
            return Err(DENY);
        }
    }
    let model = plan.models.get(&p.source).ok_or(BAD)?;
    let actor = data::Actor::new(&p.source, g, None, None)?;
    let mut r = Resolver {
        profile: p,
        store: &mut b.database,
        model,
        actor,
        now,
        path: vec![],
        errors: vec![],
        budget: 384,
        calls: 48,
    };
    let mut result = json!({"data":r.object(op.root,&Value::Null,&op.fields).unwrap_or_default()});
    if !r.errors.is_empty() {
        result["errors"] = json!(r.errors)
    }
    if result.to_string().len() > 131072 {
        return Err(COST);
    }
    Ok(result)
}
