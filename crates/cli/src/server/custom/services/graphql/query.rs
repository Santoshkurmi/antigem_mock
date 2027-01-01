//! Select and type-check the operation before reading or writing shop data.
use super::*;
use graphql_parser::query as q;
use schema::{Signature, Types, base, typename};
type Variables = BTreeMap<String, (String, Value)>;
type Selection = q::SelectionSet<'static, String>;
type Literal = q::Value<'static, String>;
type Directives = [q::Directive<'static, String>];

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Request {
    pub query: String,
    pub operation_name: Option<String>,
    pub variables: Option<BTreeMap<String, Value>>,
}
pub struct Field {
    pub key: String,
    pub name: String,
    pub output: String,
    pub args: BTreeMap<String, Value>,
    pub children: Vec<Field>,
}
pub struct Compiled {
    pub root: &'static str,
    pub fields: Vec<Field>,
}
fn value(input: &Literal, expect: &str, vars: &Variables) -> Result<Value> {
    let v = match input {
        q::Value::Variable(n) => {
            let (kind, v) = vars.get(n).ok_or(ARG)?;
            if kind != expect && kind.strip_suffix('!') != Some(expect) {
                return Err(ARG);
            }
            v.clone()
        }
        q::Value::String(s) => json!(s),
        q::Value::Int(n) => json!(n.as_i64().ok_or(ARG)?),
        q::Value::Boolean(v) => json!(v),
        q::Value::Null => Value::Null,
        _ => return Err(ARG),
    };
    scalar(v, expect)
}
fn scalar(v: Value, ty: &str) -> Result<Value> {
    if v.is_null() && !ty.ends_with('!') {
        return Ok(v);
    }
    match base(ty) {
        "ID" if v.as_str().is_some_and(safe) => Ok(v),
        "String"
            if v.as_str()
                .is_some_and(|v| v.len() <= 256 && !mock_core::pack::sensitive(v)) =>
        {
            Ok(v)
        }
        "Boolean" if v.is_boolean() => Ok(v),
        "Int" if v.as_i64().is_some_and(|n| i32::try_from(n).is_ok()) => Ok(v),
        _ => Err(ARG),
    }
}
fn include(ds: &Directives, vars: &Variables) -> Result<bool> {
    let mut seen = BTreeSet::new();
    let mut show = true;
    for d in ds {
        if !seen.insert(&d.name)
            || !matches!(d.name.as_str(), "skip" | "include")
            || d.arguments.len() != 1
            || d.arguments[0].0 != "if"
        {
            return Err(ARG);
        }
        let yes = value(&d.arguments[0].1, "Boolean!", vars)? == true;
        show &= yes == (d.name == "include");
    }
    Ok(show)
}
struct Walk<'a> {
    types: &'a Types,
    vars: Variables,
    fragments: BTreeMap<String, &'a q::FragmentDefinition<'static, String>>,
    introspection: bool,
    budget: usize,
}
impl Walk<'_> {
    fn signature(&self, ty: &str, name: &str) -> Result<Signature> {
        if name == "__typename" {
            return Ok(Signature::simple("String!"));
        }
        if ty == "Query" && name == "__schema" && self.introspection {
            return Ok(Signature::simple("__Schema!"));
        }
        self.types
            .get(ty)
            .and_then(|fs| fs.get(name))
            .cloned()
            .ok_or(BAD)
    }
    fn select(
        &mut self,
        ty: &str,
        set: &Selection,
        depth: usize,
        multiplier: usize,
    ) -> Result<Vec<Field>> {
        if depth > 8 {
            return Err(COST);
        }
        let mut fields = vec![];
        for item in &set.items {
            self.budget = self.budget.checked_sub(multiplier).ok_or(COST)?;
            match item {
                q::Selection::Field(f) => {
                    let sig = self.signature(ty, &f.name)?;
                    let mut args = BTreeMap::new();
                    for (name, v) in &f.arguments {
                        let val = value(v, sig.args.get(name).ok_or(ARG)?, &self.vars)?;
                        if args.insert(name.clone(), val).is_some() {
                            return Err(ARG);
                        }
                    }
                    for (k, t) in &sig.args {
                        if t.ends_with('!') && !args.contains_key(k) {
                            return Err(ARG);
                        }
                    }
                    let mut factor = multiplier;
                    if f.name == "products" {
                        let n = args["first"]
                            .as_u64()
                            .filter(|n| (1..=20).contains(n))
                            .ok_or(COST)?;
                        factor *= n as usize;
                        if args["maxPrice"].as_u64().is_none() {
                            return Err(ARG);
                        }
                        if let Some(s) = args.get("after").and_then(Value::as_str)
                            && (s.is_empty()
                                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'))
                        {
                            return Err(ARG);
                        }
                    }
                    if f.name == "purchase"
                        && (!args["key"].as_str().is_some_and(safe)
                            || !args["quantity"]
                                .as_u64()
                                .is_some_and(|n| (1..=100).contains(&n)))
                    {
                        return Err(ARG);
                    }
                    let target = base(&sig.output);
                    if self.types.contains_key(target) == f.selection_set.items.is_empty() {
                        return Err(BAD);
                    }
                    let children = if f.selection_set.items.is_empty() {
                        vec![]
                    } else {
                        self.select(target, &f.selection_set, depth + 1, factor)?
                    };
                    if include(&f.directives, &self.vars)? {
                        fields.push(Field {
                            key: f.alias.as_ref().unwrap_or(&f.name).clone(),
                            name: f.name.clone(),
                            output: sig.output,
                            args,
                            children,
                        })
                    }
                }
                q::Selection::FragmentSpread(spread) => {
                    let def = *self.fragments.get(&spread.fragment_name).ok_or(BAD)?;
                    let q::TypeCondition::On(t) = &def.type_condition;
                    if t != ty || !def.directives.is_empty() {
                        return Err(BAD);
                    }
                    let nested = self.select(ty, &def.selection_set, depth + 1, multiplier)?;
                    if include(&spread.directives, &self.vars)? {
                        fields.extend(nested)
                    }
                }
                q::Selection::InlineFragment(f) => {
                    if f.type_condition
                        .as_ref()
                        .is_some_and(|q::TypeCondition::On(t)| t != ty)
                    {
                        return Err(BAD);
                    }
                    let nested = self.select(ty, &f.selection_set, depth + 1, multiplier)?;
                    if include(&f.directives, &self.vars)? {
                        fields.extend(nested)
                    }
                }
            }
        }
        let mut names = BTreeSet::new();
        if fields.iter().any(|f| !names.insert(f.key.clone())) {
            return Err(BAD);
        }
        Ok(fields)
    }
}
impl Request {
    pub fn compile(&self, types: &Types, introspection: bool) -> Result<Compiled> {
        if self.query.len() > 8192 || !schema::bounded(&self.query) {
            return Err(COST);
        }
        let doc = q::parse_query::<String>(&self.query)
            .map_err(|_| BAD)?
            .into_static();
        let mut operations = BTreeMap::new();
        let mut fragments = BTreeMap::new();
        for definition in &doc.definitions {
            use q::OperationDefinition as Op;
            match definition {
                q::Definition::Operation(op) => {
                    let (name, root, variables, ds, fields) = match op {
                        Op::SelectionSet(s) => (None, "Query", &[][..], &[][..], s),
                        Op::Query(v) => (
                            v.name.clone(),
                            "Query",
                            v.variable_definitions.as_slice(),
                            v.directives.as_slice(),
                            &v.selection_set,
                        ),
                        Op::Mutation(v) => (
                            v.name.clone(),
                            "Mutation",
                            v.variable_definitions.as_slice(),
                            v.directives.as_slice(),
                            &v.selection_set,
                        ),
                        Op::Subscription(v) => (
                            v.name.clone(),
                            "Subscription",
                            v.variable_definitions.as_slice(),
                            v.directives.as_slice(),
                            &v.selection_set,
                        ),
                    };
                    if !ds.is_empty()
                        || operations.insert(name, (root, variables, fields)).is_some()
                    {
                        return Err(BAD);
                    }
                }
                q::Definition::Fragment(f) => {
                    if fragments.insert(f.name.clone(), f).is_some() {
                        return Err(BAD);
                    }
                }
            }
        }
        if operations.len() > 1 && (self.operation_name.is_none() || operations.contains_key(&None))
        {
            return Err(BAD);
        }
        let &(root, declared, set) = if self.operation_name.is_some() {
            operations.get(&self.operation_name)
        } else {
            operations.values().next()
        }
        .ok_or(BAD)?;
        if !types.contains_key(root) {
            return Err(BAD);
        }
        let mut input = self.variables.clone().unwrap_or_default();
        let mut vars = Variables::new();
        for v in declared {
            let kind = typename(&v.var_type);
            if !matches!(
                kind.trim_end_matches('!'),
                "Int" | "ID" | "Boolean" | "String"
            ) {
                return Err(ARG);
            }
            let fallback = v
                .default_value
                .as_ref()
                .map(|v| value(v, &kind, &Variables::new()))
                .transpose()?;
            let raw = input.remove(&v.name).or(fallback).unwrap_or_default();
            let data = scalar(raw, &kind)?;
            if vars.insert(v.name.clone(), (kind, data)).is_some() {
                return Err(ARG);
            }
        }
        if !input.is_empty() {
            return Err(ARG);
        }
        let mut walk = Walk {
            types,
            fragments,
            vars,
            introspection,
            budget: 160,
        };
        let fields = walk.select(root, set, 1, 1)?;
        if root == "Subscription" && (fields.len() != 1 || fields[0].name != "productChanged") {
            return Err(BAD);
        }
        Ok(Compiled { root, fields })
    }
}
