//! Only reviewed shop resolvers are bound. An imported schema may omit fields.
use super::*;
use graphql_parser::schema as s;
#[derive(PartialEq, Eq, Clone)]
pub(super) struct Signature {
    pub output: String,
    pub args: BTreeMap<String, String>,
}
impl Signature {
    pub fn simple(output: &str) -> Self {
        Self {
            output: output.into(),
            args: BTreeMap::new(),
        }
    }
}
pub(super) type Types = BTreeMap<String, BTreeMap<String, Signature>>;
const SHOP: &str = include_str!("shop.graphql");
fn definitions(source: &str) -> Result<Types> {
    if source.len() > 16384 || !bounded(source) {
        return Err(BAD);
    }
    let mut types = Types::new();
    let doc = s::parse_schema::<String>(source).map_err(|_| BAD)?;
    for item in doc.definitions {
        let s::Definition::TypeDefinition(s::TypeDefinition::Object(obj)) = item else {
            return Err(BAD);
        };
        if !obj.implements_interfaces.is_empty()
            || !obj.directives.is_empty()
            || obj.fields.is_empty()
        {
            return Err(BAD);
        }
        let mut fields = BTreeMap::new();
        for f in obj.fields {
            if !f.directives.is_empty() {
                return Err(BAD);
            }
            let mut args = BTreeMap::new();
            for a in f.arguments {
                if a.default_value.is_some()
                    || !a.directives.is_empty()
                    || args.insert(a.name, typename(&a.value_type)).is_some()
                {
                    return Err(BAD);
                }
            }
            if fields
                .insert(
                    f.name,
                    Signature {
                        output: typename(&f.field_type),
                        args,
                    },
                )
                .is_some()
            {
                return Err(BAD);
            }
        }
        if types.insert(obj.name, fields).is_some() {
            return Err(BAD);
        }
    }
    Ok(types)
}
pub fn typename(ty: &s::Type<'_, String>) -> String {
    match ty {
        s::Type::NamedType(n) => n.clone(),
        s::Type::NonNullType(t) => format!("{}!", typename(t)),
        s::Type::ListType(t) => format!("[{}]", typename(t)),
    }
}
pub fn base(s: &str) -> &str {
    s.trim_matches(['[', ']', '!'])
}
pub fn bounded(input: &str) -> bool {
    let mut depth = 0usize;
    for b in input.bytes() {
        match b {
            b'(' | b'[' | b'{' => {
                depth += 1;
                if depth > 16 {
                    return false;
                }
            }
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}
pub fn load(sdl: &str) -> Result<Types> {
    let mut defs = definitions(sdl)?;
    let allowed = definitions(SHOP)?;
    if !defs.contains_key("Query") {
        return Err(BAD);
    }
    for (name, fields) in &defs {
        let allowed_fields = allowed.get(name).ok_or(BAD)?;
        for (field, sig) in fields {
            let to = base(&sig.output);
            if allowed_fields.get(field) != Some(sig)
                || (allowed.contains_key(to) && !defs.contains_key(to))
            {
                return Err(BAD);
            }
        }
    }
    defs.insert(
        "__Schema".into(),
        BTreeMap::from([
            ("queryType".into(), Signature::simple("__Type!")),
            ("types".into(), Signature::simple("[__Type!]!")),
        ]),
    );
    defs.insert(
        "__Type".into(),
        BTreeMap::from([("name".into(), Signature::simple("String!"))]),
    );
    Ok(defs)
}
pub fn lines(types: &Types) -> BTreeSet<String> {
    let mut rows = BTreeSet::new();
    for (name, fields) in types {
        if name.starts_with("__") {
            continue;
        }
        for (field, sig) in fields {
            let args = sig
                .args
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ");
            let args = if args.is_empty() {
                String::new()
            } else {
                format!("({args})")
            };
            rows.insert(format!("{name}.{field}{args}: {}", sig.output));
        }
    }
    rows
}
pub fn example(types: &Types) -> String {
    let field = if types["Query"].contains_key("products") {
        "products(maxPrice: 500, first: 1)"
    } else if types["Query"].contains_key("product") {
        r#"product(id: "p1")"#
    } else {
        r#"order(id: "o1")"#
    };
    let body = if field.starts_with("products(")
        && ["total", "nodes", "endCursor"]
            .iter()
            .all(|k| types["ProductPage"].contains_key(*k))
        && ["id", "name", "price"]
            .iter()
            .all(|k| types["Product"].contains_key(*k))
    {
        "total nodes { id name price } endCursor"
    } else if field.starts_with("order(")
        && ["id", "totalCents"]
            .iter()
            .all(|k| types["Order"].contains_key(*k))
    {
        "id totalCents"
    } else {
        "__typename"
    };
    format!("query Sample {{ {field} {{ {body} }} }}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_cannot_add_a_resolver_or_change_a_signature() {
        for altered in [
            SHOP.replace("price: Int!", "cost: Int!"),
            SHOP.replace("stock: Int!", "stock: Int"),
            SHOP.replace("id: ID!", "id: Float!"),
            SHOP.replace("type Product {", "type Product @external {"),
            SHOP.replace("type Product {", "type Product { name: String!"),
        ] {
            assert!(load(&altered).is_err())
        }
        let subset =
            load("type Query { product(id: ID!): Product } type Product { id: ID! }").unwrap();
        assert_eq!(lines(&subset).len(), 2);
        let request: query::Request =
            serde_json::from_value(json!({"query":example(&subset)})).unwrap();
        assert!(request.compile(&subset, false).is_ok());
    }
    #[test]
    fn limit_expansion_and_reject_malformed_input() {
        let types = load(SHOP).unwrap();
        for query in [
            "{".repeat(1000),
            "query{...A} fragment A on Query{...A ...A}".into(),
            "query Test($id: ID!) { product(id:$id){ name } }".into(),
            "{product(id:\"p1\"){name @include(if:1)}}".into(),
            "{product(id:\"p1\"){stock @skip(if:false) cost @skip(if:true)}}".into(),
        ] {
            let request: query::Request = serde_json::from_value(json!({"query":query})).unwrap();
            assert!(request.compile(&types, false).is_err());
        }
    }
}
