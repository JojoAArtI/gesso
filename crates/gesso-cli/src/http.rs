//! Just enough HTTP for a preview on your own PC: one thread and one request per connection.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub host: String,
    pub body: Vec<u8>,
    stream: TcpStream,
}

impl Request {
    /// None when the browser opened a connection and didn't use it, or sent nonsense.
    pub fn read(stream: TcpStream) -> Option<Self> {
        stream.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
        let mut reader = BufReader::new(stream.try_clone().ok()?.take(1024 * 1024));
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let mut words = line.split_whitespace();
        let (method, url) = (words.next()?.to_string(), words.next()?.to_string());
        let (mut host, mut length) = (String::new(), 0usize);
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let Some((name, value)) = line.trim_end().split_once(':') else { break };
            match name.to_ascii_lowercase().as_str() {
                "host" => host = value.trim().into(),
                "content-length" => length = value.trim().parse().ok()?,
                _ => {}
            }
        }
        let mut body = Vec::new();
        reader.take(length as u64).read_to_end(&mut body).ok()?;
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        Some(Self { method, path: path.into(), query: query.into(), host, body, stream })
    }

    pub fn reply(mut self, status: &str, headers: &[(&str, &str)], body: &[u8]) {
        let mut head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n",
            body.len()
        );
        for (name, value) in headers {
            head += &format!("{name}: {value}\r\n");
        }
        head += "\r\n";
        // The browser may have moved on. Nobody left to tell.
        let _ = self.stream.write_all(head.as_bytes()).and_then(|()| self.stream.write_all(body));
    }

    /// Keep the connection open and send events down it.
    pub fn into_events(mut self) -> std::io::Result<TcpStream> {
        self.stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n:\n\n",
        )?;
        Ok(self.stream)
    }
}
