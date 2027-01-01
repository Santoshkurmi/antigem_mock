//! A gRPC message can cross DATA frame boundaries or share one with its peers.
use super::*;
use h2::{RecvStream, SendStream};
use std::future::poll_fn;

pub(super) type Rpc<T> = std::result::Result<T, u8>;
#[derive(Default)]
pub(super) struct Reader {
    tail: Vec<u8>,
    pub count: usize,
}
impl Reader {
    pub async fn next(&mut self, rx: &mut RecvStream, p: &Profile) -> Rpc<Option<Bytes>> {
        loop {
            if self.tail.len() >= 5 {
                let size = u32::from_be_bytes(self.tail[1..5].try_into().unwrap()) as usize;
                match self.tail[0] {
                    0 => {}
                    1 => return Err(12),
                    _ => return Err(3),
                }
                if size > LIMIT_BYTES || self.count >= 32 {
                    return Err(8);
                }
                if self.tail.len() >= size + 5 {
                    let data = Bytes::copy_from_slice(&self.tail[5..size + 5]);
                    self.tail.drain(..size + 5);
                    p.decode(&data).map_err(|_| 3)?;
                    self.count += 1;
                    return Ok(Some(data));
                }
            }
            let Some(part) = rx.data().await else {
                return if self.tail.is_empty() {
                    Ok(None)
                } else {
                    Err(3)
                };
            };
            let chunk = part.map_err(|_| 1)?;
            if chunk.len() + self.tail.len() > 3 * LIMIT_BYTES {
                return Err(8);
            }
            self.tail.extend_from_slice(&chunk);
            rx.flow_control()
                .release_capacity(chunk.len())
                .map_err(|_| 1)?;
        }
    }
}
pub(super) async fn send(tx: &mut SendStream<Bytes>, data: &[u8]) -> Rpc<()> {
    if data.len() > LIMIT_BYTES {
        return Err(8);
    }
    let mut buf = vec![0];
    buf.extend_from_slice(&(data.len() as u32).to_be_bytes());
    buf.extend_from_slice(data);
    let mut bytes = Bytes::from(buf);
    while !bytes.is_empty() {
        tx.reserve_capacity(bytes.len());
        let n = poll_fn(|cx| tx.poll_capacity(cx))
            .await
            .ok_or(1)?
            .map_err(|_| 1)?;
        if n == 0 {
            continue;
        }
        let part = bytes.split_to(n.min(bytes.len()));
        tx.send_data(part, false).map_err(|_| 1)?;
    }
    Ok(())
}
pub(super) async fn delay(tx: &mut SendStream<Bytes>, wait: Duration) -> Rpc<()> {
    tokio::select! {
        _=poll_fn(|cx|tx.poll_reset(cx))=> Err(1),
        _=tokio::time::sleep(wait)=>Ok(())
    }
}
