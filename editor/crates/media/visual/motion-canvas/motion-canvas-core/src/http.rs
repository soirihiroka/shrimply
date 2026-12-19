use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_JSON_BODY_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const MAX_FRAME_BYTES: usize = 1024 * 1024 * 1024;

pub(crate) struct HttpRequest {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl HttpRequest {
    pub(crate) fn query_param(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) struct LoopbackServer {
    listener: TcpListener,
    addr: SocketAddr,
    token: String,
    streams: Vec<TcpStream>,
}

impl LoopbackServer {
    pub(crate) fn bind() -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|error| format!("bind Motion Canvas loopback server: {error}"))?;
        let addr = listener
            .local_addr()
            .map_err(|error| format!("inspect Motion Canvas loopback address: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("configure Motion Canvas loopback listener: {error}"))?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        Ok(Self {
            listener,
            addr,
            token,
            streams: Vec::new(),
        })
    }

    pub(crate) fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }

    pub(crate) fn token(&self) -> &str {
        &self.token
    }

    /// Wait for the next authorized HTTP request, handling CORS preflights and multiple sockets.
    pub(crate) fn next_request(
        &mut self,
        timeout: Duration,
        mut on_wait: impl FnMut() -> Result<(), String>,
    ) -> Result<(HttpRequest, Responder), String> {
        let started = Instant::now();
        loop {
            loop {
                match self.listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nodelay(true);
                        stream.set_nonblocking(true).map_err(|error| {
                            format!("configure Motion Canvas client socket: {error}")
                        })?;
                        self.streams.push(stream);
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                    Err(error) => {
                        return Err(format!("accept Motion Canvas browser connection: {error}"));
                    }
                }
            }

            let mut index = 0;
            while index < self.streams.len() {
                let mut peek = [0_u8; 1];
                match self.streams[index].peek(&mut peek) {
                    Ok(0) => {
                        self.streams.swap_remove(index);
                    }
                    Ok(_) => {
                        let stream = self.streams.swap_remove(index);
                        stream
                            .set_nonblocking(false)
                            .and_then(|()| stream.set_read_timeout(Some(Duration::from_millis(50))))
                            .and_then(|()| stream.set_write_timeout(Some(timeout)))
                            .map_err(|error| {
                                format!("configure Motion Canvas client socket: {error}")
                            })?;
                        match read_http_request(
                            stream,
                            &self.token,
                            started,
                            timeout,
                            &mut on_wait,
                        )? {
                            ReadOutcome::Request(req, resp) => return Ok((req, resp)),
                            ReadOutcome::Preflight(stream) => self.recycle(Some(stream)),
                            ReadOutcome::Closed => {}
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        index += 1;
                    }
                    Err(_) => {
                        self.streams.swap_remove(index);
                    }
                }
            }

            on_wait()?;
            if started.elapsed() >= timeout {
                return Err("Motion Canvas browser did not respond before timeout".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub(crate) fn recycle(&mut self, stream: Option<TcpStream>) {
        if let Some(stream) = stream
            && stream.set_nonblocking(true).is_ok()
        {
            self.streams.push(stream);
        }
    }
}

pub(crate) struct Responder {
    stream: TcpStream,
    keep_alive: bool,
}

impl Responder {
    pub(crate) fn send_json(self, status: &str, body: &[u8]) -> Result<Option<TcpStream>, String> {
        self.send(status, "application/json; charset=utf-8", body)
    }

    pub(crate) fn send_html(self, status: &str, html: &str) -> Result<Option<TcpStream>, String> {
        self.send(status, "text/html; charset=utf-8", html.as_bytes())
    }

    pub(crate) fn send_empty(self, status: &str) -> Result<Option<TcpStream>, String> {
        self.send(status, "text/plain; charset=utf-8", b"")
    }

    fn send(
        mut self,
        status: &str,
        content_type: &str,
        body: &[u8],
    ) -> Result<Option<TcpStream>, String> {
        let connection = if self.keep_alive {
            "keep-alive"
        } else {
            "close"
        };
        let header = format!(
            "HTTP/1.1 {status}\r\n\
             Content-Type: {content_type}\r\n\
             Content-Length: {}\r\n\
             Access-Control-Allow-Origin: *\r\n\
             Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
             Access-Control-Allow-Headers: Content-Type\r\n\
             Access-Control-Allow-Private-Network: true\r\n\
             Cache-Control: no-store\r\n\
             Connection: {connection}\r\n\r\n",
            body.len()
        );
        self.stream
            .write_all(header.as_bytes())
            .and_then(|()| self.stream.write_all(body))
            .and_then(|()| self.stream.flush())
            .map_err(|error| format!("write Motion Canvas HTTP response: {error}"))?;
        Ok(self.keep_alive.then_some(self.stream))
    }
}

enum ReadOutcome {
    Request(HttpRequest, Responder),
    Preflight(TcpStream),
    Closed,
}

fn read_http_request(
    stream: TcpStream,
    expected_token: &str,
    started: Instant,
    timeout: Duration,
    on_wait: &mut impl FnMut() -> Result<(), String>,
) -> Result<ReadOutcome, String> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    loop {
        if started.elapsed() >= timeout {
            return Err("Motion Canvas browser did not respond before timeout".into());
        }
        match reader.read_line(&mut request_line) {
            Ok(0) => return Ok(ReadOutcome::Closed),
            Ok(_) => break,
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                on_wait()?;
            }
            Err(_) => return Ok(ReadOutcome::Closed),
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default();
    let mut content_length = 0usize;
    let mut keep_alive = true;
    let mut chunked = false;
    let mut header_bytes = request_line.len();
    loop {
        let mut line = String::new();
        let read = loop {
            if started.elapsed() >= timeout {
                return Err("Motion Canvas browser header timed out".into());
            }
            match reader.read_line(&mut line) {
                Ok(n) => break n,
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    on_wait()?;
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::ConnectionReset
                            | ErrorKind::ConnectionAborted
                            | ErrorKind::BrokenPipe
                    ) =>
                {
                    return Ok(ReadOutcome::Closed);
                }
                Err(error) => {
                    return Err(format!("read Motion Canvas HTTP header: {error}"));
                }
            }
        };
        if read == 0 {
            return Ok(ReadOutcome::Closed);
        }
        header_bytes += read;
        if header_bytes > MAX_HEADER_BYTES {
            return Err("Motion Canvas HTTP headers exceeded maximum size".into());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value
                    .parse::<usize>()
                    .map_err(|_| "invalid Motion Canvas HTTP Content-Length".to_string())?;
            } else if name.eq_ignore_ascii_case("connection")
                && value
                    .split(',')
                    .any(|token| token.trim().eq_ignore_ascii_case("close"))
            {
                keep_alive = false;
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
    }

    let (path, raw_query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q),
        None => (target.to_string(), ""),
    };
    let query = raw_query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(pair), String::new()),
        })
        .collect::<Vec<_>>();

    // Authorize and handle preflight/unsupported transfer encodings before allocating body memory.
    if chunked {
        let resp = Responder {
            stream: reader.into_inner(),
            keep_alive: false,
        };
        let _ = resp.send_empty("411 Length Required");
        return Ok(ReadOutcome::Closed);
    }
    if method == "OPTIONS" && content_length == 0 {
        let resp = Responder {
            stream: reader.into_inner(),
            keep_alive,
        };
        return match resp.send_empty("204 No Content")? {
            Some(stream) => Ok(ReadOutcome::Preflight(stream)),
            None => Ok(ReadOutcome::Closed),
        };
    }
    let token_ok = query
        .iter()
        .any(|(k, v)| k == "token" && v == expected_token);
    if !token_ok {
        let resp = Responder {
            stream: reader.into_inner(),
            keep_alive: false,
        };
        let _ = resp.send_empty("403 Forbidden");
        return Ok(ReadOutcome::Closed);
    }

    let max_body = if path == "/frame" {
        MAX_FRAME_BYTES
    } else {
        MAX_JSON_BODY_BYTES
    };
    if content_length > max_body {
        let resp = Responder {
            stream: reader.into_inner(),
            keep_alive: false,
        };
        let _ = resp.send_empty("413 Payload Too Large");
        return Err("Motion Canvas HTTP request body exceeded maximum size".into());
    }
    let mut body = vec![0_u8; content_length];
    let mut offset = 0;
    while offset < content_length {
        if started.elapsed() >= timeout {
            return Err("Motion Canvas browser body timed out".into());
        }
        match reader.read(&mut body[offset..]) {
            Ok(0) => return Err("Motion Canvas browser disconnected mid-body".into()),
            Ok(n) => offset += n,
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                on_wait()?;
            }
            Err(error) => return Err(format!("read Motion Canvas HTTP body: {error}")),
        }
    }
    Ok(ReadOutcome::Request(
        HttpRequest {
            method,
            path,
            query,
            body,
        },
        Responder {
            stream: reader.into_inner(),
            keep_alive,
        },
    ))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
