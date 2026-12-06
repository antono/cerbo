//! An in-process git smart-HTTP server for tests: plain HTTP/1.1 on
//! 127.0.0.1, one connection per request, each answered by the `git
//! http-backend` CGI program over the bare repositories in one folder. It can
//! demand HTTP basic auth, as a forge does for a private repository. No
//! network beyond the loopback interface.

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct State {
    /// When set, every request needs exactly this `Authorization` value.
    pub require_auth: Option<String>,
    /// An `Authorization` value that may read but not push: a push with it
    /// gets 403 Forbidden, as a forge answers a token without write access.
    pub read_only: Option<String>,
    /// When set, every request is answered with a 302 redirect to the same
    /// path under this base URL (another server).
    pub redirect_to: Option<String>,
    /// Every `Authorization` header received.
    pub auth_headers: Vec<String>,
    /// One line per request: `<status> <METHOD> <path>`.
    pub log: Vec<String>,
}

pub struct MockGitHttp {
    /// `http://127.0.0.1:<port>`; a repository `<name>.git` in the root is
    /// at `<base>/<name>.git`.
    pub base: String,
    pub state: Arc<Mutex<State>>,
}

/// The `Authorization` value of basic auth for `user` and `password`.
pub fn basic(user: &str, password: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = format!("{user}:{password}").into_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    format!("Basic {out}")
}

impl MockGitHttp {
    /// Serve the bare repositories in `root`.
    pub fn start(root: &Path) -> MockGitHttp {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let state = shared.clone();
                let root = root.clone();
                std::thread::spawn(move || {
                    let _ = handle(stream, &state, &root);
                });
            }
        });
        MockGitHttp { base, state }
    }

    pub fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().unwrap())
    }

    pub fn url(&self, repo: &str) -> String {
        format!("{}/{repo}", self.base)
    }
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_request(stream: &TcpStream) -> std::io::Result<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h)?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let mut body = Vec::new();
    if let Some(len) = headers.get("content-length") {
        body.resize(len.parse().unwrap_or(0), 0);
        reader.read_exact(&mut body)?;
    } else if headers.get("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        loop {
            let mut size = String::new();
            reader.read_line(&mut size)?;
            let n = usize::from_str_radix(size.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
            let mut chunk = vec![0; n + 2];
            reader.read_exact(&mut chunk)?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
        }
    }
    Ok(Request { method, path, headers, body })
}

fn respond(mut stream: &TcpStream, status: &str, headers: &[(String, String)], body: &[u8]) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn handle(stream: TcpStream, state: &Mutex<State>, root: &PathBuf) -> std::io::Result<()> {
    let req = read_request(&stream)?;
    {
        let mut s = state.lock().unwrap();
        if let Some(auth) = req.headers.get("authorization") {
            s.auth_headers.push(auth.clone());
        }
        if let Some(base) = s.redirect_to.clone() {
            s.log.push(format!("302 {} {}", req.method, req.path));
            let headers = vec![("Location".to_string(), format!("{base}{}", req.path))];
            drop(s);
            return respond(&stream, "302 Found", &headers, b"moved");
        }
        let given = req.headers.get("authorization");
        let read_only = s.read_only.is_some() && given == s.read_only.as_ref();
        if read_only && req.path.contains("git-receive-pack") {
            s.log.push(format!("403 {} {}", req.method, req.path));
            drop(s);
            return respond(&stream, "403 Forbidden", &[], b"write access to the repository is needed");
        }
        if let Some(want) = &s.require_auth
            && given != Some(want)
            && !read_only
        {
            s.log.push(format!("401 {} {}", req.method, req.path));
            drop(s);
            let headers = vec![("WWW-Authenticate".to_string(), "Basic realm=\"mock forge\"".to_string())];
            return respond(&stream, "401 Unauthorized", &headers, b"authentication required");
        }
    }
    let (path_info, query) = req.path.split_once('?').unwrap_or((req.path.as_str(), ""));
    let mut cmd = Command::new("git");
    cmd.arg("http-backend")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("PATH_INFO", path_info)
        .env("QUERY_STRING", query)
        .env("REQUEST_METHOD", &req.method)
        .env("REMOTE_USER", "tester")
        .env("REMOTE_ADDR", "127.0.0.1")
        .env("CONTENT_LENGTH", req.body.len().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(ct) = req.headers.get("content-type") {
        cmd.env("CONTENT_TYPE", ct);
    }
    if let Some(enc) = req.headers.get("content-encoding") {
        cmd.env("HTTP_CONTENT_ENCODING", enc);
    }
    if let Some(proto) = req.headers.get("git-protocol") {
        cmd.env("GIT_PROTOCOL", proto);
    }
    let mut child = cmd.spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    let body = req.body.clone();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&body);
    });
    let output = child.wait_with_output()?;
    let _ = writer.join();
    let out = output.stdout;
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, 4))
        .or_else(|| out.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2)));
    let (head, body) = match split {
        Some((i, n)) => (String::from_utf8_lossy(&out[..i]).into_owned(), out[i + n..].to_vec()),
        None => (String::new(), out.clone()),
    };
    let mut status = "200 OK".to_string();
    let mut headers = Vec::new();
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("status") {
                status = v.trim().to_string();
            } else {
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    state.lock().unwrap().log.push(format!("{} {} {}", status.split(' ').next().unwrap_or(""), req.method, req.path));
    respond(&stream, &status, &headers, &body)
}
