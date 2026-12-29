//! One small GET to PS5Upload's engine on this computer.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

const PORT: u16 = 19113; // PS5Upload's own; it takes another only when this one is in use
const MAX: u64 = 1 << 20;
const WAIT: Duration = Duration::from_millis(1500);

pub(super) fn get(path: &str) -> Option<serde_json::Value> {
    ask(SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)), path).ok().and_then(|raw| body(&raw))
}

fn ask(to: SocketAddr, path: &str) -> io::Result<Vec<u8>> {
    let mut s = TcpStream::connect_timeout(&to, Duration::from_millis(300))?;
    s.set_read_timeout(Some(WAIT))?;
    s.set_write_timeout(Some(WAIT))?;
    // HTTP/1.0: the answer comes whole and ends with the connection
    s.write_all(format!("GET {path} HTTP/1.0\r\nHost: 127.0.0.1:{PORT}\r\nAccept: application/json\r\n\r\n").as_bytes())?;
    let mut raw = Vec::new();
    s.take(MAX).read_to_end(&mut raw)?;
    Ok(raw)
}

/// The JSON of a 200 answer.
fn body(raw: &[u8]) -> Option<serde_json::Value> {
    let head = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let first = raw.split(|b| *b == b'\r').next()?;
    (first.starts_with(b"HTTP/1.") && first.get(8..12) == Some(b" 200")).then(|| serde_json::from_slice(&raw[head + 4..]).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_200_answer_counts() {
        assert_eq!(body(b"HTTP/1.0 200 OK\r\ncontent-type: application/json\r\n\r\n{\"seq\":1}").unwrap()["seq"], 1);
        assert!(body(b"HTTP/1.1 403 Forbidden\r\n\r\n{\"seq\":1}").is_none());
        assert!(body(b"HTTP/1.1 200 OK\r\n\r\n{\"seq\":").is_none());
        assert!(body(b"SSH-2.0-x\r\n").is_none() && body(b"").is_none());
    }

    #[test]
    fn it_asks_and_reads_to_the_end() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = l.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut b = [0u8; 512];
            let n = c.read(&mut b).unwrap();
            c.write_all(b"HTTP/1.0 200 OK\r\n\r\n").unwrap();
            c.write_all(b"[1,2]").unwrap();
            String::from_utf8_lossy(&b[..n]).into_owned()
        });
        assert_eq!(body(&ask(to, "/api/activity").unwrap()), Some(serde_json::json!([1, 2])));
        assert!(server.join().unwrap().starts_with("GET /api/activity HTTP/1.0\r\n"));
    }
}
