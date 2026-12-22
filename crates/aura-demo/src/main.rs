//! Aura demo site server — "The Garden".
//!
//! A tiny, dependency-light HTTP/1.1 server that hosts the AuraUI example
//! site in `site/` as `application/aui` documents and exposes a couple of
//! JSON endpoints for the async-fetch demo. It binds to localhost by default
//! and only serves files beneath the site directory.
//!
//! Usage: aura-demo [--host 127.0.0.1] [--port 8787] [--dir site]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const AUI_MIME: &str = "application/aui; charset=utf-8";

struct Request {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn new(status: u16) -> Self {
        Response {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }
    fn header(mut self, k: &str, v: impl Into<String>) -> Self {
        self.headers.push((k.to_string(), v.into()));
        self
    }
    fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }
    fn json(self, body: impl Into<Vec<u8>>) -> Self {
        self.header("Content-Type", "application/json; charset=utf-8")
            .body(body)
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Status",
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return None;
                }
                let hi = (bytes[i + 1] as char).to_digit(16)?;
                let lo = (bytes[i + 2] as char).to_digit(16)?;
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// Map a URL path to a safe relative file path under the site root.
fn safe_rel_path(raw_path: &str) -> Option<String> {
    let decoded = percent_decode(raw_path)?;
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for seg in decoded.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return None;
        }
        if seg.contains(':') {
            return None;
        }
        parts.push(seg.to_string());
    }
    if parts.is_empty() {
        Some("index.aui".into())
    } else {
        Some(parts.join("/"))
    }
}

fn mime_for(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("aui") => Some(AUI_MIME),
        Some("png") => Some("image/png"),
        Some("jpg") | Some("jpeg") => Some("image/jpeg"),
        Some("webp") => Some("image/webp"),
        Some("gif") => Some("image/gif"),
        Some("json") => Some("application/json; charset=utf-8"),
        Some("txt") => Some("text/plain; charset=utf-8"),
        _ => None,
    }
}

fn resolve_file(root: &Path, rel: &str) -> Option<PathBuf> {
    let root = fs::canonicalize(root).ok()?;
    let mut candidates = vec![root.join(rel)];
    if !rel.contains('.') || Path::new(rel).extension().is_none() {
        candidates.push(root.join(format!("{rel}.aui")));
    }
    for cand in candidates {
        let Ok(canon) = fs::canonicalize(&cand) else {
            continue;
        };
        if !canon.starts_with(&root) {
            continue;
        }
        if let Ok(meta) = fs::metadata(&canon) {
            if meta.is_file() && meta.len() <= MAX_FILE_BYTES {
                return Some(canon);
            }
        }
    }
    None
}

struct App {
    root: PathBuf,
}

impl App {
    fn handle(&self, req: &Request) -> Response {
        let path_only = req.target.split(['?', '#']).next().unwrap_or("/");
        if !path_only.starts_with('/') {
            return self.text_error(400, "Bad request target");
        }
        // API endpoints.
        match (req.method.as_str(), path_only) {
            ("GET", "/api/health") => {
                return Response::new(200).json(b"{\"ok\":true,\"service\":\"aura-demo\"}".to_vec())
            }
            ("GET", "/api/plants.json") => {
                let Some(file) = resolve_file(&self.root, "data/plants.json") else {
                    return self.text_error(404, "plants data missing");
                };
                return match fs::read(&file) {
                    Ok(data) => Response::new(200).json(data),
                    Err(_) => self.text_error(500, "cannot read plants data"),
                };
            }
            ("POST", "/api/echo") => {
                let parsed: serde_json::Value =
                    serde_json::from_slice(&req.body).unwrap_or_else(|_| {
                        serde_json::Value::String(String::from_utf8_lossy(&req.body).into_owned())
                    });
                let out = serde_json::json!({
                    "method": "POST",
                    "length": req.body.len(),
                    "json": parsed,
                });
                return Response::new(200).json(out.to_string().into_bytes());
            }
            (_, "/api/health" | "/api/plants.json" | "/api/echo") => {
                return Response::new(405)
                    .header("Allow", "GET, POST")
                    .json(b"{\"error\":\"method not allowed\"}".to_vec())
            }
            _ => {}
        }
        if req.method != "GET" && req.method != "HEAD" {
            return self.text_error(405, "method not allowed");
        }
        let Some(rel) = safe_rel_path(path_only) else {
            return self.text_error(400, "invalid path");
        };
        if let Some(file) = resolve_file(&self.root, &rel) {
            let Some(mime) = mime_for(&file) else {
                return self.not_found_aui(req);
            };
            return match fs::read(&file) {
                Ok(data) => Response::new(200)
                    .header("Content-Type", mime)
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Cache-Control", "no-store")
                    .body(data),
                Err(_) => self.text_error(500, "cannot read file"),
            };
        }
        if path_only.starts_with("/api/") {
            return Response::new(404).json(b"{\"error\":\"not found\"}".to_vec());
        }
        self.not_found_aui(req)
    }

    fn not_found_aui(&self, _req: &Request) -> Response {
        if let Some(file) = resolve_file(&self.root, "404.aui") {
            if let Ok(data) = fs::read(file) {
                return Response::new(404)
                    .header("Content-Type", AUI_MIME)
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Cache-Control", "no-store")
                    .body(data);
            }
        }
        self.text_error(404, "not found")
    }

    fn text_error(&self, status: u16, message: &str) -> Response {
        Response::new(status)
            .header("Content-Type", "text/plain; charset=utf-8")
            .header("X-Content-Type-Options", "nosniff")
            .body(format!("{status}: {message}\n").into_bytes())
    }
}

fn read_request(stream: &mut TcpStream) -> Result<Request, Response> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    let mut tmp = [0u8; 2048];
    let header_end;
    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos;
            break;
        }
        if buf.len() > MAX_HEADER_BYTES {
            return Err(Response::new(431).body(b"request headers too large\n".to_vec()));
        }
        let n = stream.read(&mut tmp).map_err(|_| Response::new(400))?;
        if n == 0 {
            return Err(Response::new(400));
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let version = parts.next().unwrap_or("");
    if method.is_empty() || target.is_empty() || !version.starts_with("HTTP/") {
        return Err(Response::new(400).body(b"bad request line\n".to_vec()));
    }
    if target.len() > 4096 {
        return Err(Response::new(414).body(b"target too long\n".to_vec()));
    }
    let mut headers = Vec::new();
    let mut content_length: usize = 0;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            return Err(Response::new(400).body(b"malformed header\n".to_vec()));
        };
        let key = k.trim().to_ascii_lowercase();
        let value = v.trim().to_string();
        if key == "content-length" {
            content_length = value.parse::<usize>().map_err(|_| Response::new(400))?;
        }
        if key == "transfer-encoding" {
            return Err(Response::new(400).body(b"transfer-encoding is not supported\n".to_vec()));
        }
        headers.push((key, value));
    }
    if content_length > MAX_BODY_BYTES {
        return Err(Response::new(413).body(b"request body too large\n".to_vec()));
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let want = (content_length - body.len()).min(tmp.len());
        let n = stream
            .read(&mut tmp[..want])
            .map_err(|_| Response::new(400))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_length);
    Ok(Request {
        method,
        target,
        headers,
        body,
    })
}

fn write_response(stream: &mut TcpStream, resp: &Response, head_only: bool) -> std::io::Result<()> {
    let mut out = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        resp.status,
        reason(resp.status),
        resp.body.len()
    );
    for (k, v) in &resp.headers {
        let k = k.replace(['\r', '\n'], "");
        let v = v.replace(['\r', '\n'], "");
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    stream.write_all(out.as_bytes())?;
    if !head_only {
        stream.write_all(&resp.body)?;
    }
    stream.flush()
}

fn handle_conn(mut stream: TcpStream, app: Arc<App>) {
    let req = match read_request(&mut stream) {
        Ok(r) => r,
        Err(resp) => {
            let _ = write_response(&mut stream, &resp, false);
            return;
        }
    };
    let head_only = req.method == "HEAD";
    let resp = app.handle(&req);
    println!("{} {} -> {}", req.method, req.target, resp.status);
    let _ = write_response(&mut stream, &resp, head_only);
    let _ = req.headers.len();
}

fn find_site_dir(explicit: Option<&str>) -> Result<PathBuf, String> {
    if let Some(dir) = explicit {
        return Ok(PathBuf::from(dir));
    }
    if let Ok(dir) = std::env::var("AURA_SITE_DIR") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir));
        }
    }
    let cwd_site = PathBuf::from("site");
    if cwd_site.join("index.aui").is_file() {
        return Ok(cwd_site);
    }
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("site");
    if bundled.join("index.aui").is_file() {
        return Ok(bundled);
    }
    Err("could not find the site directory (use --dir <path>; it must contain index.aui)".into())
}

fn main() {
    let mut host = "127.0.0.1".to_string();
    let mut port: u16 = 8787;
    let mut dir: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "aura-demo — serve The Garden AuraUI demo site\n\nUSAGE:\n    aura-demo [OPTIONS]\n\nOPTIONS:\n    --host ADDR    Bind address (default 127.0.0.1)\n    --port PORT    Port (default 8787)\n    --dir PATH     Site directory (default: ./site or bundled site/)\n    -h, --help     Show this help\n    -V, --version  Show version"
                );
                return;
            }
            "-V" | "--version" => {
                println!("aura-demo {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--host" => {
                host = args.next().unwrap_or_default();
            }
            "--port" => match args.next().and_then(|p| p.parse::<u16>().ok()) {
                Some(p) => port = p,
                None => {
                    eprintln!("aura-demo: invalid --port value");
                    std::process::exit(2);
                }
            },
            "--dir" => dir = args.next(),
            other => {
                eprintln!("aura-demo: unknown argument '{other}' (try --help)");
                std::process::exit(2);
            }
        }
    }
    let root = match find_site_dir(dir.as_deref()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("aura-demo: {e}");
            std::process::exit(1);
        }
    };
    let root = match fs::canonicalize(&root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "aura-demo: cannot open site directory {}: {e}",
                root.display()
            );
            std::process::exit(1);
        }
    };
    if !root.join("index.aui").is_file() {
        eprintln!("aura-demo: {} does not contain index.aui", root.display());
        std::process::exit(1);
    }
    let addr = format!("{host}:{port}");
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("aura-demo: cannot bind {addr}: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "The Garden is growing at http://{addr}/  (serving {})",
        root.display()
    );
    println!("Open it in Aura: aura http://{addr}/  — Ctrl+C to stop.");
    let app = Arc::new(App { root });
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let app = app.clone();
                std::thread::spawn(move || handle_conn(stream, app));
            }
            Err(e) => eprintln!("aura-demo: accept failed: {e}"),
        }
    }
}
