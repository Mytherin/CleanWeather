//! Sending requests on a long-lived agent, surviving its pooled sockets going stale.
//!
//! ureq keeps idle connections to reuse. When iOS suspends the app it tears those
//! sockets down, and ureq's check of a pooled socket then fails with "Socket is not
//! connected" (ENOTCONN) instead of discarding it, so the request errors without ever
//! trying a fresh connection. By then the dead socket has left the pool, so sending
//! the request once more connects anew.

/// Send a GET request; once more if it failed on the network rather than with a status.
pub fn call(req: ureq::Request) -> Result<ureq::Response, ureq::Error> {
    match req.clone().call() {
        Err(ureq::Error::Transport(t)) if t.kind() == ureq::ErrorKind::Io => req.call(),
        r => r,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn retries_after_a_dropped_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            // The first connection dies without an answer; the second gets one.
            let (first, _) = listener.accept().unwrap();
            drop(first);
            let (mut second, _) = listener.accept().unwrap();
            let mut buf = [0; 1024];
            let _ = second.read(&mut buf).unwrap();
            second.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").unwrap();
        });
        let agent = ureq::AgentBuilder::new().build();
        let resp = super::call(agent.get(&format!("http://127.0.0.1:{port}/"))).unwrap();
        assert_eq!(resp.into_string().unwrap(), "ok");
        server.join().unwrap();
    }

    #[test]
    fn no_retry_on_an_http_status() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0; 1024];
            let _ = s.read(&mut buf).unwrap();
            s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let agent = ureq::AgentBuilder::new().build();
        let r = super::call(agent.get(&format!("http://127.0.0.1:{port}/")));
        assert!(matches!(r, Err(ureq::Error::Status(404, _))));
        server.join().unwrap();
    }
}
