//! The pages of the web views: files made by `bun run build:web-views`, and
//! the address they have inside the program.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// `cerbo-page://app/...` is a file of the pages, `cerbo-page://file/...` a
/// picture of the open vault.
pub const SCHEME: &str = "cerbo-page";
pub const APP: &str = "cerbo-page://app/";
const FILE: &str = "cerbo-page://file/";

/// A page reaches nothing but its own files and what the program answers.
pub const POLICY: &str = "default-src 'none'; script-src cerbo-page://app; style-src cerbo-page://app 'unsafe-inline'; \
    img-src cerbo-page: data:; font-src cerbo-page://app data:; base-uri 'none'; form-action 'none'";

/// Where the pages are: named by the environment, installed beside the
/// program, or built in the checkout.
pub fn folder() -> Option<PathBuf> {
    let named = std::env::var_os("CERBO_WEB_VIEWS").map(PathBuf::from);
    let installed =
        std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("../share/cerbo-gtk/web-views")));
    let built = cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build-web-views"));
    [named, installed, built].into_iter().flatten().find(|folder| folder.is_dir())
}

/// What an address asks for.
#[derive(Debug, PartialEq)]
pub enum Asked {
    /// A file under [`folder`].
    Page(PathBuf),
    /// A file of the vault, which the page got from the program before.
    Picture(String),
}

pub fn asked(uri: &str) -> Option<Asked> {
    let uri = uri.split(['?', '#']).next()?;
    if let Some(path) = uri.strip_prefix(FILE) {
        return Some(Asked::Picture(gtk::glib::Uri::unescape_string(path, None)?.into()));
    }
    let path = uri.strip_prefix(APP)?;
    let plain = |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', '%']);
    path.split('/').all(plain).then(|| Asked::Page(path.into()))
}

pub fn mime(path: &Path) -> Cow<'static, str> {
    let ending = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    match &*ending {
        "html" => "text/html".into(),
        "js" => "text/javascript".into(),
        "css" => "text/css".into(),
        "svg" => "image/svg+xml".into(),
        "woff2" => "font/woff2".into(),
        "jpg" => "image/jpeg".into(),
        other => format!("image/{other}").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_stays_in_its_folder() {
        let page = |path: &str| Some(Asked::Page(path.into()));
        assert_eq!(asked("cerbo-page://app/canvas/index.html?x#y"), page("canvas/index.html"));
        assert_eq!(asked("cerbo-page://file/%2Fv%2Fa%20b.png"), Some(Asked::Picture("/v/a b.png".into())));
        for bad in ["cerbo-page://app/../x", "cerbo-page://app/a/%2e%2e/x", "cerbo-page://app//etc", "https://app/x"] {
            assert_eq!(asked(bad), None, "{bad}");
        }
    }
}
