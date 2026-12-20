//! SSH remotes (change `add-ssh-remotes`; spec `vault-git-credentials`,
//! "SSH key authentication", "Key passphrase", "SSH host key check"; spec
//! `vault-git-lfs`, "LFS transfer").
//!
//! ```text
//!   git2 credential callback ──► key_plan(): ssh-agent, then ~/.ssh/id_* files
//!         │                        encrypted file without passphrase ─► SshPassphrase
//!   git2 certificate callback ─► check_host() against ~/.ssh/known_hosts
//!         │                        unknown ─► SshHostUnknown (asked, then add_host)
//!         ▼                        changed / revoked ─► refused
//!   LFS: lfs_authenticate() runs `git-lfs-authenticate` over the same key and host check
//! ```
//!
//! Keys are never copied or stored. A passphrase that worked is kept in this
//! process's memory ([`remember_passphrase`]) until it exits, so cerboid's
//! background fetch can use the key; it is never written anywhere.
//! `~/.ssh/config` is not read.
//!
//! The parts that open a connection of their own need libssh2 (feature
//! `ssh`, the desktop builds); URL parsing, `known_hosts` and key files are
//! plain Rust and always built.

use super::GitError;
use base64::Engine;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Overrides the folder of keys and `known_hosts` (`~/.ssh`): for tests only.
pub const ENV_SSH_DIR: &str = "CERBO_SSH_DIR";
/// A passphrase for an encrypted key file, for a CLI run without a terminal.
pub const ENV_SSH_PASSPHRASE: &str = "CERBO_SSH_PASSPHRASE";

/// The key files tried after ssh-agent, in this order.
pub const KEY_FILES: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

/// Whether this build can use SSH remotes (feature `ssh`).
pub const SUPPORTED: bool = cfg!(feature = "ssh");

/// An SSH remote URL: `user@host:path` (scp-like) or
/// `ssh://[user@]host[:port]/path` (also `git+ssh://`, `ssh+git://`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshUrl {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    /// The path as the URL gives it (`u/notes.git`, or `/u/notes.git` from
    /// an `ssh://` URL).
    pub path: String,
}

impl SshUrl {
    /// The SSH account: the URL's user, else `git` (as forges expect).
    pub fn user(&self) -> &str {
        self.user.as_deref().unwrap_or("git")
    }

    pub fn port(&self) -> u16 {
        self.port.unwrap_or(22)
    }
}

/// Parse `url` as an SSH remote, or `None` when it is not one.
pub fn parse_url(url: &str) -> Option<SshUrl> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    for scheme in ["ssh://", "git+ssh://", "ssh+git://"] {
        if lower.starts_with(scheme) {
            let rest = &url[scheme.len()..];
            let (authority, path) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            let (user, hostport) = match authority.rsplit_once('@') {
                Some((u, h)) => (Some(u.to_string()).filter(|u| !u.is_empty()), h),
                None => (None, authority),
            };
            let (host, port) = split_host_port(hostport)?;
            if host.is_empty() || path.len() <= 1 {
                return None;
            }
            return Some(SshUrl { user, host, port, path: path.to_string() });
        }
    }
    if lower.contains("://") {
        return None;
    }
    // scp-like: `user@host:path`, no slash before the colon. The user is
    // required, so a relative path like `notes:2024` stays a path.
    let (head, path) = url.split_once(':')?;
    let (user, host) = head.split_once('@')?;
    if user.is_empty() || host.is_empty() || head.contains('/') || path.is_empty() {
        return None;
    }
    let host = host.trim_start_matches('[').trim_end_matches(']');
    Some(SshUrl { user: Some(user.to_string()), host: host.to_string(), port: None, path: path.to_string() })
}

/// Whether `url` is an SSH remote URL ([`parse_url`]).
pub fn is_ssh_url(url: &str) -> bool {
    parse_url(url).is_some()
}

fn split_host_port(hostport: &str) -> Option<(String, Option<u16>)> {
    if let Some(rest) = hostport.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p.parse().ok()?),
            None if after.is_empty() => None,
            None => return None,
        };
        return Some((host.to_string(), port));
    }
    match hostport.rsplit_once(':') {
        Some((host, port)) => Some((host.to_string(), Some(port.parse().ok()?))),
        None => Some((hostport.to_string(), None)),
    }
}

/// The folder of keys and `known_hosts`: `~/.ssh` (or [`ENV_SSH_DIR`]).
pub fn ssh_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(ENV_SSH_DIR).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join(".ssh"))
}

// ── Passphrases ──────────────────────────────────────────────────────────────

fn passphrases() -> &'static Mutex<HashMap<PathBuf, String>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Keep `passphrase` for the key file at `key` in memory until the process
/// exits.
pub fn remember_passphrase(key: &Path, passphrase: String) {
    if let Ok(mut cache) = passphrases().lock() {
        cache.insert(key.to_path_buf(), passphrase);
    }
}

/// Forget the passphrase kept for `key` (it was refused).
pub fn forget_passphrase(key: &Path) {
    if let Ok(mut cache) = passphrases().lock() {
        cache.remove(key);
    }
}

fn known_passphrase(key: &Path) -> Option<String> {
    passphrases().lock().ok()?.get(key).cloned()
}

// ── Keys ─────────────────────────────────────────────────────────────────────

/// One way to authenticate, in the order they are tried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeyChoice {
    /// Every key ssh-agent offers.
    Agent,
    /// A key file, with its passphrase when it is encrypted.
    File { path: PathBuf, passphrase: Option<String> },
}

/// What [`key_plan`] found.
#[derive(Debug, Clone, Default)]
pub(crate) struct KeyPlan {
    pub choices: Vec<KeyChoice>,
    /// The first encrypted key file with no passphrase known: asked for when
    /// every choice was refused.
    pub locked: Option<PathBuf>,
    /// What is tried, for the error when nothing is accepted.
    pub described: Vec<String>,
}

/// Whether an ssh-agent can be reached.
fn agent_available() -> bool {
    if cfg!(windows) {
        return true;
    }
    std::env::var_os("SSH_AUTH_SOCK").is_some_and(|s| !s.is_empty())
}

/// The keys to try: ssh-agent first, then each existing key file of
/// [`KEY_FILES`]. An encrypted file is tried only when its passphrase is
/// known; the first one without is [`KeyPlan::locked`].
pub(crate) fn key_plan() -> KeyPlan {
    let mut plan = KeyPlan::default();
    if agent_available() {
        plan.choices.push(KeyChoice::Agent);
        plan.described.push("the keys of ssh-agent".to_string());
    }
    let Some(dir) = ssh_dir() else { return plan };
    for name in KEY_FILES {
        let path = dir.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match key_is_encrypted(&text) {
            None => continue,
            Some(false) => plan.choices.push(KeyChoice::File { path: path.clone(), passphrase: None }),
            Some(true) => match known_passphrase(&path) {
                Some(passphrase) => plan.choices.push(KeyChoice::File { path: path.clone(), passphrase: Some(passphrase) }),
                None => {
                    if plan.locked.is_none() {
                        plan.locked = Some(path.clone());
                    }
                }
            },
        }
        plan.described.push(path.display().to_string());
    }
    plan
}

/// Whether the private key `text` is encrypted; `None` when it is not a
/// private key Cerbo recognises.
pub(crate) fn key_is_encrypted(text: &str) -> Option<bool> {
    const OPENSSH_BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
    if let Some(start) = text.find(OPENSSH_BEGIN) {
        let body = &text[start + OPENSSH_BEGIN.len()..];
        let body = body.split("-----END").next()?;
        let joined: String = body.split_whitespace().collect();
        let bytes = base64::engine::general_purpose::STANDARD.decode(joined).ok()?;
        let rest = bytes.strip_prefix(b"openssh-key-v1\0")?;
        let (cipher, _) = read_string(rest)?;
        return Some(cipher != b"none");
    }
    if text.contains("-----BEGIN ENCRYPTED PRIVATE KEY-----") {
        return Some(true);
    }
    if text.contains("PRIVATE KEY-----") {
        return Some(text.contains("ENCRYPTED"));
    }
    None
}

/// One SSH wire-format string: a big-endian u32 length and the bytes.
fn read_string(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let len = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let value = bytes.get(4..4 + len)?;
    Some((value, &bytes[4 + len..]))
}

/// The key type named inside a public key blob (`ssh-ed25519`, …).
pub fn key_type(blob: &[u8]) -> Option<String> {
    read_string(blob).and_then(|(t, _)| std::str::from_utf8(t).ok()).map(str::to_string)
}

/// The SHA256 fingerprint of a public key blob, as OpenSSH shows it
/// (`SHA256:` and unpadded base64).
pub fn fingerprint(blob: &[u8]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(blob);
    format!("SHA256:{}", base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest))
}

// ── known_hosts ──────────────────────────────────────────────────────────────

/// A server's host key, as asked about and as written to `known_hosts`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HostKey {
    pub host: String,
    pub port: u16,
    /// `ssh-ed25519`, `ecdsa-sha2-nistp256`, `ssh-rsa`, …
    pub key_type: String,
    /// [`fingerprint`] of the key.
    pub fingerprint: String,
    /// The key blob, base64, as in `known_hosts`.
    pub key: String,
}

impl HostKey {
    pub fn from_blob(host: &str, port: u16, blob: &[u8]) -> HostKey {
        HostKey {
            host: host.to_string(),
            port,
            key_type: key_type(blob).unwrap_or_else(|| "unknown".to_string()),
            fingerprint: fingerprint(blob),
            key: base64::engine::general_purpose::STANDARD.encode(blob),
        }
    }

    /// The host as `known_hosts` names it: `host`, or `[host]:port` off
    /// port 22.
    pub fn name(&self) -> String {
        host_name(&self.host, self.port)
    }
}

fn host_name(host: &str, port: u16) -> String {
    if port == 22 { host.to_ascii_lowercase() } else { format!("[{}]:{port}", host.to_ascii_lowercase()) }
}

/// What `known_hosts` says about a host key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostCheck {
    /// Listed with this key.
    Known,
    /// Not listed (or listed only with keys of other types).
    Unknown,
    /// Listed with another key of the same type.
    Changed,
    /// The key is marked `@revoked`.
    Revoked,
}

/// Check the key `blob` of `host:port` against `known_hosts` in `dir`.
pub fn check_host(dir: &Path, host: &str, port: u16, blob: &[u8]) -> HostCheck {
    let text = std::fs::read_to_string(dir.join("known_hosts")).unwrap_or_default();
    check_host_in(&text, host, port, blob)
}

pub(crate) fn check_host_in(text: &str, host: &str, port: u16, blob: &[u8]) -> HostCheck {
    let name = host_name(host, port);
    let offered_type = key_type(blob);
    let mut known = false;
    let mut changed = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let mut first = fields.next().unwrap_or_default();
        let marker = if first.starts_with('@') {
            let marker = first;
            first = fields.next().unwrap_or_default();
            Some(marker)
        } else {
            None
        };
        if marker == Some("@cert-authority") {
            continue;
        }
        let (Some(_line_type), Some(key)) = (fields.next(), fields.next()) else { continue };
        let Ok(line_blob) = base64::engine::general_purpose::STANDARD.decode(key) else { continue };
        if marker == Some("@revoked") {
            if line_blob == blob {
                return HostCheck::Revoked;
            }
            continue;
        }
        if !patterns_match(first, &name) {
            continue;
        }
        if line_blob == blob {
            known = true;
        } else if key_type(&line_blob) == offered_type {
            changed = true;
        }
    }
    match (known, changed) {
        (true, _) => HostCheck::Known,
        (false, true) => HostCheck::Changed,
        (false, false) => HostCheck::Unknown,
    }
}

/// Whether the comma-separated `patterns` of a `known_hosts` line name
/// `name`: plain names, `[host]:port`, wildcards (`*`, `?`), negations
/// (`!`) and hashed names (`|1|salt|hash`).
fn patterns_match(patterns: &str, name: &str) -> bool {
    let mut matched = false;
    for pattern in patterns.split(',') {
        if let Some(hashed) = pattern.strip_prefix("|1|") {
            if hashed_match(hashed, name) {
                matched = true;
            }
            continue;
        }
        let (negated, pattern) = match pattern.strip_prefix('!') {
            Some(p) => (true, p),
            None => (false, pattern),
        };
        if wildcard_match(&pattern.to_ascii_lowercase(), name) {
            if negated {
                return false;
            }
            matched = true;
        }
    }
    matched
}

fn hashed_match(hashed: &str, name: &str) -> bool {
    let Some((salt, hash)) = hashed.split_once('|') else { return false };
    let engine = base64::engine::general_purpose::STANDARD;
    let (Ok(salt), Ok(hash)) = (engine.decode(salt), engine.decode(hash)) else { return false };
    hmac_sha1(&salt, name.as_bytes()) == hash.as_slice()
}

fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    use sha1::Digest;
    const BLOCK: usize = 64;
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        block[..20].copy_from_slice(&sha1::Sha1::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = sha1::Sha1::new();
    inner.update(block.map(|b| b ^ 0x36));
    inner.update(message);
    let mut outer = sha1::Sha1::new();
    outer.update(block.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

fn wildcard_match(pattern: &str, name: &str) -> bool {
    fn go(p: &[u8], n: &[u8]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some(b'*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some(b'?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    go(pattern.as_bytes(), name.as_bytes())
}

/// Append `key` to `known_hosts` in `dir`, creating the folder (0700) and
/// the file (0600) when missing.
pub fn add_host(dir: &Path, key: &HostKey) -> Result<(), GitError> {
    let fail = |e: std::io::Error| GitError::Other(format!("cannot add {} to {}: {e}", key.host, dir.join("known_hosts").display()));
    if !dir.exists() {
        std::fs::create_dir_all(dir).map_err(fail)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(fail)?;
        }
    }
    let path = dir.join("known_hosts");
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(fail)?;
    // A file that does not end in a newline would glue the entry to its
    // last line.
    let ends_cleanly = std::fs::read(&path).map(|b| b.is_empty() || b.ends_with(b"\n")).unwrap_or(true);
    let line = format!("{}{} {} {}\n", if ends_cleanly { "" } else { "\n" }, key.name(), key.key_type, key.key);
    file.write_all(line.as_bytes()).map_err(fail)?;
    file.sync_all().map_err(fail)
}

// ── Errors ───────────────────────────────────────────────────────────────────

/// The error for a host key `known_hosts` does not accept, or `None` when it
/// does.
pub(crate) fn host_error(check: HostCheck, key: HostKey) -> Option<GitError> {
    match check {
        HostCheck::Known => None,
        HostCheck::Unknown => Some(GitError::SshHostUnknown(key)),
        HostCheck::Changed | HostCheck::Revoked => Some(GitError::SshHostChanged(key)),
    }
}

/// The error when no key was accepted by `host`.
pub(crate) fn no_key_error(host: &str, plan: &KeyPlan) -> GitError {
    let tried = if plan.described.is_empty() {
        "no ssh-agent and no key file in ~/.ssh (id_ed25519, id_ecdsa, id_rsa)".to_string()
    } else {
        plan.described.join(", ")
    };
    GitError::SshAuth(format!(
        "the SSH server {host} accepted none of the keys tried ({tried}). Add your public key (for example \
         ~/.ssh/id_ed25519.pub) to your account on the server, or load the key into ssh-agent. Cerbo does not \
         read ~/.ssh/config"
    ))
}

// ── git-lfs-authenticate ─────────────────────────────────────────────────────

/// What `git-lfs-authenticate` answers: the LFS endpoint and the headers
/// (a short-lived token) for its batch requests.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct LfsAuthenticate {
    pub href: String,
    #[serde(default)]
    pub header: HashMap<String, String>,
}

/// Parse the answer of `git-lfs-authenticate`.
#[cfg_attr(not(feature = "ssh"), allow(dead_code))]
pub(crate) fn parse_lfs_authenticate(text: &str) -> Option<LfsAuthenticate> {
    let answer: LfsAuthenticate = serde_json::from_str(text.trim()).ok()?;
    let lower = answer.href.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")).then_some(answer)
}

/// The shell command run on the server, with the path quoted.
#[cfg_attr(not(feature = "ssh"), allow(dead_code))]
pub(crate) fn lfs_authenticate_command(path: &str, operation: &str) -> String {
    format!("git-lfs-authenticate '{}' {operation}", path.replace('\'', "'\\''"))
}

/// The `https://` URL of the same repository, for a server without
/// `git-lfs-authenticate`.
pub fn https_equivalent(url: &SshUrl) -> String {
    let path = url.path.trim_start_matches('/');
    let host = if url.host.contains(':') { format!("[{}]", url.host) } else { url.host.clone() };
    format!("https://{host}/{path}")
}

/// Run `git-lfs-authenticate <path> <operation>` on the server of `url`
/// over SSH, with the keys of [`key_plan`] and the host checked against
/// `known_hosts` (never asked: git reached the host first). `Ok(None)` when
/// the server has no such command.
#[cfg(feature = "ssh")]
pub fn lfs_authenticate(url: &SshUrl, operation: &str) -> Result<Option<LfsAuthenticate>, GitError> {
    use std::io::Read;
    use std::net::ToSocketAddrs;
    let fail = |what: &str, e: &dyn std::fmt::Display| {
        GitError::Other(format!("cannot ask {} for LFS access over SSH ({what}): {e}", url.host))
    };
    let addr = (url.host.as_str(), url.port())
        .to_socket_addrs()
        .map_err(|e| fail("address", &e))?
        .next()
        .ok_or_else(|| fail("address", &"no address"))?;
    let tcp = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(30))
        .map_err(|e| fail("connect", &e))?;
    let mut session = ssh2::Session::new().map_err(|e| fail("session", &e))?;
    session.set_timeout(60_000);
    session.set_tcp_stream(tcp);
    session.handshake().map_err(|e| fail("handshake", &e))?;
    let (blob, _) = session.host_key().ok_or_else(|| fail("host key", &"none offered"))?;
    let dir = ssh_dir().ok_or_else(|| fail("host key", &"no home folder"))?;
    let key = HostKey::from_blob(&url.host, url.port(), blob);
    if let Some(e) = host_error(check_host(&dir, &url.host, url.port(), blob), key) {
        return Err(e);
    }
    let plan = key_plan();
    for choice in &plan.choices {
        let _ = match choice {
            KeyChoice::Agent => session.userauth_agent(url.user()),
            KeyChoice::File { path, passphrase } => {
                session.userauth_pubkey_file(url.user(), None, path, passphrase.as_deref())
            }
        };
        if session.authenticated() {
            break;
        }
    }
    if !session.authenticated() {
        return Err(no_key_error(&url.host, &plan));
    }
    let mut channel = session.channel_session().map_err(|e| fail("channel", &e))?;
    channel.exec(&lfs_authenticate_command(&url.path, operation)).map_err(|e| fail("exec", &e))?;
    let mut out = String::new();
    channel.read_to_string(&mut out).map_err(|e| fail("read", &e))?;
    let _ = channel.wait_close();
    if channel.exit_status().unwrap_or(1) != 0 {
        return Ok(None);
    }
    parse_lfs_authenticate(&out).map(Some).ok_or_else(|| fail("answer", &"not an LFS endpoint"))
}

/// Without libssh2 there is no SSH: the URL checks refuse SSH remotes first.
#[cfg(not(feature = "ssh"))]
pub fn lfs_authenticate(url: &SshUrl, _operation: &str) -> Result<Option<LfsAuthenticate>, GitError> {
    Err(GitError::BadRemote(format!("{}: {}", url.host, DESKTOP_ONLY)))
}

/// Why an SSH URL is refused where SSH is not built in.
pub const DESKTOP_ONLY: &str = "SSH remotes are desktop-only for now; use the repository's https:// URL";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_urls() {
        let scp = parse_url("git@forge.example:u/notes.git").unwrap();
        assert_eq!(scp, SshUrl { user: Some("git".into()), host: "forge.example".into(), port: None, path: "u/notes.git".into() });
        let full = parse_url("ssh://ann@forge.example:2222/u/notes.git").unwrap();
        assert_eq!(full.user(), "ann");
        assert_eq!(full.port(), 2222);
        assert_eq!(full.path, "/u/notes.git");
        let no_user = parse_url("ssh://forge.example/u/notes.git").unwrap();
        assert_eq!(no_user.user(), "git");
        assert_eq!(no_user.port(), 22);
        assert_eq!(parse_url("git+ssh://[::1]:2222/srv/n.git").unwrap().host, "::1");
        for not_ssh in ["https://forge.example/u/n.git", "/srv/n.git", "notes:2024", "file:///srv/n.git", "C:\\vault", "ssh://forge.example"] {
            assert!(parse_url(not_ssh).is_none(), "{not_ssh}");
        }
    }

    #[test]
    fn https_equivalent_drops_user_and_port() {
        assert_eq!(https_equivalent(&parse_url("git@forge.example:u/n.git").unwrap()), "https://forge.example/u/n.git");
        assert_eq!(https_equivalent(&parse_url("ssh://git@forge.example:2222/u/n.git").unwrap()), "https://forge.example/u/n.git");
    }

    fn blob(kind: &str, body: &[u8]) -> Vec<u8> {
        let mut out = (kind.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind.as_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(body);
        out
    }

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn known_hosts_plain_port_wildcard_and_negation() {
        let key = blob("ssh-ed25519", b"key-137");
        let other = blob("ssh-ed25519", b"other");
        let rsa = blob("ssh-rsa", b"rsa");
        let text = format!(
            "# comment\nforge.example,10.0.0.1 ssh-ed25519 {k}\n[forge.example]:2222 ssh-ed25519 {o}\n*.corp.example,!bad.corp.example ssh-ed25519 {k}\nrsa.example ssh-rsa {r}\n",
            k = b64(&key),
            o = b64(&other),
            r = b64(&rsa)
        );
        assert_eq!(check_host_in(&text, "Forge.Example", 22, &key), HostCheck::Known);
        assert_eq!(check_host_in(&text, "forge.example", 2222, &key), HostCheck::Changed);
        assert_eq!(check_host_in(&text, "git.corp.example", 22, &key), HostCheck::Known);
        assert_eq!(check_host_in(&text, "bad.corp.example", 22, &key), HostCheck::Unknown);
        assert_eq!(check_host_in(&text, "new.example", 22, &key), HostCheck::Unknown);
        // Known only with an RSA key: a new key type is asked about.
        assert_eq!(check_host_in(&text, "rsa.example", 22, &key), HostCheck::Unknown);
        let revoked = format!("@revoked * ssh-ed25519 {}\n{text}", b64(&key));
        assert_eq!(check_host_in(&revoked, "forge.example", 22, &key), HostCheck::Revoked);
    }

    #[test]
    fn known_hosts_hashed_names() {
        // `ssh-keygen -H` form: |1|base64(salt)|base64(HMAC-SHA1(salt, name)).
        let salt = b"salt-137-salt-137-12";
        let hash = hmac_sha1(salt, b"forge.example");
        let key = blob("ssh-ed25519", b"key");
        let text = format!("|1|{}|{} ssh-ed25519 {}\n", b64(salt), b64(&hash), b64(&key));
        assert_eq!(check_host_in(&text, "forge.example", 22, &key), HostCheck::Known);
        assert_eq!(check_host_in(&text, "other.example", 22, &key), HostCheck::Unknown);
    }

    #[test]
    fn hmac_sha1_matches_rfc_2202() {
        let mac = hmac_sha1(b"Jefe", b"what do ya want for nothing?");
        let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79");
    }

    #[test]
    fn add_host_appends_and_is_then_known() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("ssh");
        let key_blob = blob("ssh-ed25519", b"k");
        let key = HostKey::from_blob("forge.example", 2222, &key_blob);
        assert_eq!(key.name(), "[forge.example]:2222");
        assert!(key.fingerprint.starts_with("SHA256:"));
        add_host(&dir, &key).unwrap();
        assert_eq!(check_host(&dir, "forge.example", 2222, &key_blob), HostCheck::Known);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(dir.join("known_hosts")).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn detects_encrypted_keys() {
        let openssh = |cipher: &str| {
            let mut bytes = b"openssh-key-v1\0".to_vec();
            bytes.extend_from_slice(&(cipher.len() as u32).to_be_bytes());
            bytes.extend_from_slice(cipher.as_bytes());
            format!("-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n-----END OPENSSH PRIVATE KEY-----\n", b64(&bytes))
        };
        assert_eq!(key_is_encrypted(&openssh("none")), Some(false));
        assert_eq!(key_is_encrypted(&openssh("aes256-ctr")), Some(true));
        assert_eq!(key_is_encrypted("-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n"), Some(true));
        assert_eq!(key_is_encrypted("-----BEGIN RSA PRIVATE KEY-----\nMIIB\n"), Some(false));
        assert_eq!(key_is_encrypted("ssh-ed25519 AAAA public"), None);
    }

    #[test]
    fn lfs_authenticate_answer_and_command() {
        let answer = parse_lfs_authenticate(r#"{"href":"https://forge.example/u/n.git/info/lfs","header":{"Authorization":"RemoteAuth x"},"expires_in":137}"#).unwrap();
        assert_eq!(answer.href, "https://forge.example/u/n.git/info/lfs");
        assert_eq!(answer.header.get("Authorization").unwrap(), "RemoteAuth x");
        assert!(parse_lfs_authenticate(r#"{"href":"file:///x"}"#).is_none());
        assert_eq!(lfs_authenticate_command("u/it's.git", "upload"), "git-lfs-authenticate 'u/it'\\''s.git' upload");
    }
}
