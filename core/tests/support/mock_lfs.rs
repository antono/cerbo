//! An in-process Git LFS server for tests (batch API, basic transfer, verify).
//! Plain HTTP/1.1 on 127.0.0.1, one connection per request. Objects live in
//! memory. No network beyond the loopback interface.

#![allow(dead_code)]

use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct State {
    /// Stored objects by oid.
    pub objects: HashMap<String, Vec<u8>>,
    /// One line per request: `<METHOD> <path>` (batch: `POST batch <operation>`).
    pub log: Vec<String>,
    /// Every `Authorization` header received.
    pub auth_headers: Vec<String>,
    /// Answer 404 to every request: a server without LFS.
    pub no_lfs: bool,
    /// Uploads of these oids fail with HTTP 500.
    pub fail_uploads: HashSet<String>,
    /// When set, the batch API wants exactly this `Authorization` value.
    pub require_auth: Option<String>,
    /// Batch responses leave these oids out, as a faulty server might.
    pub omit_objects: HashSet<String>,
    /// Runs before an object download is answered (once per download).
    pub on_download: Option<Box<dyn FnMut() + Send>>,
}

pub struct MockLfs {
    /// The LFS endpoint (`…/info/lfs`), for `lfs.url`.
    pub url: String,
    pub state: Arc<Mutex<State>>,
}

impl MockLfs {
    pub fn start() -> MockLfs {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let base_for_thread = base.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let state = shared.clone();
                let base = base_for_thread.clone();
                std::thread::spawn(move || {
                    let _ = handle(stream, &state, &base);
                });
            }
        });
        MockLfs { url: format!("{base}/vault.git/info/lfs"), state }
    }

    pub fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().unwrap())
    }

    pub fn object(&self, oid: &str) -> Option<Vec<u8>> {
        self.with(|s| s.objects.get(oid).cloned())
    }

    pub fn put_object(&self, bytes: &[u8]) -> String {
        let oid = format!("{:x}", Sha256::digest(bytes));
        self.with(|s| s.objects.insert(oid.clone(), bytes.to_vec()));
        oid
    }

    pub fn log(&self) -> Vec<String> {
        self.with(|s| s.log.clone())
    }
}

/// A URL on 127.0.0.1 where nothing listens: an unreachable LFS server.
pub fn unreachable_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}/vault.git/info/lfs")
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

fn respond(mut stream: &TcpStream, status: u16, content_type: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

const LFS_JSON: &str = "application/vnd.git-lfs+json";

fn handle(stream: TcpStream, state: &Mutex<State>, base: &str) -> std::io::Result<()> {
    let req = read_request(&stream)?;
    let mut s = state.lock().unwrap();
    if let Some(auth) = req.headers.get("authorization") {
        s.auth_headers.push(auth.clone());
    }
    if s.no_lfs {
        s.log.push(format!("{} {}", req.method, req.path));
        drop(s);
        return respond(&stream, 404, "text/plain", b"not found");
    }
    if req.method == "POST" && req.path.ends_with("/objects/batch") {
        if let Some(want) = &s.require_auth
            && req.headers.get("authorization") != Some(want)
        {
            s.log.push("POST batch unauthorized".to_string());
            drop(s);
            return respond(&stream, 401, LFS_JSON, br#"{"message":"credentials needed"}"#);
        }
        let request: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
        let operation = request["operation"].as_str().unwrap_or_default().to_string();
        s.log.push(format!("POST batch {operation}"));
        let mut objects = Vec::new();
        for o in request["objects"].as_array().cloned().unwrap_or_default() {
            let oid = o["oid"].as_str().unwrap_or_default().to_string();
            let size = o["size"].as_u64().unwrap_or(0);
            if s.omit_objects.contains(&oid) {
                continue;
            }
            let have = s.objects.contains_key(&oid);
            let href = format!("{base}/objects/{oid}");
            let object = match (operation.as_str(), have) {
                ("upload", true) => serde_json::json!({ "oid": oid, "size": size }),
                ("upload", false) => serde_json::json!({
                    "oid": oid, "size": size,
                    "actions": {
                        "upload": { "href": href, "header": { "X-Mock": "upload" } },
                        "verify": { "href": format!("{base}/verify") }
                    }
                }),
                (_, true) => serde_json::json!({
                    "oid": oid, "size": size,
                    "actions": { "download": { "href": href, "header": { "X-Mock": "download" } } }
                }),
                (_, false) => serde_json::json!({
                    "oid": oid, "size": size,
                    "error": { "code": 404, "message": "Object does not exist" }
                }),
            };
            objects.push(object);
        }
        let body = serde_json::json!({ "transfer": "basic", "objects": objects, "hash_algo": "sha256" });
        drop(s);
        return respond(&stream, 200, LFS_JSON, body.to_string().as_bytes());
    }
    if let Some(oid) = req.path.strip_prefix("/objects/") {
        let oid = oid.to_string();
        s.log.push(format!("{} {oid}", req.method));
        if req.method == "PUT" {
            if s.fail_uploads.contains(&oid) {
                drop(s);
                return respond(&stream, 500, "text/plain", b"storage failed");
            }
            if format!("{:x}", Sha256::digest(&req.body)) != oid {
                drop(s);
                return respond(&stream, 422, "text/plain", b"hash mismatch");
            }
            s.objects.insert(oid, req.body);
            drop(s);
            return respond(&stream, 200, "text/plain", b"");
        }
        let bytes = s.objects.get(&oid).cloned();
        let hook = s.on_download.take();
        drop(s);
        if let Some(mut hook) = hook {
            hook();
            state.lock().unwrap().on_download = Some(hook);
        }
        return match bytes {
            Some(bytes) => respond(&stream, 200, "application/octet-stream", &bytes),
            None => respond(&stream, 404, "text/plain", b"not found"),
        };
    }
    if req.path == "/verify" {
        let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
        let have = s.objects.contains_key(v["oid"].as_str().unwrap_or_default());
        s.log.push("POST verify".to_string());
        drop(s);
        return respond(&stream, if have { 200 } else { 404 }, LFS_JSON, b"{}");
    }
    // git-lfs asks for locks before a push; this server has none.
    s.log.push(format!("{} {}", req.method, req.path));
    drop(s);
    respond(&stream, 404, LFS_JSON, br#"{"message":"not found"}"#)
}
