//! The address of a git remote, and a field for it that knows both forms.

use cerbruno_shell::{Shell, widgets};
use rune::{El, TextEdit, Tx, row};
use rune_kit::{Kit, SegmentedControl};

use crate::parts;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Https,
    Ssh,
}

impl Kind {
    pub fn example(self) -> &'static str {
        match self {
            Kind::Https => "https://forge.example/you/notes.git",
            Kind::Ssh => "git@forge.example:you/notes.git",
        }
    }
}

struct Address {
    kind: Kind,
    /// Without the port and the brackets of an IPv6 address.
    host: String,
    /// The host and its port, as they are in the address.
    server: String,
    path: String,
}

/// `None` for what is neither an https nor an SSH address, such as a folder.
fn parse(url: &str) -> Option<Address> {
    let url = url.trim();
    if let Some((scheme, rest)) = url.split_once("://") {
        let kind = match scheme.to_lowercase().as_str() {
            "http" | "https" => Kind::Https,
            "ssh" | "git+ssh" | "ssh+git" => Kind::Ssh,
            _ => return None,
        };
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        return Some(Address {
            kind,
            host: without_port(host).to_owned(),
            server: host.to_owned(),
            path: path.trim_start_matches('/').to_owned(),
        });
    }
    // git@host:path
    let (user, rest) = url.split_once('@')?;
    let (host, path) = match rest.strip_prefix('[') {
        Some(rest) => rest.split_once("]:")?,
        None => rest.split_once(':')?,
    };
    let odd = |part: &str| part.is_empty() || part.contains(['/', ' ']);
    if odd(user) || odd(host) || path.is_empty() {
        return None;
    }
    Some(Address {
        kind: Kind::Ssh,
        host: host.to_owned(),
        server: host.to_owned(),
        path: path.trim_start_matches('/').to_owned(),
    })
}

/// The host without its port and without the brackets of an IPv6 address.
fn without_port(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest);
    }
    host.split(':').next().unwrap_or(host)
}

pub(crate) fn kind(url: &str) -> Option<Kind> {
    parse(url).map(|a| a.kind)
}

/// The server for a question about it. With its port: another one may be
/// another server.
pub(crate) fn host(url: &str) -> String {
    parse(url).map(|a| a.server).unwrap_or_default()
}

/// The same repository in the other form. User and port are left out, as they
/// differ between the two. Anything else stays as it is.
pub(crate) fn convert(url: &str, to: Kind) -> String {
    match parse(url) {
        Some(address) if address.kind != to && !address.path.is_empty() => {
            let host = if address.host.contains(':') {
                format!("[{}]", address.host)
            } else {
                address.host
            };
            match to {
                Kind::Ssh => format!("git@{host}:{}", address.path),
                Kind::Https => format!("https://{host}/{}", address.path),
            }
        }
        _ => url.to_owned(),
    }
}

/// An address the person types, with a switch between its two forms.
#[derive(Default)]
pub(crate) struct Remote {
    pub url: TextEdit,
    /// The form the person chose while the address does not show one.
    chosen: Kind,
}

impl Remote {
    pub fn new(url: &str) -> Remote {
        Remote {
            url: TextEdit::new(url),
            chosen: Kind::default(),
        }
    }

    pub fn kind(&self) -> Kind {
        kind(&self.url.text_with_preedit()).unwrap_or(self.chosen)
    }

    fn choose(&mut self, kind: Kind) {
        self.chosen = kind;
        self.url = TextEdit::new(convert(&self.url.text_with_preedit(), kind));
    }

    /// The field, with its switch before it, or above it without the room.
    pub fn field(&self, look: Look, k: &Kit) -> El {
        let Look {
            key,
            label,
            disabled,
            invalid,
            of,
            changed,
            submit,
        } = look;
        let kinds = [Kind::Https, Kind::Ssh];
        let current = kinds.iter().position(|kind| *kind == self.kind());
        let switch = SegmentedControl::new(&["HTTPS", "SSH"], current)
            .key(format!("{key}-kind"))
            .label("Kind of address")
            .segment_key(0, format!("{key}-https"))
            .segment_key(1, format!("{key}-ssh"))
            .aria_disabled(disabled)
            // The width is that of `fit`; only the height counts.
            .segment_size(44.0, widgets::target(k, 28.0))
            .fit()
            .on_pick(move |s: &mut Shell, i, tx: &mut Tx| {
                if let Some(remote) = of(s).filter(|_| !disabled) {
                    remote.choose(kinds[i]);
                    changed(s, tx);
                }
            })
            .build(k);
        let input = parts::input(&self.url, label)
            .placeholder(self.kind().example())
            .disabled(disabled)
            .invalid(invalid)
            .autofocus()
            .on_edit_opt(move |s: &mut Shell| of(s).map(|r| &mut r.url))
            .on_change(changed)
            .on_submit(submit)
            .build(k)
            .key(key);
        row()
            .w_full()
            .flex_wrap()
            .gap(8.0)
            .center_y()
            .child(switch)
            .child(input.grow(1.0).min_w(200.0))
    }
}

pub(crate) struct Look {
    pub key: &'static str,
    pub label: &'static str,
    pub disabled: bool,
    pub invalid: bool,
    /// Finds this remote again in the state.
    pub of: fn(&mut Shell) -> Option<&mut Remote>,
    /// The address is another one now.
    pub changed: fn(&mut Shell, &mut Tx),
    /// Enter was pressed.
    pub submit: fn(&mut Shell, &mut Tx),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_an_address() {
        assert_eq!(
            kind("https://forge.example/you/notes.git"),
            Some(Kind::Https)
        );
        assert_eq!(kind(" HTTP://forge.example/x "), Some(Kind::Https));
        assert_eq!(
            kind("ssh://git@forge.example:137/you/notes.git"),
            Some(Kind::Ssh)
        );
        assert_eq!(kind("git@forge.example:you/notes.git"), Some(Kind::Ssh));
        assert_eq!(kind("/srv/notes.git"), None);
        assert_eq!(kind("git@forge"), None);
        assert_eq!(kind(""), None);
    }

    #[test]
    fn an_address_is_rewritten_into_the_other_form() {
        let ssh = |url: &str| convert(url, Kind::Ssh);
        let https = |url: &str| convert(url, Kind::Https);
        assert_eq!(
            ssh("https://person@forge.example:8443/you/notes.git"),
            "git@forge.example:you/notes.git"
        );
        assert_eq!(
            https("ssh://git@forge.example:137/you/notes.git"),
            "https://forge.example/you/notes.git"
        );
        assert_eq!(
            https("git@[2001:db8::137]:you/notes.git"),
            "https://[2001:db8::137]/you/notes.git"
        );
        assert_eq!(
            ssh("https://[2001:db8::137]:8443/you/notes.git"),
            "git@[2001:db8::137]:you/notes.git"
        );
        // Already right, or not understood.
        assert_eq!(ssh("person@forge.example:x"), "person@forge.example:x");
        assert_eq!(ssh("/srv/notes.git"), "/srv/notes.git");
        assert_eq!(ssh("https://forge"), "https://forge");
    }

    #[test]
    fn the_host_is_what_a_question_names() {
        let url = "https://person@forge.example:8443/x";
        assert_eq!(host(url), "forge.example:8443");
        assert_eq!(host("https://forge.example/x"), "forge.example");
        assert_eq!(host("git@forge.example:x"), "forge.example");
        assert_eq!(host("/srv/x"), "");
    }
}
