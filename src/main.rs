mod threadpool;

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use threadpool::ThreadPool;

const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_HEADER_LINES: usize = 100;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const STATIC_ROOT: &str = "public";
const KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(5);

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    keep_alive: bool,
}

impl Response {
    fn text(status: &'static str, content_type: &'static str, body: impl Into<String>) -> Response {
        Response {
            status,
            content_type,
            body: body.into().into_bytes(),
            keep_alive: true,
        }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let connection = if self.keep_alive { "keep-alive" } else { "close" };
        let mut bytes = format!(
            "HTTP/1.1 {}\r\nContent-Length: {}\r\nContent-Type: {}\r\nConnection: {}\r\n\r\n",
            self.status,
            self.body.len(),
            self.content_type,
            connection,
        )
        .into_bytes();
        bytes.extend_from_slice(&self.body);
        bytes
    }
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    #[allow(dead_code)]
    body: Vec<u8>,
}

impl Request {
    /// HTTP/1.1 defaults to keep-alive unless the client asks to close.
    fn wants_keep_alive(&self) -> bool {
        match self.headers.get("connection") {
            Some(v) => !v.eq_ignore_ascii_case("close"),
            None => true,
        }
    }
}

enum ReadError {
    ConnectionClosed,
    HeadersTooLarge,
    BodyTooLarge,
    Timeout,
    Io,
}

fn parse_request_line(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    let path = parts.next()?;
    let version = parts.next()?;
    if !version.starts_with("HTTP/1.") {
        return None;
    }
    if parts.next().is_some() {
        return None;
    }
    Some((method, path))
}

fn parse_header_line(line: &str) -> Option<(String, String)> {
    let (name, value) = line.split_once(':')?;
    if name.is_empty() {
        return None;
    }
    Some((name.trim().to_lowercase(), value.trim().to_string()))
}

fn map_timeout(e: std::io::Error) -> ReadError {
    match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => ReadError::Timeout,
        _ => ReadError::Io,
    }
}

fn read_request(reader: &mut BufReader<&TcpStream>) -> Result<Request, ReadError> {
    let mut total_bytes = 0usize;
    let mut line_count = 0usize;

    let mut request_line = String::new();
    loop {
        let n = reader.read_line(&mut request_line).map_err(map_timeout)?;
        if n == 0 {
            return Err(ReadError::ConnectionClosed);
        }
        total_bytes += n;
        // Skip leading blank lines some clients send before the request line.
        if request_line.trim().is_empty() {
            request_line.clear();
            line_count += 1;
            if line_count > MAX_HEADER_LINES || total_bytes > MAX_HEADER_BYTES {
                return Err(ReadError::HeadersTooLarge);
            }
            continue;
        }
        break;
    }

    let (method, path) = parse_request_line(request_line.trim_end())
        .ok_or(ReadError::Io)?;
    let method = method.to_string();
    let path = path.to_string();

    let mut headers = HashMap::new();
    loop {
        line_count += 1;
        if line_count > MAX_HEADER_LINES || total_bytes > MAX_HEADER_BYTES {
            return Err(ReadError::HeadersTooLarge);
        }
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(map_timeout)?;
        if n == 0 {
            return Err(ReadError::ConnectionClosed);
        }
        total_bytes += n;
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = parse_header_line(trimmed) {
            headers.insert(name, value);
        }
    }

    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);

    if content_length > MAX_BODY_BYTES {
        return Err(ReadError::BodyTooLarge);
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).map_err(map_timeout)?;
    }

    Ok(Request { method, path, headers, body })
}

fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Resolves a URL path to a file under STATIC_ROOT, rejecting any
/// path that would escape the static root (e.g. via `..`).
fn resolve_static_path(url_path: &str) -> Option<PathBuf> {
    let relative = url_path.trim_start_matches('/');
    let relative = if relative.is_empty() { "index.html" } else { relative };

    let requested = Path::new(relative);
    if requested
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None; // rejects "..", absolute paths, etc.
    }

    Some(Path::new(STATIC_ROOT).join(requested))
}

fn serve_static(url_path: &str) -> Option<Response> {
    let file_path = resolve_static_path(url_path)?;
    if !file_path.is_file() {
        return None;
    }

    let body = fs::read(&file_path).ok()?;
    let content_type = content_type_for(&file_path);
    Some(Response {
        status: "200 OK",
        content_type,
        body,
        keep_alive: true,
    })
}

fn route(method: &str, path: &str) -> Response {
    match (method, path) {
        ("GET", "/about") => Response::text(
            "200 OK",
            "text/plain",
            "A hand-rolled HTTP/1.1 server built on raw TCP sockets, no HTTP library.",
        ),
        ("GET", _) => serve_static(path).unwrap_or_else(|| {
            Response::text("404 Not Found", "text/plain", format!("No route for {path}"))
        }),
        _ => Response::text(
            "405 Method Not Allowed",
            "text/plain",
            format!("Method {method} not allowed"),
        ),
    }
}

fn handle_connection(stream: TcpStream) {
    if let Err(e) = stream.set_read_timeout(Some(KEEP_ALIVE_TIMEOUT)) {
        eprintln!("failed to set read timeout: {e}");
        return;
    }

    let mut reader = BufReader::new(&stream);

    loop {
        // Errors below leave the connection in an unknown read state (e.g. a
        // body we couldn't fully consume), so those responses force a close.
        let response = match read_request(&mut reader) {
            Ok(request) => {
                println!("--- incoming request ---\n{} {}", request.method, request.path);
                let mut response = route(&request.method, &request.path);
                response.keep_alive = request.wants_keep_alive();
                response
            }
            // Client closed the connection, or the keep-alive timeout elapsed
            // with no new request: nothing to respond to, just stop.
            Err(ReadError::ConnectionClosed) | Err(ReadError::Timeout) => return,
            Err(ReadError::HeadersTooLarge) => Response {
                keep_alive: false,
                ..Response::text("431 Request Header Fields Too Large", "text/plain", "Headers too large")
            },
            Err(ReadError::BodyTooLarge) => Response {
                keep_alive: false,
                ..Response::text("413 Payload Too Large", "text/plain", "Body too large")
            },
            Err(ReadError::Io) => Response {
                keep_alive: false,
                ..Response::text("400 Bad Request", "text/plain", "Malformed request")
            },
        };

        let keep_alive = response.keep_alive;
        if let Err(e) = (&stream).write_all(&response.to_bytes()) {
            eprintln!("failed to write response: {e}");
            return;
        }

        if !keep_alive {
            return;
        }
    }
}

fn main() {
    let listener = TcpListener::bind("127.0.0.1:7878").unwrap();
    println!("Listening on http://127.0.0.1:7878");

    let pool = ThreadPool::new(4);

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => pool.execute(|| handle_connection(stream)),
            Err(e) => eprintln!("failed to accept connection: {e}"),
        }
    }
}
