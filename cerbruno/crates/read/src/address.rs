//! Where a link leads.

use cerbo_core::uri;

const ASSETS: &str = "assets/";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Address {
    /// An object of the open vault.
    Object(String),
    /// An object of another vault.
    Foreign { vault: String, uuid: String },
    /// A file in the page's own folder.
    Asset(String),
    /// `#heading`, without the `#`.
    Heading(String),
    /// For the browser, the mail program and the like.
    Outside(String),
    /// Something cerbruno never follows, such as `file:`.
    Nothing,
}

impl Address {
    /// What `href` means in the vault with the id `vault`.
    pub fn of(href: &str, vault: &str) -> Address {
        let href = href.trim();
        if let Some(name) = asset_name(href) {
            return Address::Asset(name);
        }
        if let Some(heading) = href.strip_prefix('#') {
            return Address::Heading(decode(heading));
        }
        if let Some(object) = uri::parse_object(href) {
            return match object.vault {
                Some(other) if !other.eq_ignore_ascii_case(vault) => Address::Foreign {
                    vault: other,
                    uuid: object.uuid,
                },
                _ => Address::Object(object.uuid),
            };
        }
        if is_outside(href) {
            return Address::Outside(href.to_owned());
        }
        Address::Nothing
    }
}

/// Whether another program opens it.
fn is_outside(href: &str) -> bool {
    let schemes = ["http", "https", "mailto", "tel", "tg"];
    href.split_once(':')
        .is_some_and(|(scheme, _)| schemes.iter().any(|s| scheme.eq_ignore_ascii_case(s)))
}

/// The address for the popover; nothing for a file of the page, whose name
/// says enough.
pub fn shown(href: &str) -> Option<&str> {
    let href = href.trim();
    (!href.is_empty() && href != "#" && asset_name(href).is_none()).then_some(href)
}

fn asset_name(href: &str) -> Option<String> {
    let path = href.strip_prefix("./").unwrap_or(href);
    path.strip_prefix(ASSETS).map(decode)
}

/// The text behind `%20` and the like; `text` itself when that is no UTF-8.
fn decode(text: &str) -> String {
    let hex = |at: usize| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while let Some(&byte) = text.as_bytes().get(at) {
        match hex(at + 1).filter(|_| byte == b'%') {
            Some(decoded) => {
                out.push(decoded);
                at += 3;
            }
            None => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VAULT: &str = "00000000-0000-4000-8000-000000000001";
    const OTHER: &str = "00000000-0000-4000-8000-000000000002";
    const ID: &str = "00000000-0000-4000-8000-000000000137";

    #[test]
    fn objects_of_this_vault_and_of_others() {
        let own = Address::Object(ID.into());
        assert_eq!(Address::of(&format!("cerbo:///{ID}"), VAULT), own);
        assert_eq!(Address::of(&format!("cerbo://{VAULT}/{ID}"), VAULT), own);
        assert_eq!(
            Address::of(&format!("cerbo://{OTHER}/{ID}"), VAULT),
            Address::Foreign {
                vault: OTHER.into(),
                uuid: ID.into()
            }
        );
    }

    #[test]
    fn what_is_no_uuid_leads_nowhere() {
        for href in [
            "cerbo:///../../etc/passwd",
            "cerbo:///137",
            "file:///etc/passwd",
            "",
        ] {
            assert_eq!(Address::of(href, VAULT), Address::Nothing, "{href}");
        }
    }

    #[test]
    fn a_file_name_keeps_every_letter() {
        for (href, name) in [
            ("./assets/a%20b.png", "a b.png"),
            ("assets/100%25%20C++%20(%C3%A9).png", "100% C++ (é).png"),
            ("assets/100%.png", "100%.png"),
        ] {
            assert_eq!(Address::of(href, VAULT), Address::Asset(name.into()));
            assert_eq!(shown(href), None);
        }
    }

    #[test]
    fn only_these_schemes_leave_the_app() {
        for href in [
            "https://x.test",
            "HTTP://x.test",
            "mailto:a@x.test",
            "tel:137",
            "tg:x",
        ] {
            assert_eq!(Address::of(href, VAULT), Address::Outside(href.into()));
        }
        assert_eq!(Address::of("javascript:x", VAULT), Address::Nothing);
    }
}
