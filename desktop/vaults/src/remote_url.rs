//! Which kind a remote's URL is, and the same repository's URL in the other
//! form:
//!
//! ```text
//! https://host[:port]/owner/repo.git  <->  git@host:owner/repo.git
//! ssh://[user@]host[:port]/owner/repo.git  ->  https://host/owner/repo.git
//! ```

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteKind {
    Https,
    Ssh,
}

impl RemoteKind {
    pub fn example(self) -> &'static str {
        match self {
            RemoteKind::Https => "https://forge.example/you/notes.git",
            RemoteKind::Ssh => "git@forge.example:you/notes.git",
        }
    }
}

/// The scheme in lower case, and what follows `://`.
fn scheme(url: &str) -> Option<(String, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let known = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
    known.then(|| (scheme.to_ascii_lowercase(), rest))
}

fn is_ssh(scheme: &str) -> bool {
    matches!(scheme, "ssh" | "git+ssh" | "ssh+git")
}

/// `host` or `[host]` at the start, without its brackets, and the rest.
fn host(text: &str) -> Option<(&str, &str)> {
    if let Some(inner) = text.strip_prefix('[') {
        let end = inner.find(']').filter(|e| *e > 0)?;
        return Some((&inner[..end], &inner[end + 1..]));
    }
    let end = text.find(['/', ':']).unwrap_or(text.len());
    let host = &text[..end];
    (!host.is_empty() && !host.contains(char::is_whitespace)).then_some((host, &text[end..]))
}

/// Host and path of `user@host:path`.
fn scp_like(url: &str) -> Option<(&str, &str)> {
    let (user, rest) = url.split_once('@')?;
    if user.is_empty() || user.contains(|c: char| "/:".contains(c) || c.is_whitespace()) {
        return None;
    }
    let (host, rest) = host(rest)?;
    let path = rest.strip_prefix(':')?;
    (!path.is_empty() && !path.starts_with("//")).then_some((host, path))
}

/// `None` for an empty text and for one that is neither, such as a local path.
pub fn remote_kind(url: &str) -> Option<RemoteKind> {
    let url = url.trim();
    match scheme(url) {
        Some((s, _)) if s == "http" || s == "https" => Some(RemoteKind::Https),
        Some((s, _)) if is_ssh(&s) => Some(RemoteKind::Ssh),
        _ => scp_like(url).map(|_| RemoteKind::Ssh),
    }
}

/// Host and repository path.
fn parts(url: &str) -> Option<(&str, &str)> {
    let url = url.trim();
    let (host, path) = match scheme(url) {
        None => scp_like(url)?,
        Some(_) => {
            remote_kind(url)?;
            let rest = &url[url.find("://")? + 3..];
            let authority = rest.find('/').unwrap_or(rest.len());
            let rest = rest[..authority].rfind('@').map_or(rest, |at| &rest[at + 1..]);
            let (host, rest) = host(rest)?;
            let port = rest.strip_prefix(':').map_or(0, |r| 1 + r.chars().take_while(char::is_ascii_digit).count());
            (host, rest[port..].strip_prefix('/')?)
        }
    };
    let path = path.trim_start_matches('/');
    (!path.is_empty()).then_some((host, path))
}

/// The URL in the form of `kind`; a text of no known form stays as it is.
pub fn convert_remote(url: &str, kind: RemoteKind) -> String {
    if remote_kind(url) == Some(kind) {
        return url.into();
    }
    let Some((host, path)) = parts(url) else { return url.into() };
    let host = if host.contains(':') { format!("[{host}]") } else { host.into() };
    match kind {
        RemoteKind::Https => format!("https://{host}/{path}"),
        RemoteKind::Ssh => format!("git@{host}:{path}"),
    }
}

/// What the person can mend before anything is sent. A URL with a secret in it
/// is never repeated.
pub fn url_problem(url: &str) -> Option<String> {
    let (scheme, rest) = scheme(url.trim())?;
    let authority = rest.split('/').next().unwrap_or_default();
    let user = authority.rsplit_once('@').map(|(user, _)| user)?;
    if !is_ssh(&scheme) {
        return Some(
            "Remove the user name or token from the URL; Cerbo asks for credentials and keeps them in the system \
             credential store."
                .into(),
        );
    }
    user.contains(':').then(|| "Remove the password from the URL; Cerbo signs in with your SSH key.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use RemoteKind::{Https, Ssh};

    #[test]
    fn detects_the_kind() {
        assert_eq!(remote_kind("https://forge.example/u/notes.git"), Some(Https));
        assert_eq!(remote_kind("  HTTP://127.0.0.1:137/vault.git "), Some(Https));
        assert_eq!(remote_kind("git@forge.example:u/notes.git"), Some(Ssh));
        assert_eq!(remote_kind("ssh://git@forge.example:2222/u/notes.git"), Some(Ssh));
        assert_eq!(remote_kind("git+ssh://forge.example/u/notes.git"), Some(Ssh));
        for other in ["", "   ", "/srv/git/notes.git", "notes:2024", "forge.example/u/notes", "file:///srv/n.git"] {
            assert_eq!(remote_kind(other), None, "{other}");
        }
    }

    #[test]
    fn rewrites_the_url_and_back() {
        let https = "https://forge.example/u/notes.git";
        assert_eq!(convert_remote(https, Ssh), "git@forge.example:u/notes.git");
        assert_eq!(convert_remote("git@forge.example:u/notes.git", Https), https);
        assert_eq!(convert_remote("ssh://git@forge.example:2222/u/notes.git", Https), https);
        assert_eq!(convert_remote("ssh://forge.example/u/notes.git", Https), https);
        assert_eq!(convert_remote("https://forge.example:8443/u/notes.git", Ssh), "git@forge.example:u/notes.git");
        assert_eq!(convert_remote("https://[::1]/u/notes.git", Ssh), "git@[::1]:u/notes.git");
        assert_eq!(convert_remote("git@[::1]:u/notes.git", Https), "https://[::1]/u/notes.git");
        for (same, kind) in [("git@forge.example:u/n.git", Ssh), (https, Https), ("/srv/git/n.git", Ssh), ("", Https)] {
            assert_eq!(convert_remote(same, kind), same);
        }
    }

    #[test]
    fn refuses_secrets_without_repeating_them() {
        assert_eq!(url_problem("https://forge.example/u/notes.git"), None);
        assert_eq!(url_problem("/srv/git/notes.git"), None);
        assert_eq!(url_problem("git@forge.example:u/notes.git"), None);
        assert_eq!(url_problem("ssh://git@forge.example:2222/u/notes.git"), None);
        let problem = url_problem("ssh://git:pw137@forge.example/u/notes.git").unwrap();
        assert!(problem.contains("password") && !problem.contains("pw137"));
        let problem = url_problem("https://ann:tok137@forge.example/u/notes.git").unwrap();
        assert!(problem.contains("token") && !problem.contains("tok137"));
    }
}
