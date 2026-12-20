//! The Git LFS clean step (spec `vault-git-lfs`): an attachment is committed
//! as a pointer (format version 1, SHA-256 oid) and its bytes go to the local
//! LFS store under `lfs/objects/` in the repository's git directory
//! ([`git2::Repository::path`], so a submodule's store is in the outer
//! project's `.git/modules/<name>/`). Which files are attachments is
//! [`crate::layout::is_lfs_path`], the same rule as the `.gitattributes`
//! section Cerbo writes.

use super::GitError;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The first line of every pointer file.
pub const POINTER_VERSION: &str = "version https://git-lfs.github.com/spec/v1";

/// A pointer file is small; anything larger is content.
const MAX_POINTER_SIZE: u64 = 1024;

/// An LFS pointer: the object's SHA-256 (hex) and size in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    pub oid: String,
    pub size: u64,
}

impl Pointer {
    /// The pointer file's text (spec: version, oid, size, in that order).
    pub fn text(&self) -> String {
        format!("{POINTER_VERSION}\noid sha256:{}\nsize {}\n", self.oid, self.size)
    }

    /// Parse a pointer file; `None` when `bytes` is not one.
    pub fn parse(bytes: &[u8]) -> Option<Pointer> {
        if bytes.len() as u64 > MAX_POINTER_SIZE {
            return None;
        }
        let text = std::str::from_utf8(bytes).ok()?;
        let mut lines = text.lines();
        if lines.next()? != POINTER_VERSION {
            return None;
        }
        let (mut oid, mut size) = (None, None);
        for line in lines {
            if let Some(hex) = line.strip_prefix("oid sha256:") {
                if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
                    return None;
                }
                oid = Some(hex.to_string());
            } else if let Some(n) = line.strip_prefix("size ") {
                size = Some(n.parse().ok()?);
            }
        }
        Some(Pointer { oid: oid?, size: size? })
    }
}

/// `<git dir>/lfs/objects/<oid[0..2]>/<oid[2..4]>/<oid>`.
pub fn object_path(git_dir: &Path, oid: &str) -> PathBuf {
    git_dir.join("lfs").join("objects").join(&oid[0..2]).join(&oid[2..4]).join(oid)
}

fn io_err(path: &Path, what: &str, e: std::io::Error) -> GitError {
    GitError::Other(format!("cannot {what} {}: {e}", path.display()))
}

/// The pointer the working-tree file at `file` would be committed as, without
/// storing its bytes: its SHA-256 and size, or the pointer itself when the
/// file is one (an attachment whose bytes were never downloaded). Status uses
/// it to compare an attachment with the pointer in HEAD.
pub fn pointer_of(file: &Path) -> Result<Pointer, GitError> {
    let len = std::fs::metadata(file).map_err(|e| io_err(file, "read", e))?.len();
    if len <= MAX_POINTER_SIZE {
        let bytes = std::fs::read(file).map_err(|e| io_err(file, "read", e))?;
        if let Some(pointer) = Pointer::parse(&bytes) {
            return Ok(pointer);
        }
    }
    let mut input = std::fs::File::open(file).map_err(|e| io_err(file, "read", e))?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = input.read(&mut buf).map_err(|e| io_err(file, "read", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    Ok(Pointer { oid: format!("{:x}", hasher.finalize()), size })
}

/// Clean the working-tree file at `file`: the pointer git should hold for
/// it. Its bytes are copied into the local LFS store of `git_dir` (once per
/// oid). A file that already is a pointer (an attachment whose bytes were
/// never downloaded) is kept as that pointer, so a pointer is never wrapped
/// in another one.
pub fn clean(git_dir: &Path, file: &Path) -> Result<Pointer, GitError> {
    let len = std::fs::metadata(file).map_err(|e| io_err(file, "read", e))?.len();
    if len <= MAX_POINTER_SIZE {
        let bytes = std::fs::read(file).map_err(|e| io_err(file, "read", e))?;
        if let Some(pointer) = Pointer::parse(&bytes) {
            return Ok(pointer);
        }
    }
    let tmp_dir = git_dir.join("lfs").join("tmp");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| io_err(&tmp_dir, "create", e))?;
    let mut tmp = tempfile::NamedTempFile::new_in(&tmp_dir).map_err(|e| io_err(&tmp_dir, "write to", e))?;
    let mut input = std::fs::File::open(file).map_err(|e| io_err(file, "read", e))?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = input.read(&mut buf).map_err(|e| io_err(file, "read", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        tmp.write_all(&buf[..n]).map_err(|e| io_err(tmp.path(), "write", e))?;
        size += n as u64;
    }
    let oid = format!("{:x}", hasher.finalize());
    let target = object_path(git_dir, &oid);
    if !target.is_file() {
        let parent = target.parent().expect("object path has a parent");
        std::fs::create_dir_all(parent).map_err(|e| io_err(parent, "create", e))?;
        tmp.as_file().sync_all().map_err(|e| io_err(tmp.path(), "write", e))?;
        tmp.persist(&target).map_err(|e| io_err(&target, "write", e.error))?;
    }
    Ok(Pointer { oid, size })
}

/// Whether the working-tree file at `file` is an attachment whose bytes were
/// never downloaded: it still holds its LFS pointer (spec "Missing attachment
/// content"). The UI shows such an attachment as "not downloaded".
pub fn is_not_downloaded(file: &Path) -> bool {
    match std::fs::metadata(file) {
        Ok(meta) if meta.is_file() && meta.len() <= MAX_POINTER_SIZE => {
            std::fs::read(file).ok().and_then(|bytes| Pointer::parse(&bytes)).is_some()
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Transfer: the Git LFS batch API (design D6)
// ---------------------------------------------------------------------------

/// The media type of every batch API request and response.
const LFS_MEDIA_TYPE: &str = "application/vnd.git-lfs+json";
/// Objects per batch request, as git-lfs sends them.
const BATCH_SIZE: usize = 100;

/// A user name and password (or token) for HTTP basic auth. Its `Debug`
/// output never shows the password.
#[derive(Clone, PartialEq, Eq)]
pub struct BasicAuth {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for BasicAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BasicAuth").field("username", &self.username).field("password", &"<redacted>").finish()
    }
}

impl BasicAuth {
    /// The `Authorization` header value.
    fn header(&self) -> String {
        format!("Basic {}", base64(format!("{}:{}", self.username, self.password).as_bytes()))
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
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
    out
}

/// Which way objects go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Upload,
    Download,
}

impl Operation {
    fn as_str(self) -> &'static str {
        match self {
            Operation::Upload => "upload",
            Operation::Download => "download",
        }
    }
}

/// Where a remote's LFS objects live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// A Git LFS server: the batch API is at `<url>/objects/batch`.
    Http(String),
    /// A repository on this machine (a `file://` or path remote): objects are
    /// copied to and from `lfs/objects/` in its git directory, as git-lfs's
    /// standalone file transfer does.
    Local(PathBuf),
}

impl Endpoint {
    /// The endpoint for messages: no user info, query or fragment.
    pub fn display(&self) -> String {
        match self {
            Endpoint::Http(url) => {
                let url = super::redact_credentials(url);
                url.split(['?', '#']).next().unwrap_or("").to_string()
            }
            Endpoint::Local(dir) => dir.display().to_string(),
        }
    }
}

/// `scheme://host[:port]` of an http(s) URL, lowercased, without user info.
fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    Some(format!("{}://{}", scheme.to_ascii_lowercase(), host.to_ascii_lowercase()))
}

/// The origin the remote's credentials may be sent to for `url`: its
/// [`origin`] when it is `https://`, or plain `http://` where the network
/// itself carries nothing in cleartext: the loopback interface (a server on
/// this machine) and a Tailscale tailnet ([`is_tailnet_host`]), whose
/// traffic WireGuard encrypts. `None` for any other `http://` URL:
/// credentials never go in cleartext.
pub(crate) fn credential_origin(url: &str) -> Option<String> {
    let origin = origin(url)?;
    if origin.starts_with("https://") {
        return Some(origin);
    }
    let host = http_host(&origin)?;
    (matches!(host, "localhost" | "127.0.0.1" | "::1") || is_tailnet_host(host)).then_some(origin)
}

/// The host of a plain `http://` origin (`http://host[:port]`), without
/// the brackets of an IPv6 address.
fn http_host(origin: &str) -> Option<&str> {
    let authority = origin.strip_prefix("http://")?;
    if let Some(rest) = authority.strip_prefix('[') {
        return rest.split(']').next();
    }
    Some(authority.rsplit_once(':').map_or(authority, |(h, _)| h))
}

/// Whether `url` is plain `http://` to a host credentials are not sent to
/// ([`credential_origin`]): the remote has to be given by its `https://` URL.
pub(crate) fn is_cleartext_http(url: &str) -> bool {
    origin(url.trim()).is_some_and(|o| o.starts_with("http://")) && credential_origin(url.trim()).is_none()
}

/// A Tailscale address: a MagicDNS name (`machine.tailnet.ts.net`), an IPv4
/// address in 100.64.0.0/10 or an IPv6 one in fd7a:115c:a1e0::/48. Plain
/// http to one stays inside the tailnet's WireGuard tunnels (Funnel, which
/// publishes a `ts.net` name to the internet, serves https only).
pub(crate) fn is_tailnet_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if let Some(name) = host.strip_suffix(".ts.net") {
        return !name.is_empty() && !name.ends_with('.');
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            a == 100 && (64..128).contains(&b)
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            let s = ip.segments();
            s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0
        }
        Err(_) => false,
    }
}

fn is_http(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// `url` without user info (a URL in config should hold none; credentials
/// come from the credential store).
fn strip_userinfo(url: &str) -> String {
    super::redact_credentials(url)
}

/// The endpoint for the LFS URL or remote URL `url`: an http(s) URL as it
/// is, a `file://` URL or path as the git directory of that repository.
/// `derive` turns a remote's clone URL into its LFS URL (`<url>.git/info/lfs`).
fn endpoint_for(url: &str, root: &Path, derive: bool) -> Result<Option<Endpoint>, GitError> {
    let url = url.trim();
    if is_http(url) {
        let url = strip_userinfo(url);
        let url = url.trim_end_matches('/');
        if !derive {
            return Ok(Some(Endpoint::Http(url.to_string())));
        }
        let base = if url.ends_with(".git") { url.to_string() } else { format!("{url}.git") };
        return Ok(Some(Endpoint::Http(format!("{base}/info/lfs"))));
    }
    let path = if let Some(rest) = url.strip_prefix("file://") {
        PathBuf::from(rest)
    } else if url.contains("://") {
        // git://, ssh:// … have no LFS API Cerbo can reach.
        return Ok(None);
    } else {
        let p = PathBuf::from(url);
        if p.is_absolute() { p } else { root.join(p) }
    };
    let repo = git2::Repository::open(&path)
        .map_err(|e| GitError::Other(format!("cannot open the remote repository at {}: {}", path.display(), e.message())))?;
    Ok(Some(Endpoint::Local(repo.path().to_path_buf())))
}

/// A remote's LFS endpoint and the one origin the remote's credentials may
/// be sent to ([`Transfer`] sends them nowhere else).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LfsRemote {
    pub endpoint: Endpoint,
    /// `scheme://host[:port]` that may receive the credentials; `None` when
    /// no request of this transfer may carry them.
    pub credential_origin: Option<String>,
    /// Headers for the batch requests from `git-lfs-authenticate` (an SSH
    /// remote's short-lived token); sent only to `credential_origin`.
    pub headers: Vec<(String, String)>,
    /// Credentials of the endpoint itself, when they are not the remote's:
    /// the stored ones of the `https://` twin of an SSH remote whose server
    /// has no `git-lfs-authenticate`.
    pub auth: Option<BasicAuth>,
}

impl LfsRemote {
    /// An endpoint the user chose (git config) or derived from the remote:
    /// the credentials may go to its own host, over HTTPS.
    pub fn trusted(endpoint: Endpoint) -> LfsRemote {
        let credential_origin = match &endpoint {
            Endpoint::Http(url) => credential_origin(url),
            Endpoint::Local(_) => None,
        };
        LfsRemote { endpoint, credential_origin, headers: Vec::new(), auth: None }
    }
}

/// The LFS endpoint of the SSH remote `url` (change `add-ssh-remotes`, spec
/// `vault-git-lfs` "LFS transfer"): what `git-lfs-authenticate` answers over
/// SSH, else the `https://` twin of the remote with its stored credentials.
fn ssh_endpoint(url: &super::ssh::SshUrl, root: &Path, op: Operation) -> Result<Option<LfsRemote>, GitError> {
    if let Some(answer) = super::ssh::lfs_authenticate(url, op.as_str())? {
        let href = answer.href.trim_end_matches('/').to_string();
        let credential_origin = credential_origin(&href);
        let headers = answer.header.into_iter().collect();
        return Ok(Some(LfsRemote { endpoint: Endpoint::Http(href), credential_origin, headers, auth: None }));
    }
    let https = super::ssh::https_equivalent(url);
    let Some(endpoint) = endpoint_for(&https, root, true)? else { return Ok(None) };
    let mut remote = LfsRemote::trusted(endpoint);
    remote.auth = super::credentials::Credentials::new(super::credentials::os_store())
        .with_env(super::credentials::env_credentials())
        .lookup(&https);
    Ok(Some(remote))
}

/// The LFS endpoint of `remote` for `op`, as git-lfs finds it: `lfs.pushurl`
/// (upload) or `lfs.url`, then `remote.<remote>.lfspushurl` (upload) or
/// `remote.<remote>.lfsurl`, from git config first and `.lfsconfig` at the
/// vault root second; else derived from the remote's URL. `None` when the
/// remote does not exist or its URL has no endpoint Cerbo can reach.
///
/// `.lfsconfig` is vault content: anyone who can push to the shared
/// repository writes it. So a value from it is used only when it is an
/// http(s) URL (a local path or `file://` value is ignored, Cerbo never
/// writes into another repository on this machine because a pull said so),
/// and the remote's credentials go to it only when it is on the remote's own
/// host, over HTTPS.
pub fn endpoint(repo: &git2::Repository, root: &Path, remote: &str, op: Operation) -> Result<Option<LfsRemote>, GitError> {
    let config = repo.config()?;
    let lfsconfig = {
        let path = root.join(".lfsconfig");
        if path.is_file() { git2::Config::open(&path).ok() } else { None }
    };
    let mut keys = Vec::new();
    if op == Operation::Upload {
        keys.push("lfs.pushurl".to_string());
    }
    keys.push("lfs.url".to_string());
    if op == Operation::Upload {
        keys.push(format!("remote.{remote}.lfspushurl"));
    }
    keys.push(format!("remote.{remote}.lfsurl"));
    let remote_url = match repo.find_remote(remote) {
        Ok(r) => r.url().ok().map(str::to_string),
        Err(e) if e.code() == git2::ErrorCode::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    for key in &keys {
        if let Some(url) = config.get_string(key).ok().filter(|v| !v.trim().is_empty()) {
            return Ok(endpoint_for(&url, root, false)?.map(LfsRemote::trusted));
        }
        let from_vault = lfsconfig
            .as_ref()
            .and_then(|c| c.get_string(key).ok())
            .filter(|v| is_http(v.trim()));
        if let Some(url) = from_vault {
            let Some(endpoint) = endpoint_for(&url, root, false)? else { continue };
            let remote_origin = remote_url.as_deref().and_then(credential_origin);
            let credential_origin = match &endpoint {
                Endpoint::Http(u) => credential_origin(u).filter(|o| Some(o) == remote_origin.as_ref()),
                Endpoint::Local(_) => None,
            };
            return Ok(Some(LfsRemote { endpoint, credential_origin, headers: Vec::new(), auth: None }));
        }
    }
    let Some(url) = remote_url else { return Ok(None) };
    if let Some(ssh_url) = super::ssh::parse_url(&url) {
        return ssh_endpoint(&ssh_url, root, op);
    }
    Ok(endpoint_for(&url, root, true)?.map(LfsRemote::trusted))
}

/// One object a transfer could not move, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferFailure {
    pub oid: String,
    pub reason: String,
}

#[derive(serde::Serialize)]
struct BatchRequest<'a> {
    operation: &'a str,
    transfers: [&'a str; 1],
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    reference: Option<BatchRef<'a>>,
    objects: Vec<BatchObjectRequest<'a>>,
    hash_algo: &'a str,
}

#[derive(serde::Serialize)]
struct BatchRef<'a> {
    name: &'a str,
}

#[derive(serde::Serialize)]
struct BatchObjectRequest<'a> {
    oid: &'a str,
    size: u64,
}

#[derive(serde::Deserialize)]
struct BatchResponse {
    #[serde(default)]
    transfer: Option<String>,
    objects: Vec<BatchObject>,
}

#[derive(serde::Deserialize)]
struct BatchObject {
    oid: String,
    #[serde(default)]
    actions: Option<std::collections::HashMap<String, Action>>,
    #[serde(default)]
    error: Option<ObjectError>,
}

#[derive(serde::Deserialize)]
struct Action {
    href: String,
    #[serde(default)]
    header: std::collections::HashMap<String, String>,
}

#[derive(serde::Deserialize)]
struct ObjectError {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    message: String,
}

/// Moves LFS objects between the local store of a git directory and an
/// [`Endpoint`].
pub struct Transfer {
    endpoint: Endpoint,
    auth: Option<BasicAuth>,
    credential_origin: Option<String>,
    headers: Vec<(String, String)>,
    agent: ureq::Agent,
}

impl Transfer {
    /// A transfer to or from `remote`. `auth` is sent only to URLs on
    /// `remote.credential_origin` (scheme, host and port), never to another
    /// host a batch response points at, and never over plain HTTP to another
    /// machine.
    pub fn new(remote: LfsRemote, auth: Option<BasicAuth>) -> Transfer {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(std::time::Duration::from_secs(30)))
            .build()
            .into();
        let auth = auth.or(remote.auth);
        Transfer { endpoint: remote.endpoint, auth, credential_origin: remote.credential_origin, headers: remote.headers, agent }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Upload every object of `objects` the remote lacks from the local store
    /// of `git_dir`. `Err` when the whole transfer cannot run (no LFS on the
    /// server, refused credentials, unreachable); otherwise the objects that
    /// failed, empty when all are on the remote now.
    pub fn upload(&self, git_dir: &Path, objects: &[Pointer], refname: Option<&str>) -> Result<Vec<TransferFailure>, GitError> {
        match &self.endpoint {
            Endpoint::Local(remote_dir) => Ok(copy_objects(git_dir, remote_dir, objects, &mut |_| {})),
            Endpoint::Http(url) => {
                let mut failures = Vec::new();
                for chunk in objects.chunks(BATCH_SIZE) {
                    let response = self.batch(url, Operation::Upload, chunk, refname)?;
                    failures.extend(unanswered(chunk, &response));
                    for object in response.objects {
                        if let Err(reason) = self.upload_one(git_dir, chunk, &object) {
                            failures.push(TransferFailure { oid: object.oid, reason });
                        }
                    }
                }
                Ok(failures)
            }
        }
    }

    /// Download every object of `objects` into the local store of `git_dir`.
    /// `Err` when the whole transfer cannot run; otherwise the objects that
    /// failed.
    pub fn download(&self, git_dir: &Path, objects: &[Pointer]) -> Result<Vec<TransferFailure>, GitError> {
        self.download_each(git_dir, objects, &mut |_| {})
    }

    /// [`Transfer::download`], calling `each` with the oid of every object
    /// once it is stored or has failed (spec "Clone progress").
    pub fn download_each(
        &self,
        git_dir: &Path,
        objects: &[Pointer],
        each: &mut dyn FnMut(&str),
    ) -> Result<Vec<TransferFailure>, GitError> {
        match &self.endpoint {
            Endpoint::Local(remote_dir) => Ok(copy_objects(remote_dir, git_dir, objects, each)),
            Endpoint::Http(url) => {
                let mut failures = Vec::new();
                for chunk in objects.chunks(BATCH_SIZE) {
                    let response = self.batch(url, Operation::Download, chunk, None)?;
                    for missed in unanswered(chunk, &response) {
                        each(&missed.oid);
                        failures.push(missed);
                    }
                    for object in response.objects {
                        if let Err(reason) = self.download_one(git_dir, chunk, &object) {
                            failures.push(TransferFailure { oid: object.oid.clone(), reason });
                        }
                        each(&object.oid);
                    }
                }
                Ok(failures)
            }
        }
    }

    /// The `Authorization` value for a request to `url`: only when `url` is
    /// on the credential origin and the scheme may carry credentials.
    fn auth_for(&self, url: &str) -> Option<String> {
        let auth = self.auth.as_ref()?;
        let allowed = self.credential_origin.as_ref()?;
        (credential_origin(url).as_ref() == Some(allowed)).then(|| auth.header())
    }

    fn unreachable(&self, e: ureq::Error) -> GitError {
        GitError::Other(super::redact_credentials(&format!(
            "cannot reach the LFS server at {}: {e}",
            self.endpoint.display()
        )))
    }

    fn batch(&self, url: &str, op: Operation, objects: &[Pointer], refname: Option<&str>) -> Result<BatchResponse, GitError> {
        let request = BatchRequest {
            operation: op.as_str(),
            transfers: ["basic"],
            reference: refname.map(|name| BatchRef { name }),
            objects: objects.iter().map(|p| BatchObjectRequest { oid: &p.oid, size: p.size }).collect(),
            hash_algo: "sha256",
        };
        let body = serde_json::to_vec(&request).map_err(|e| GitError::Other(e.to_string()))?;
        let batch_url = format!("{url}/objects/batch");
        let mut req = self
            .agent
            .post(&batch_url)
            .header("Accept", LFS_MEDIA_TYPE)
            .header("Content-Type", LFS_MEDIA_TYPE);
        if let Some(auth) = self.auth_for(&batch_url) {
            req = req.header("Authorization", auth);
        }
        if self.credential_origin.is_some() && credential_origin(&batch_url) == self.credential_origin {
            for (name, value) in &self.headers {
                req = req.header(name.as_str(), value.as_str());
            }
        }
        let mut response = req.send(&body[..]).map_err(|e| self.unreachable(e))?;
        let status = response.status().as_u16();
        let shown = self.endpoint.display();
        match status {
            200..=299 => {}
            401 | 403 => {
                return Err(GitError::LfsAuth(format!(
                    "the LFS server at {shown} refused the credentials (HTTP {status})"
                )));
            }
            404 | 405 | 501 => return Err(GitError::NoLfs(shown)),
            _ => {
                return Err(GitError::Other(format!(
                    "the LFS server at {shown} answered the batch request with HTTP {status}"
                )));
            }
        }
        let text = response.body_mut().read_to_vec().map_err(|e| self.unreachable(e))?;
        let parsed: BatchResponse = serde_json::from_slice(&text).map_err(|_| GitError::NoLfs(shown.clone()))?;
        if parsed.transfer.as_deref().is_some_and(|t| t != "basic") {
            return Err(GitError::Other(format!(
                "the LFS server at {shown} chose a transfer adapter Cerbo does not support"
            )));
        }
        Ok(parsed)
    }

    fn request(&self, method: &str, action: &Action) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
        let mut req = match method {
            "PUT" => self.agent.put(&action.href),
            _ => self.agent.post(&action.href),
        };
        let mut has_auth = false;
        for (k, v) in &action.header {
            has_auth |= k.eq_ignore_ascii_case("authorization");
            req = req.header(k.as_str(), v.as_str());
        }
        if !has_auth && let Some(auth) = self.auth_for(&action.href) {
            req = req.header("Authorization", auth);
        }
        req
    }

    fn upload_one(&self, git_dir: &Path, requested: &[Pointer], object: &BatchObject) -> Result<(), String> {
        if let Some(e) = &object.error {
            return Err(format!("the server refused it ({}: {})", e.code, e.message));
        }
        let Some(actions) = &object.actions else { return Ok(()) }; // already there
        let Some(upload) = actions.get("upload") else { return Ok(()) };
        let pointer = requested
            .iter()
            .find(|p| p.oid == object.oid)
            .ok_or_else(|| "the server answered for an object that was not asked for".to_string())?;
        let path = object_path(git_dir, &pointer.oid);
        let file = std::fs::File::open(&path).map_err(|_| "its bytes are not in the local LFS store".to_string())?;
        let mut req = self.request("PUT", upload);
        if !upload.header.keys().any(|k| k.eq_ignore_ascii_case("content-type")) {
            req = req.header("Content-Type", "application/octet-stream");
        }
        let response = req.send(file).map_err(|e| super::redact_credentials(&format!("upload failed: {e}")))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("upload failed with HTTP {status}"));
        }
        if let Some(verify) = actions.get("verify") {
            let body = serde_json::json!({ "oid": pointer.oid, "size": pointer.size }).to_string();
            let response = self
                .request("POST", verify)
                .header("Accept", LFS_MEDIA_TYPE)
                .header("Content-Type", LFS_MEDIA_TYPE)
                .send(body)
                .map_err(|e| super::redact_credentials(&format!("verify failed: {e}")))?;
            let status = response.status().as_u16();
            if !(200..300).contains(&status) {
                return Err(format!("the server did not verify the upload (HTTP {status})"));
            }
        }
        Ok(())
    }

    fn download_one(&self, git_dir: &Path, requested: &[Pointer], object: &BatchObject) -> Result<(), String> {
        if let Some(e) = &object.error {
            return Err(format!("the server cannot give it ({}: {})", e.code, e.message));
        }
        let pointer = requested
            .iter()
            .find(|p| p.oid == object.oid)
            .ok_or_else(|| "the server answered for an object that was not asked for".to_string())?;
        let action = object
            .actions
            .as_ref()
            .and_then(|a| a.get("download"))
            .ok_or_else(|| "the server gave no download for it".to_string())?;
        let mut req = self.agent.get(&action.href);
        let mut has_auth = false;
        for (k, v) in &action.header {
            has_auth |= k.eq_ignore_ascii_case("authorization");
            req = req.header(k.as_str(), v.as_str());
        }
        if !has_auth && let Some(auth) = self.auth_for(&action.href) {
            req = req.header("Authorization", auth);
        }
        let response = req.call().map_err(|e| super::redact_credentials(&format!("download failed: {e}")))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("download failed with HTTP {status}"));
        }
        let mut reader = response.into_body().into_reader();
        store_verified(git_dir, pointer, &mut reader)
    }
}

/// A failure for every object of `requested` the batch response does not
/// answer for: the server neither took nor refused it, so it is not on the
/// server (upload) or not in the local store (download).
fn unanswered(requested: &[Pointer], response: &BatchResponse) -> Vec<TransferFailure> {
    let mut out: Vec<TransferFailure> = Vec::new();
    for pointer in requested {
        if !response.objects.iter().any(|o| o.oid == pointer.oid) && !out.iter().any(|f| f.oid == pointer.oid) {
            out.push(TransferFailure { oid: pointer.oid.clone(), reason: "the server did not answer for it".to_string() });
        }
    }
    out
}

/// Write the bytes `reader` gives into the local store of `git_dir`, when
/// their SHA-256 and size match `pointer`.
fn store_verified(git_dir: &Path, pointer: &Pointer, reader: &mut dyn Read) -> Result<(), String> {
    let tmp_dir = git_dir.join("lfs").join("tmp");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("cannot create {}: {e}", tmp_dir.display()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(&tmp_dir).map_err(|e| format!("cannot write to {}: {e}", tmp_dir.display()))?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("download failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        tmp.write_all(&buf[..n]).map_err(|e| format!("cannot write {}: {e}", tmp.path().display()))?;
        size += n as u64;
    }
    if format!("{:x}", hasher.finalize()) != pointer.oid || size != pointer.size {
        return Err("the downloaded bytes do not match the pointer".to_string());
    }
    let target = object_path(git_dir, &pointer.oid);
    let parent = target.parent().expect("object path has a parent");
    std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    tmp.as_file().sync_all().map_err(|e| format!("cannot write {}: {e}", tmp.path().display()))?;
    tmp.persist(&target).map_err(|e| format!("cannot write {}: {}", target.display(), e.error))?;
    Ok(())
}

/// Copy `objects` from the store of `from` to the store of `to` (a local
/// endpoint), verifying each one's bytes.
fn copy_objects(from: &Path, to: &Path, objects: &[Pointer], each: &mut dyn FnMut(&str)) -> Vec<TransferFailure> {
    let mut failures = Vec::new();
    for pointer in objects {
        if object_path(to, &pointer.oid).is_file() {
            each(&pointer.oid);
            continue;
        }
        let result = std::fs::File::open(object_path(from, &pointer.oid))
            .map_err(|_| "its bytes are not in the source LFS store".to_string())
            .and_then(|mut file| store_verified(to, pointer, &mut file));
        if let Err(reason) = result {
            failures.push(TransferFailure { oid: pointer.oid.clone(), reason });
        }
        each(&pointer.oid);
    }
    failures
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn pointer_round_trips_and_rejects_content() {
        let p = Pointer { oid: "a".repeat(64), size: 137 };
        assert_eq!(Pointer::parse(p.text().as_bytes()), Some(p.clone()));
        assert_eq!(Pointer::parse(b"\x89PNG"), None);
        assert_eq!(Pointer::parse(format!("{POINTER_VERSION}\nsize 1\n").as_bytes()), None);
    }

    #[test]
    fn clean_stores_bytes_once_and_keeps_pointers() {
        let tmp = tempfile::TempDir::new().unwrap();
        let git_dir = tmp.path().join("gitdir");
        let file = tmp.path().join("map.png");
        std::fs::write(&file, b"hello").unwrap();
        let p = clean(&git_dir, &file).unwrap();
        // sha256("hello")
        assert_eq!(p.oid, "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
        assert_eq!(p.size, 5);
        assert_eq!(std::fs::read(object_path(&git_dir, &p.oid)).unwrap(), b"hello");
        assert_eq!(clean(&git_dir, &file).unwrap(), p);
        assert_eq!(pointer_of(&file).unwrap(), p);
        // A file that is a pointer stays that pointer.
        std::fs::write(&file, p.text()).unwrap();
        assert_eq!(clean(&git_dir, &file).unwrap(), p);
        assert!(is_not_downloaded(&file));
    }

    #[test]
    fn basic_auth_header_and_debug() {
        let auth = BasicAuth { username: "alice".into(), password: "s3cret".into() };
        assert_eq!(auth.header(), "Basic YWxpY2U6czNjcmV0");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"a"), "YQ==");
        assert!(!format!("{auth:?}").contains("s3cret"));
    }

    #[test]
    fn endpoint_is_derived_like_git_lfs() {
        let tmp = tempfile::TempDir::new().unwrap();
        let derive = |url: &str| endpoint_for(url, tmp.path(), true).unwrap();
        assert_eq!(derive("https://forge.example/me/notes"), Some(Endpoint::Http("https://forge.example/me/notes.git/info/lfs".into())));
        assert_eq!(derive("https://forge.example/me/notes.git/"), Some(Endpoint::Http("https://forge.example/me/notes.git/info/lfs".into())));
        assert_eq!(derive("git://forge.example/me/notes"), None);
        assert_eq!(
            Endpoint::Http("https://u:t@forge.example/x?token=1".into()).display(),
            "https://forge.example/x"
        );
        assert_eq!(origin("https://Forge.example:8443/a"), Some("https://forge.example:8443".into()));
    }

    #[test]
    fn credentials_go_over_https_or_loopback_only() {
        assert_eq!(credential_origin("https://forge.example/x"), Some("https://forge.example".into()));
        assert_eq!(credential_origin("http://forge.example/x"), None);
        assert_eq!(credential_origin("http://127.0.0.1:8080/x"), Some("http://127.0.0.1:8080".into()));
        assert_eq!(credential_origin("http://localhost/x"), Some("http://localhost".into()));
        assert_eq!(credential_origin("http://[::1]:9/x"), Some("http://[::1]:9".into()));
        assert_eq!(credential_origin("http://127.0.0.1.evil.example/x"), None);
        assert_eq!(credential_origin("ftp://forge.example/x"), None);
    }

    #[test]
    fn credentials_go_over_plain_http_inside_a_tailnet() {
        assert_eq!(credential_origin("http://nas.tail137.ts.net/x.git"), Some("http://nas.tail137.ts.net".into()));
        assert_eq!(credential_origin("http://NAS.tail137.ts.net:3000/x"), Some("http://nas.tail137.ts.net:3000".into()));
        assert_eq!(credential_origin("http://100.101.102.103:3000/x"), Some("http://100.101.102.103:3000".into()));
        assert_eq!(credential_origin("http://[fd7a:115c:a1e0::137]/x"), Some("http://[fd7a:115c:a1e0::137]".into()));
        assert_eq!(credential_origin("http://ts.net/x"), None);
        assert_eq!(credential_origin("http://nas.ts.net.evil.example/x"), None);
        assert_eq!(credential_origin("http://evilts.net/x"), None);
        assert_eq!(credential_origin("http://100.137.0.1/x"), None);
        assert_eq!(credential_origin("http://100.63.0.1/x"), None);
        assert!(is_cleartext_http("http://forge.example/x"));
        assert!(!is_cleartext_http("http://nas.tail137.ts.net/x"));
        assert!(!is_cleartext_http("https://forge.example/x"));
    }
}
