//! The webview shows the app and nothing else. Whatever asks it to load
//! another address (a link no view handled, a script, a redirect) is refused
//! here, and a web address opens in the system browser instead.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Url, Wry};
use tauri_plugin_opener::OpenerExt;

/// Whether `url` is the app itself: its own protocol, or the dev server
/// (`dev_url`) the app is loaded from while developing.
pub fn stays_in_app(url: &Url, dev_url: Option<&Url>) -> bool {
    match url.scheme() {
        "tauri" | "asset" | "about" | "blob" | "data" => true,
        "http" | "https" => {
            // Android and Windows serve the app from `tauri.localhost`.
            url.host_str() == Some("tauri.localhost")
                || dev_url.is_some_and(|dev| dev.origin() == url.origin())
        }
        _ => false,
    }
}

/// Whether `url` is one the system's default handler opens: web, mail, phone
/// or another registered scheme such as Telegram's `tg:`.
fn opens_outside(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto" | "tel" | "tg")
}

pub fn guard() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("navigation-guard")
        .on_navigation(|webview, url| {
            let app = webview.app_handle();
            if stays_in_app(url, app.config().build.dev_url.as_ref()) {
                return true;
            }
            if opens_outside(url) {
                if let Err(e) = app.opener().open_url(url.as_str(), None::<&str>) {
                    eprintln!("Warning: could not open {url} in the browser: {e}");
                }
            }
            false
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn the_app_itself_stays() {
        let dev = url("http://localhost:1420");
        for own in ["tauri://localhost/", "http://tauri.localhost/", "https://tauri.localhost/x", "about:blank"] {
            assert!(stays_in_app(&url(own), None), "{own}");
        }
        assert!(stays_in_app(&url("http://localhost:1420/page"), Some(&dev)));
    }

    #[test]
    fn web_pages_leave() {
        let dev = url("http://localhost:1420");
        for web in ["https://www.youtube.com/watch?v=137", "http://example.org/", "http://localhost:137/", "mailto:x@example.org", "file:///etc/passwd"] {
            assert!(!stays_in_app(&url(web), Some(&dev)), "{web}");
        }
        assert!(!stays_in_app(&url("http://localhost:1420/"), None));
        assert!(opens_outside(&url("https://www.youtube.com/watch?v=137")));
        assert!(opens_outside(&url("tg://resolve?domain=cerbo")));
        assert!(!opens_outside(&url("file:///etc/passwd")));
    }
}
