//! Fixed failure fixtures for an explicitly selected local harness. No
//! configurable targets, model routes, credential store or file reads.
use mock_core::{Diagnostic, Result, faults::Fault};
use std::{
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, UdpSocket},
    time::{Duration, Instant},
};
const BAD: Diagnostic = Diagnostic("invalid_peer_request");
const WAIT: Duration = Duration::from_secs(5);
pub const HELP: &str = "antigem-mock fault-peer KIND --capability isolated-loopback";

fn announce(port: u16, kind: Fault) -> Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "{}",
        serde_json::json!({"kind":kind,"port":port,"host":"127.0.0.1","once":true})
    )
    .and_then(|_| out.flush())
    .map_err(|_| BAD)
}
fn dns() -> Result<()> {
    let server = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| BAD)?;
    server.set_read_timeout(Some(WAIT)).map_err(|_| BAD)?;
    announce(server.local_addr().map_err(|_| BAD)?.port(), Fault::Dns)?;
    let mut data = [0u8; 512];
    let (n, addr) = server.recv_from(&mut data).map_err(|_| BAD)?;
    // The only accepted question is the single IN A fixture for mock.invalid.
    if !addr.ip().is_loopback()
        || n < 2
        || &data[2..n]
            != b"\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x04mock\x07invalid\x00\x00\x01\x00\x01"
    {
        return Err(BAD);
    }
    data[2..4].copy_from_slice(&[0x85, 0x03]);
    server.send_to(&data[..n], addr).map_err(|_| BAD)?;
    Ok(())
}
pub fn run(args: &[String]) -> Result<()> {
    let [name, option, cap] = args else {
        return Err(Diagnostic("harness_capability_required"));
    };
    if option != "--capability" || cap != "isolated-loopback" {
        return Err(Diagnostic("harness_capability_required"));
    }
    let kind: Fault = serde_json::from_value(serde_json::json!(name)).map_err(|_| BAD)?;
    if !kind.peer() {
        return Err(BAD);
    }
    if kind == Fault::Dns {
        return dns();
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| BAD)?;
    listener.set_nonblocking(true).map_err(|_| BAD)?;
    announce(listener.local_addr().map_err(|_| BAD)?.port(), kind)?;
    let deadline = Instant::now() + WAIT;
    let (mut socket, from) = loop {
        match listener.accept() {
            Ok(a) => break a,
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5))
            }
            _ => return Err(BAD),
        }
    };
    drop(listener);
    if !from.ip().is_loopback() {
        return Err(BAD);
    }
    socket.set_nonblocking(false).map_err(|_| BAD)?;
    socket.set_read_timeout(Some(WAIT)).map_err(|_| BAD)?;
    socket.set_write_timeout(Some(WAIT)).map_err(|_| BAD)?;
    let response: &[u8] = if kind == Fault::Tls {
        let mut header = [0; 5];
        socket.read_exact(&mut header).map_err(|_| BAD)?;
        let size = u16::from_be_bytes([header[3], header[4]]) as usize;
        if header[0] != 22 || !(1..=16384).contains(&size) {
            return Err(BAD);
        }
        let mut data = vec![0; size];
        socket.read_exact(&mut data).map_err(|_| BAD)?;
        if data[0] != 1 {
            return Err(BAD);
        }
        b"\x15\x03\x03\x00\x02\x02\x28"
    } else {
        let mut data = Vec::new();
        while !data.ends_with(b"\r\n\r\n") {
            if data.len() >= 4096 || Instant::now() > deadline {
                return Err(BAD);
            }
            let mut piece = [0; 512];
            let count = socket.read(&mut piece).map_err(|_| BAD)?;
            if count == 0 {
                return Err(BAD);
            }
            data.extend_from_slice(&piece[..count]);
        }
        if !data.starts_with(b"GET /fixture HTTP/1.1\r\n") {
            return Err(BAD);
        }
        match kind{
            Fault::Reset=>{
                socket2::SockRef::from(&socket).set_linger(Some(Duration::ZERO)).map_err(|_|BAD)?;
                return Ok(())
            }
            Fault::Truncated=>b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 128\r\nConnection: close\r\n\r\n{\"partial\":",
            Fault::InvalidEncoding=>b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 3\r\nConnection: close\r\n\r\n\"\xff\"",
            _=>return Err(BAD)
        }
    };
    socket.write_all(response).map_err(|_| BAD)
}
