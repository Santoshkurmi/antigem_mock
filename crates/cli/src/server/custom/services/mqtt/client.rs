//! Timed local device. No caller-supplied destination or credential.
use super::*;
use wire::{Message, label, read, write};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Step {
    Publish {
        at_ms: u64,
        topic: String,
        text: String,
        qos: u8,
        #[serde(default)]
        retain: bool,
    },
    Expect {
        topic: String,
        text: String,
        qos: u8,
        #[serde(default)]
        retain: bool,
    },
}
impl Step {
    fn message(&self) -> Result<Message> {
        let (topic, text, qos, retain) = match self {
            Self::Publish {
                topic,
                text,
                qos,
                retain,
                ..
            }
            | Self::Expect {
                topic,
                text,
                qos,
                retain,
            } => (topic, text, qos, retain),
        };
        Message {
            topic: topic.clone(),
            text: text.clone(),
            qos: *qos,
            retain: *retain,
        }
        .checked()
    }
}
pub(super) async fn run(
    shared: Shared,
    tenant: &str,
    id: &str,
    filter: Option<String>,
    steps: Vec<Step>,
) -> Result<Value> {
    let rule = shared.profile.rule(tenant, id)?;
    if !rule.simulated {
        return Err(DENY);
    }
    if steps.is_empty() || steps.len() > 16 {
        return Err(BAD);
    }
    if let Some(f) = &filter
        && (!wire::topic(f, true) || !rule.permits(f, false))
    {
        return Err(DENY);
    }
    let mut last = 0;
    for step in &steps {
        let m = step.message()?;
        if let Step::Publish { at_ms, .. } = step {
            if *at_ms < last || *at_ms > 3000 {
                return Err(BAD);
            }
            if !rule.permits(&m.topic, true) {
                return Err(DENY);
            }
            last = *at_ms;
        } else if filter.is_none() {
            return Err(BAD);
        }
    }
    let pass = shared
        .ledger
        .lock()
        .unwrap()
        .get_mut(tenant)
        .ok_or(OFF)?
        .credential(id)?;
    let mut socket = TcpStream::connect((LOCAL, shared.port))
        .await
        .map_err(|_| OFF)?;
    let mut data = b"\x00\x04MQTT\x04\xc2\x00\x0a".to_vec();
    for item in [id, tenant, &pass] {
        label(&mut data, item)
    }
    write(&mut socket, 0x10, &data).await?;
    if read(&mut socket).await? != (0x20, vec![0, 0]) {
        return Err(DENY);
    }
    if let Some(f) = filter {
        let mut sub = vec![0, 1];
        label(&mut sub, &f);
        sub.push(1);
        write(&mut socket, 0x82, &sub).await?;
        if read(&mut socket).await? != (0x90, vec![0, 1, 1]) {
            return Err(DENY);
        }
    }
    let base = tokio::time::Instant::now();
    let mut results = vec![];
    let mut passed = true;
    let mut pending = BTreeSet::new();
    for (i, step) in steps.iter().enumerate() {
        let m = step.message()?;
        let pid = 2 + i as u16;
        if let Step::Publish { at_ms, .. } = step {
            tokio::time::sleep_until(base + Duration::from_millis(*at_ms)).await;
            if !shared.live() {
                return Err(OFF);
            }
            m.send(&mut socket, pid, false).await?;
            if m.qos == 1 {
                pending.insert(pid);
            }
            results.push(
                json!({"op":"publish","topic":m.topic,"ms":base.elapsed().as_millis() as u64}),
            );
        } else {
            let delivered = timeout(Duration::from_millis(750), async {
                loop {
                    let (tag, data) = read(&mut socket).await?;
                    if tag == 0x40
                        && data.len() == 2
                        && pending.remove(&u16::from_be_bytes([data[0], data[1]]))
                    {
                        continue;
                    }
                    let (got, packet) = Message::decode(tag, &data)?;
                    if let Some(n) = packet {
                        write(&mut socket, 0x40, &n.to_be_bytes()).await?
                    }
                    break Ok::<_, Diagnostic>(got);
                }
            })
            .await;
            let Ok(delivered) = delivered else {
                results.push(json!({"op":"expect","passed":false,"timeout":true}));
                return Ok(json!({"passed":false,"results":results}));
            };
            let got = delivered?;
            let ok = m.topic == got.topic
                && m.qos == got.qos
                && m.text == got.text
                && m.retain == got.retain;
            passed &= ok;
            results.push(json!({"op":"expect","passed":ok,"topic":got.topic,"qos":got.qos,"retain":got.retain,"bytes":got.text.len()}));
        }
    }
    // PINGRESP is an ordering barrier even for QoS 0. Drain any extra matching deliveries.
    write(&mut socket, 0xc0, &[]).await?;
    loop {
        let (tag, data) = read(&mut socket).await?;
        if tag == 0xd0 && data.is_empty() {
            break;
        }
        if tag == 0x40 && data.len() == 2 && pending.remove(&u16::from_be_bytes([data[0], data[1]]))
        {
            continue;
        }
        let (_, pid) = Message::decode(tag, &data)?;
        if let Some(n) = pid {
            write(&mut socket, 0x40, &n.to_be_bytes()).await?
        }
    }
    write(&mut socket, 0xe0, &[]).await?;
    Ok(json!({"passed":passed&&pending.is_empty(),"results":results}))
}
