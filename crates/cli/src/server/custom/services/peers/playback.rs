use super::*;
use tokio::net::TcpSocket;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Packet {
    at_ms: u64,
    hex: Option<String>,
    text: Option<String>,
    generate: Option<usize>,
    expect_hex: Option<String>,
    #[serde(default)]
    expect_fields: BTreeMap<String, Value>,
}
enum Client {
    Tcp(TcpStream, Vec<u8>),
    Udp(UdpSocket, String),
}
impl Client {
    async fn connect(e: &Endpoint) -> Result<Self> {
        let addr = (LOCAL, e.port);
        if e.profile.udp() {
            let socket = UdpSocket::bind((LOCAL, 0)).await.map_err(|_| OFF)?;
            let ticket = e.permit(socket.local_addr().map_err(|_| OFF)?.port())?;
            socket.connect(addr).await.map_err(|_| OFF)?;
            Ok(Self::Udp(socket, ticket))
        } else {
            let socket = TcpSocket::new_v4().map_err(|_| OFF)?;
            socket.bind((LOCAL, 0).into()).map_err(|_| OFF)?;
            let ticket = e.permit(socket.local_addr().map_err(|_| OFF)?.port())?;
            let mut stream = socket.connect(addr.into()).await.map_err(|_| OFF)?;
            stream.write_all(ticket.as_bytes()).await.map_err(|_| OFF)?;
            Ok(Self::Tcp(stream, Vec::new()))
        }
    }
    async fn send(&mut self, b: &[u8]) -> Result<()> {
        match self {
            Self::Tcp(s, _) => s.write_all(b).await.map_err(|_| OFF)?,
            Self::Udp(s, ticket) => {
                s.send(&[ticket.as_bytes(), b].concat())
                    .await
                    .map_err(|_| OFF)?;
            }
        }
        Ok(())
    }
    async fn read(&mut self, p: &Profile) -> Result<Vec<u8>> {
        let mut buf = [0; MAX + 1];
        match self {
            Self::Udp(s, _) => {
                let n = s.recv(&mut buf).await.map_err(|_| OFF)?;
                if n > MAX {
                    return Err(BAD);
                }
                Ok(buf[..n].to_vec())
            }
            Self::Tcp(s, b) => loop {
                if let Some(frame) = p.take(b)? {
                    return Ok(frame);
                }
                let n = s.read(&mut buf).await.map_err(|_| OFF)?;
                if n == 0 {
                    return Err(OFF);
                }
                b.extend(&buf[..n])
            },
        }
    }
}
pub(super) async fn play(e: Endpoint, packets: Vec<Packet>) -> Result<Value> {
    if packets.is_empty() || packets.len() > 16 {
        return Err(BAD);
    }
    let mut offset = 0;
    let p = &e.profile;
    let mut frames = Vec::new();
    for pkt in &packets {
        if pkt.at_ms < offset || pkt.at_ms > 3000 {
            return Err(BAD);
        }
        offset = pkt.at_ms;
        let bytes = match (&pkt.text, &pkt.hex, pkt.generate) {
            (Some(s), None, None) => s.as_bytes().to_vec(),
            (None, Some(v), None) => unhex(v)?,
            (None, None, Some(n)) if n <= MAX => (0..n).map(|i| i as u8).collect(),
            _ => return Err(BAD),
        };
        if crate::server::client::credentials_in(&String::from_utf8_lossy(&bytes)) {
            return Err(DENY);
        }
        if let Some(v) = &pkt.expect_hex {
            unhex(v)?;
        }
        p.fields(&bytes)?;
        frames.push(p.pack(&bytes)?)
    }
    let mut client = Client::connect(&e).await?;
    let start = tokio::time::Instant::now();
    let mut sent = vec![];
    for (pkt, frame) in packets.iter().zip(frames) {
        tokio::time::sleep_until(start + Duration::from_millis(pkt.at_ms)).await;
        if !e.log.live() {
            return Err(OFF);
        }
        client.send(&frame).await?;
        sent.push(start.elapsed().as_millis() as u64);
    }
    let mut passed = true;
    let mut results = vec![];
    for pkt in packets {
        let bytes = timeout(p.idle().min(Duration::from_secs(1)), client.read(p))
            .await
            .map_err(|_| WAIT)??;
        let fields = p.fields(&bytes)?;
        let encoded = hex(&bytes);
        let ok = pkt
            .expect_hex
            .is_none_or(|v| encoded.eq_ignore_ascii_case(&v))
            && pkt
                .expect_fields
                .iter()
                .all(|(k, v)| fields.get(k) == Some(v));
        passed &= ok;
        results.push(json!({"ms":start.elapsed().as_millis() as u64,"hex":encoded,"fields":fields,"passed":ok}))
    }
    Ok(json!({"passed":passed,"sent_ms":sent,"packets":results}))
}
