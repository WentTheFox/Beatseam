//! A server's file read bit by bit: one `Range: bytes=N-` request whose body is consumed as it arrives, reopened only
//! on a seek or when the connection drops. Blocking - it is read from the decoding thread.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Mutex;
use std::time::Duration;

use beatseam_core::audio::MediaBytes;

/// A seek this far forward is cheaper to read through than to ask for again.
const SKIP_LIMIT: u64 = 256 * 1024;
const ATTEMPTS: u32 = 3;

struct Body {
    reader: Box<dyn Read + Send>,
    /// Where in the file the next byte of `reader` is.
    at: u64,
}

pub struct RangeReader {
    agent: ureq::Agent,
    url: String,
    headers: Vec<(String, String)>,
    position: u64,
    length: Option<u64>,
    /// Open responses, the most recently used last. Two, because a decoder looks at the end of the file for tags and
    /// then carries on where it was. Only ever reached through `get_mut`; the mutex is what makes the reader `Sync`.
    bodies: Mutex<Vec<Body>>,
}

impl RangeReader {
    pub fn new(agent: ureq::Agent, url: String, headers: Vec<(String, String)>) -> Self {
        Self { agent, url, headers, position: 0, length: None, bodies: Mutex::new(Vec::new()) }
    }

    fn request(&mut self) -> io::Result<Body> {
        let mut builder = self.agent.get(&self.url).header("Range", format!("bytes={}-", self.position));
        for (k, v) in &self.headers {
            builder = builder.header(k, v);
        }
        let builder = builder
            .config()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .build();
        let response = builder.call().map_err(io::Error::other)?;
        let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok());
        let (start, length) = match response.status().as_u16() {
            // "bytes 100-999/1000"
            206 => (self.position, header("content-range").and_then(|v| v.rsplit('/').next()?.parse().ok())),
            200 => (0, header("content-length").and_then(|v| v.parse().ok())),
            status => return Err(io::Error::other(format!("server answered {status}"))),
        };
        self.length = length.or(self.length);
        let mut body = Body { reader: Box::new(response.into_body().into_reader()), at: start };
        // A server that ignores ranges sends the whole file: read up to where we were.
        skip(&mut body, self.position)?;
        Ok(body)
    }

    fn keep(&mut self, body: Body) {
        let bodies = self.bodies.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner);
        bodies.push(body);
        if bodies.len() > 2 {
            bodies.remove(0);
        }
    }

    fn try_read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let position = self.position;
        let bodies = self.bodies.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner);
        let usable = bodies.iter().position(|b| b.at <= position && position - b.at <= SKIP_LIMIT).map(|i| bodies.remove(i));
        let mut body = match usable {
            Some(mut body) => {
                skip(&mut body, position)?;
                body
            }
            None => self.request()?,
        };
        let read = body.reader.read(buf)?;
        if read == 0 && self.length.is_some_and(|length| position < length) {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the connection closed early"));
        }
        body.at += read as u64;
        self.position += read as u64;
        self.keep(body);
        Ok(read)
    }
}

fn skip(body: &mut Body, to: u64) -> io::Result<()> {
    let distance = to.saturating_sub(body.at);
    body.at += io::copy(&mut (&mut body.reader).take(distance), &mut io::sink())?;
    if body.at == to { Ok(()) } else { Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the connection closed early")) }
}

impl Read for RangeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.length.is_some_and(|length| self.position >= length) {
            return Ok(0);
        }
        let mut attempt = 1;
        loop {
            match self.try_read(buf) {
                Ok(read) => return Ok(read),
                // `try_read` has dropped the connection, so the next attempt asks again from here.
                Err(_) if attempt < ATTEMPTS => attempt += 1,
                Err(e) => return Err(e),
            }
        }
    }
}

impl Seek for RangeReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.position.checked_add_signed(by),
            SeekFrom::End(by) => self.length.and_then(|length| length.checked_add_signed(by)),
        };
        self.position = target.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.position)
    }
}

impl MediaBytes for RangeReader {
    fn prepare(&mut self) -> io::Result<()> {
        let body = self.request()?;
        self.keep(body);
        Ok(())
    }

    fn byte_len(&self) -> Option<u64> {
        self.length
    }

    fn reopen(&self) -> Option<Box<dyn MediaBytes>> {
        Some(Box::new(Self::new(self.agent.clone(), self.url.clone(), self.headers.clone())))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    const DATA: &[u8] = b"0123456789abcdefghij";

    /// A server for [`DATA`] that honours `Range: bytes=N-` and hangs up early on the first request.
    fn serve() -> (String, Arc<Mutex<Vec<usize>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap();
                let request = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                let from: usize = request.split("range: bytes=").nth(1).and_then(|r| r.split('-').next()?.parse().ok()).unwrap_or(0);
                let first = log.lock().unwrap().is_empty();
                log.lock().unwrap().push(from);
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\ncontent-range: bytes {from}-{}/{}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    DATA.len() - 1,
                    DATA.len(),
                    DATA.len() - from
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(if first { &DATA[from..from + 5] } else { &DATA[from..] }).unwrap();
            }
        });
        (url, asked)
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder().http_status_as_error(false).build().into()
    }

    #[test]
    fn a_dropped_connection_is_resumed_and_a_seek_back_asks_again() {
        let (url, asked) = serve();
        let mut reader = RangeReader::new(agent(), url, Vec::new());
        reader.prepare().unwrap();
        assert_eq!(reader.byte_len(), Some(DATA.len() as u64));
        let mut all = Vec::new();
        reader.read_to_end(&mut all).unwrap();
        assert_eq!(all, DATA);
        reader.seek(SeekFrom::End(-3)).unwrap();
        let mut tail = Vec::new();
        reader.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, b"hij");
        assert_eq!(*asked.lock().unwrap(), [0, 5, 17]);
    }
}
