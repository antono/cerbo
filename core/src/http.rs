//! Fetching a text resource over http or https: ontology files and the
//! vocabularies `cerbo init` bundles. In process, with ureq: there is no
//! `curl` to run on Android.

use std::time::Duration;

/// The body of `url` as text. Only http and https addresses (ureq follows
/// redirects and knows no other scheme, so a redirect cannot reach a local
/// file); an error status, a body over `max_bytes`, a fetch over `timeout` or
/// a body that is not UTF-8 is an error.
pub fn fetch_text(url: &str, max_bytes: u64, timeout: Duration) -> Result<String, String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!("only http and https addresses can be fetched, not {url:?}"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into();
    let mut response = agent.get(url).call().map_err(|e| format!("cannot fetch {url}: {e}"))?;
    response
        .body_mut()
        .with_config()
        .limit(max_bytes)
        .read_to_string()
        .map_err(|e| format!("cannot read {url}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serves one HTTP response with `status` and `body` on a local port.
    fn serve_once(status: &str, body: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status.to_string();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        });
        format!("http://{addr}/vocab.ttl")
    }

    const SECOND: Duration = Duration::from_secs(5);

    #[test]
    fn fetches_the_body_as_text() {
        let url = serve_once("200 OK", "@prefix ex: <http://example.org/> . # 137".as_bytes());
        assert_eq!(fetch_text(&url, 1024, SECOND).unwrap(), "@prefix ex: <http://example.org/> . # 137");
    }

    #[test]
    fn an_error_status_is_an_error() {
        let url = serve_once("404 Not Found", b"missing");
        assert!(fetch_text(&url, 1024, SECOND).unwrap_err().contains("404"));
    }

    #[test]
    fn a_body_over_the_limit_is_an_error() {
        let url = serve_once("200 OK", &[b'x'; 2048]);
        assert!(fetch_text(&url, 1024, SECOND).is_err());
    }

    #[test]
    fn other_schemes_are_refused_before_any_request() {
        let err = fetch_text("file:///etc/passwd", 1024, SECOND).unwrap_err();
        assert!(err.contains("only http and https"), "{err}");
    }
}
