//! The transport task receives a prepared request and a host profile only.
//! It has no server state, file handles, DNS resolver, proxy or redirect loop.
use super::*;
#[cfg(feature = "development")]
const TLS: Diagnostic = Diagnostic("target_tls_failed");
fn request_hash(grant: u64, spec: &Spec, capture: bool) -> String {
    hash(&json!([grant, spec, capture]))
}
pub(super) fn preview(
    s: &State,
    session: &Session,
    id: u64,
    spec: Box<Spec>,
    capture: bool,
) -> Result<Value> {
    let mut book = session.book.lock().unwrap();
    book.prune();
    if book.previews.len() >= 32 {
        return Err(LIMIT);
    }
    let grant = book.grant(id)?;
    if capture && grant.capture.is_none() {
        return Err(DENIED);
    }
    if grant.used >= grant.profile.spec.calls {
        return Err(RATE);
    }
    let request_hash = request_hash(id, &spec, capture);
    let p = grant.profile.prepare(s, spec)?;
    let expires = grant.until.min(Instant::now() + Duration::from_secs(30));
    let review = random_id("send-")?;
    let out = json!({"grant":id,"profile":grant.profile.view(),"preview":p.preview,"remaining":grant.profile.spec.calls-grant.used,
        "review":review,"capture":capture,"effect":grant.profile.spec.effect,
        "review_ms":expires.saturating_duration_since(Instant::now()).as_millis()});
    book.previews.insert(
        review,
        Preview {
            grant: id,
            request_hash,
            expires,
            capture,
        },
    );
    Ok(out)
}
struct Delivery {
    profile: Arc<Profile>,
    request: Prepared,
    until: Instant,
    progress: Arc<Mutex<Value>>,
    sent: Arc<AtomicBool>,
}
impl Delivery {
    fn live(&self) -> Result<()> {
        if self.until <= Instant::now() {
            return Err(STALE);
        }
        Ok(())
    }
    async fn wire(&self, started: Instant) -> Result<Transfer> {
        self.live()?;
        let socket = TcpStream::connect(self.request.address)
            .await
            .map_err(|_| NETWORK)?;
        if socket.peer_addr().map_err(|_| NETWORK)? != self.profile.address().into() {
            return Err(DENIED);
        }
        self.live()?;
        match self.profile.spec.transport.as_str() {
            "http" if self.profile.spec.address.is_loopback() => {
                self.transmit(socket, started).await
            }
            #[cfg(feature = "development")]
            "https" => {
                use rustls::pki_types::ServerName;
                let name = ServerName::try_from(self.profile.spec.host.clone()).map_err(|_| TLS)?;
                let config = self.profile.tls.as_ref().ok_or(TLS)?;
                let connector = tokio_rustls::TlsConnector::from(config.clone());
                let tls = connector.connect(name, socket).await.map_err(|_| TLS)?;
                self.transmit(tls, started).await
            }
            _ => Err(POLICY),
        }
    }
    async fn transmit<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(
        &self,
        socket: T,
        started: Instant,
    ) -> Result<Transfer> {
        self.live()?;
        super::super::transmit(
            socket,
            &self.request,
            &self.profile.authority(),
            started,
            &self.progress,
            Some((&self.sent, self.until)),
        )
        .await
    }
    async fn run(self, session: Arc<Session>, id: u64, mut stop: oneshot::Receiver<()>) {
        let now = Instant::now();
        let until = self.until.min(now + self.request.deadline);
        let outcome = tokio::select! {
            biased;
            _=&mut stop=>return,
            answer=timeout(until.saturating_duration_since(now),self.wire(now))=>answer.unwrap_or(Err(Diagnostic("timeout"))),
        };
        let mut book = session.book.lock().unwrap();
        let Some(task) = book.running.remove(&id) else {
            return;
        };
        let mut meta = task.meta;
        let sent = self.sent.load(Ordering::Acquire);
        meta["elapsed_us"] = json!(micros(now));
        meta["sent"] = json!(sent);
        let mut bytes = None;
        let keep = meta["capture"] == true;
        match outcome {
            _ if Instant::now() >= self.until => meta["state"] = json!("expired"),
            Ok(reply) => {
                let redirected = (300..400).contains(&reply.status) && reply.status != 304;
                meta["state"] = json!(if redirected {
                    "redirect_denied"
                } else {
                    reply.outcome
                });
                meta["status"] = json!(reply.status);
                meta["bytes"] = json!(reply.data.len());
                meta["chunks"] = json!(reply.count);
                meta["timing_us"] = json!({"connect":reply.connect,"headers":reply.first,"first_data":reply.received});
                meta["redacted"] = json!(reply.redacted || redirected);
                if !redirected && !reply.redacted && reply.outcome == "complete" {
                    bytes = Some(Bytes::from(reply.data))
                }
            }
            Err(error) => meta["state"] = json!(error.0),
        }
        meta["uncertain"] = json!(
            self.profile.spec.effect == "write"
                && sent
                && (meta["state"] != "complete"
                    || meta["status"].as_u64().is_some_and(|code| code >= 500))
        );
        let grant = task.grant;
        let until = if keep {
            self.until
        } else {
            self.until.min(Instant::now() + Duration::from_secs(30))
        };
        book.push(ResultRow {
            id,
            grant,
            metadata: meta,
            body: bytes,
            until,
            keep,
        })
    }
}

pub(super) fn send(
    s: &State,
    session: &Arc<Session>,
    grant: u64,
    spec: Box<Spec>,
    token: String,
    capture: bool,
) -> Result<Value> {
    let mut book = session.book.lock().unwrap();
    if book.running.len() >= 4 {
        return Err(LIMIT);
    }
    let review = book.previews.remove(&token).ok_or(STALE)?;
    if review.expires <= Instant::now()
        || review.grant != grant
        || review.capture != capture
        || review.request_hash != request_hash(grant, &spec, capture)
    {
        return Err(STALE);
    }
    let acl = book.grant(grant)?;
    let profile = acl.profile.clone();
    if capture && acl.capture.is_none() {
        return Err(DENIED);
    }
    if acl.used >= profile.spec.calls {
        return Err(RATE);
    }
    let request = profile.prepare(s, spec)?;
    let until = acl.until;
    let sequence = acl.used + 1;
    profile.admit()?;
    book.grants.get_mut(&grant).unwrap().used = sequence;
    book.next += 1;
    let id = book.next;
    let (stop, rx) = oneshot::channel();
    let sent = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new(json!({"bytes":0,"chunks":0})));
    let meta = json!({"id":id,"grant":grant,"sequence":sequence,"profile":profile.spec.id,"method":request.method,
        "path":request.target.split('?').next(),"state":"pending","actor":session.actor,"effect":profile.spec.effect,"request_digest":review.request_hash,
        "capture":capture,"remaining":profile.spec.calls-sequence});
    book.running.insert(
        id,
        Task {
            grant,
            meta: meta.clone(),
            sent: sent.clone(),
            stop,
            progress: progress.clone(),
        },
    );
    let delivery = Delivery {
        profile,
        request,
        until,
        progress,
        sent,
    };
    tokio::spawn(delivery.run(session.clone(), id, rx));
    Ok(meta)
}
