use super::*;
use check::{Observed, difference};
use tokio::time::sleep_until;

fn verified_error(row: &Value) -> Value {
    if let Some(assertion) = row["assertions"]
        .as_array()
        .and_then(|a| a.iter().find(|v| v["passed"] == false))
    {
        return difference(
            "assertion",
            assertion["field"].as_str().unwrap_or_default(),
            &assertion["expected"],
            &assertion["actual"],
        );
    }
    missing(row["error"].as_str().unwrap_or("collection_failure"))
}
async fn observe(work: &mut Work, s: &Arc<State>, step: &Step, rule: &Expect) -> Result<Value> {
    if step.wait_ms > 0 {
        sleep(Duration::from_millis(step.wait_ms)).await
    }
    if work
        .plan
        .binding
        .as_ref()
        .is_some_and(|b| Instant::now() >= b.until)
    {
        return Err(DENIED);
    }
    let (mut prepared, key) = work.prepare(s)?;
    if work.measured {
        prepared
            .headers
            .insert("x-mock-measure", "1".parse().unwrap());
    }
    let before = work.case.as_ref().ok_or(BAD)?.run.proof()?;
    let start = Instant::now();
    let deadline = start
        + rule
            .eventually
            .as_ref()
            .map(|v| Duration::from_millis(v.deadline_ms))
            .unwrap_or(prepared.deadline);
    let mut n = 0;
    let mut result = json!({"step":step.id,"method":prepared.method});
    let mut last = None;
    loop {
        let now = Instant::now();
        if now >= deadline {
            let mut delta = last.unwrap_or_else(|| missing("deadline"));
            delta["deadline"] = json!(true);
            result["difference"] = delta;
            work.save(json!({"passed":false}), None)?;
            break;
        }
        n += 1;
        work.receipt = key.clone();
        let case = work.case.as_mut().ok_or(BAD)?;
        case.run.preserve = key.is_some();
        let progress = Mutex::new(Value::Null);
        let wait = prepared.deadline.min(deadline - now);
        let sent = timeout(wait, exchange(&prepared, now, &progress)).await;
        let reply = match sent {
            Ok(Ok(v)) => v,
            failure => {
                let mut delta = last.unwrap_or_else(|| {
                    missing(match failure {
                        Err(_) => "deadline",
                        _ => "transport_failed",
                    })
                });
                if key.is_some() {
                    delta["reconcile"] = json!(true)
                }
                result["difference"] = delta;
                if key.is_none() {
                    work.save(json!({"passed":false}), None)?;
                }
                break;
            }
        };
        let time = micros(now);
        if work.measured {
            result["request_us"] = json!(time);
            result["dispatch_us"] = json!(
                reply
                    .headers
                    .iter()
                    .find(|(k, _)| k == "x-service-dispatch-us")
                    .and_then(|(_, v)| v.parse::<u64>().ok())
            );
        }
        let complete = reply.outcome == "complete";
        if complete || key.is_none() {
            case.run.preserve = false;
            work.receipt = None;
        }
        let after = case.run.proof()?;
        let saved = if rule.lose_reply || rule.receipt {
            key.as_ref().and_then(|k| case.run.receipt(k).ok())
        } else {
            None
        };
        let delta = rule.compare(
            step,
            Observed {
                reply: &reply,
                millis: time.div_ceil(1000),
                before: &before,
                after: &after,
                saved: saved.as_ref(),
            },
        );
        result["status"] = json!(reply.status);
        result["first_us"] = json!(reply.first);
        result["bytes"] = json!(reply.data.len());
        result["chunks"] = json!(reply.count);
        result["recovered"] = json!(rule.lose_reply && saved.is_some());
        if let Some(mut delta) = delta {
            if complete
                && let Some(t) = &rule.eventually
                && n < t.attempts
                && delta["code"] != "privacy"
                && delta["code"] != "unexpected_write"
            {
                last = Some(delta);
                sleep_until(
                    (Instant::now() + Duration::from_millis(t.interval_ms))
                        .min(deadline)
                        .into(),
                )
                .await;
                continue;
            }
            if rule.eventually.is_some() {
                delta["exhausted"] = json!(true)
            }
            result["difference"] = delta;
            if !work.recovering() {
                work.save(json!({"passed":false}), None)?;
            }
        } else {
            let answer = if rule.lose_reply {
                Answer::from_receipt(saved.ok_or(UNKNOWN)?)?
            } else {
                Answer::from_wire(reply)
            };
            work.consume(answer)?;
            let row = work.results.last().ok_or(BAD)?;
            if row["passed"] != true {
                result["difference"] = verified_error(row)
            }
        }
        break;
    }
    result["attempts"] = json!(n);
    result["elapsed_us"] = json!(micros(start));
    Ok(result)
}
fn terminal(control: Option<&Negative>, rows: &[Value]) -> (bool, Value) {
    let failures = rows
        .iter()
        .filter(|v| v.get("difference").is_some())
        .collect::<Vec<_>>();
    let Some(first) = failures.first() else {
        return if control.is_some() {
            (false, missing("negative_not_detected"))
        } else {
            (true, Value::Null)
        };
    };
    let mut delta = first["difference"].clone();
    delta["step"] = first["step"].clone();
    let detected = failures.len() == 1
        && control.is_some_and(|c| c.step == first["step"] && c.code == delta["code"]);
    (detected, delta)
}
pub(super) fn status(lab: &Lab, id: u64, edit: impl FnOnce(&mut Value)) -> Result<()> {
    let mut desk = lab.suites.lock().unwrap();
    let item = desk.jobs.get_mut(&id).ok_or(MISSING)?;
    edit(&mut item.report);
    Ok(())
}
pub(super) async fn attempt(
    s: &Arc<State>,
    lab: &Lab,
    id: u64,
    unit: &Unit,
    pin: &Value,
    work: &mut Work,
) -> Result<Value> {
    let task = &unit.task;
    let mut rows = vec![];
    let start = Instant::now();
    work.position = unit.index;
    work.begin(s)?;
    while let Some(current) = work
        .case
        .as_ref()
        .and_then(|c| c.phase.current(&task.plan.collection))
    {
        if rows.len() >= 64 {
            return Err(BUDGET);
        }
        if client_runs::pin(s)? != *pin {
            return Err(STALE);
        }
        let step = task.plan.collection.step(current)?;
        let phase = work.case.as_ref().ok_or(BAD)?.phase.label();
        let marker = format!("{}-{}", unit.id, rows.len() + 1);
        status(lab, id, |v| {
            v["current"] = json!({"id":unit.id,"step":step.id,"bookmark":marker})
        })?;
        let fallback = Expect::default();
        let rule = task.assertions.get(&step.id).unwrap_or(&fallback);
        let mut row = match observe(work, s, step, rule).await {
            Ok(row) => row,
            Err(e) => {
                if !work.recovering() {
                    work.save(json!({"passed":false}), None)?;
                }
                json!({"step":step.id,"difference":missing(e.0)})
            }
        };
        row["phase"] = json!(phase);
        row["bookmark"] = json!(marker);
        rows.push(row);
        if work.recovering() {
            break;
        }
    }
    let (passed, first) = terminal(task.negative.as_ref(), &rows);
    let mut out = json!({"id":unit.id,"row":unit.index,"service":task.plan.collection.service,"elapsed_us":micros(start),
        "passed":passed&&!work.recovering(),"negative":task.negative.is_some(),"difference":first,"steps":rows});
    if work.recovering() {
        out["difference"] = missing("unconfirmed_write")
    }
    Ok(out)
}
async fn run(s: &Arc<State>, lab: &Lab, plan: &Schedule, id: u64, signal: &Signal) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut retained = 0;
    for unit in &plan.units {
        let mut attempts = vec![];
        let mut stop = None;
        let row = loop {
            if client_runs::pin(s)? != plan.pin {
                return Err(STALE);
            }
            if signal.stopped.load(Ordering::Acquire) {
                return Err(Diagnostic("cancelled"));
            }
            let mut work = Work::new(id, unit.task.plan.clone());
            let outcome = tokio::select! {
                biased;
                _=signal.wake.notified()=>Err(Diagnostic("cancelled")),
                _=sleep_until(deadline.into())=>Err(DEADLINE),
                result=timeout(Duration::from_secs(30),attempt(s,lab,id,unit,&plan.pin,&mut work))=>result.unwrap_or(Err(DEADLINE))
            };
            let mut row=outcome.unwrap_or_else(|e|{
                if matches!(e,DEADLINE|STALE|DENIED|BUDGET|Diagnostic("cancelled")){stop=Some(e)}
                json!({"id":unit.id,"passed":false,"elapsed_us":0,"difference":missing(e.0),"steps":[]})
            });
            if let Some(mut case) = work.case.take() {
                if case.run.preserve {
                    row["recovery"] = json!({"run":case.run.run,"operation":work.receipt});
                    row["passed"] = json!(false);
                    stop = Some(UNKNOWN)
                }
                case.run.retire()?;
            }
            if row["passed"] == true
                || stop.is_some()
                || attempts.len() >= unit.task.retries as usize
            {
                row["prior_failures"] = json!(attempts);
                row["attempt"] = json!(attempts.len() + 1);
                break row;
            }
            attempts.push(row["difference"].clone());
        };
        retained += row.to_string().len();
        if retained > 393216 {
            return Err(BUDGET);
        }
        status(lab, id, |report| {
            let rows = report["results"].as_array_mut().unwrap();
            rows.push(row);
            report["completed"] = json!(rows.len());
            report["current"] = Value::Null;
        })?;
        if let Some(e) = stop {
            return Err(e);
        }
        tokio::task::yield_now().await
    }
    Ok(())
}
pub(super) async fn launch(
    s: Arc<State>,
    lab: Arc<Lab>,
    plan: Schedule,
    id: u64,
    signal: Arc<Signal>,
) {
    let now = Instant::now();
    let outcome = if let Some(profile) = &plan.profile {
        measure::run(&s, &lab, &plan, profile, id, &signal).await
    } else {
        run(&s, &lab, &plan, id, &signal).await
    };
    let _ = status(&lab, id, |v| {
        let passed = outcome.is_ok()
            && (plan.profile.is_none() || v["measurement"]["within_budget"] == true)
            && v["completed"] == v["selected"]
            && v["results"]
                .as_array()
                .is_some_and(|a| a.iter().all(|r| r["passed"] == true));
        v["elapsed_us"] = json!(micros(now));
        v["passed"] = json!(passed);
        v["state"] = json!(match outcome {
            Err(Diagnostic("cancelled")) => "cancelled",
            Err(UNKNOWN) => "reconcile",
            Err(_) => "interrupted",
            Ok(()) => "done",
        });
        v["error"] = json!(outcome.err().map(|e| e.0));
    });
}
