//! Collection hooks operate only on test data. No URL, credentials, response
//! headers, cookie jar or mutable grant crosses the script boundary.
use super::*;
use crate::server::services::scripts::{Approved, Input};
impl Case {
    fn javascript(&self, c: &Collection, step: &Step, hook: &str) -> Result<Option<Arc<Approved>>> {
        let script = self
            .run
            .hooks
            .get(hook, &c.service, &format!("{}.{}", c.id, step.id));
        if self.run.generation != self.run.hooks.generation() {
            return Err(STALE);
        }
        if script.is_some() && step.request.url.starts_with("/_auth") {
            return Err(DENIED);
        }
        Ok(script)
    }
    fn update(&mut self, c: &Collection, values: Variables) -> Result<()> {
        plan::variables(&values, c.binding.as_deref())?;
        if values
            .keys()
            .any(|name| c.steps.iter().any(|s| s.capture.contains_key(name)))
        {
            return Err(DENIED);
        }
        if self.run.generation != self.run.hooks.generation() {
            return Err(STALE);
        }
        self.variables.extend(values);
        Ok(())
    }
    pub(super) fn before(
        &mut self,
        c: &Collection,
        step: &Step,
        request: &mut Prepared,
    ) -> Result<()> {
        let Some(rule) = self.javascript(c, step, "pre_request")? else {
            return Ok(());
        };
        let value = if request.data.is_empty() {
            Value::Null
        } else {
            if !request
                .headers
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|s| s.split(';').next() == Some("application/json"))
                || !safe_result(&request.data, &request.protected)
            {
                return Err(DENIED);
            }
            mock_core::decode(&request.data, Format::Json)?
        };
        let out = rule.live(Input {
            request: json!({"method":request.method,"body":value}),
            value,
            variables: self.variables.clone(),
            ..Default::default()
        })?;
        if request.data.is_empty() {
            if !out.value.is_null() {
                return Err(BAD);
            }
        } else {
            let bytes = out.value.to_string();
            if !out.value.is_object() || !safe_result(bytes.as_bytes(), &request.protected) {
                return Err(BAD);
            }
            plan::check_content(bytes.as_bytes())?;
            request.data = bytes.into()
        }
        self.update(c, out.variables)
    }
    pub(super) fn after(
        &mut self,
        c: &Collection,
        step: &Step,
        answer: &Answer,
        checks: &mut Vec<Value>,
    ) -> Result<()> {
        let Some(rule) = self.javascript(c, step, "post_response")? else {
            return Ok(());
        };
        let out = rule.observe(Input {
            response: json!({"status":answer.status,"body":answer.json}),
            value: answer.json.clone(),
            variables: self.variables.clone(),
            ..Default::default()
        })?;
        for check in &out.assertions {
            checks.push(json!({"source":"javascript","field":check["name"],"expected":true,"actual":check["passed"],"passed":check["passed"]}))
        }
        if !out.passed() {
            return Err(Diagnostic("script_assertion"));
        }
        self.update(c, out.variables)
    }
}
