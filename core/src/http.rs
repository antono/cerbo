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

/// Body and `Content-Type` of an `http(s)` URL, at most `max_bytes`: a file
/// to store as an attachment.
pub fn fetch_bytes(url: &str, max_bytes: u64) -> Result<(Vec<u8>, Option<String>), String> {
    let scheme = url.split_once("://").map(|(s, _)| s.to_ascii_lowercase());
    if !matches!(scheme.as_deref(), Some("http" | "https")) {
        return Err(format!("Not a web URL: {}", url));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let response = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let bytes = response
        .into_body()
        .into_with_config()
        .limit(max_bytes)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))?;
    Ok((bytes, content_type))
}

/// File extension for the `Content-Type`s a dropped URL usually serves.
fn extension_for(content_type: &str) -> Option<&'static str> {
    let mime = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    Some(match mime.as_str() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "image/bmp" => "bmp",
        "text/html" => "html",
        "text/plain" => "txt",
        "application/pdf" => "pdf",
        _ => return None,
    })
}

/// Name to store a downloaded URL under: its last path segment, decoded and
/// without separators, plus the extension `content_type` implies when the
/// segment lacks it; `fallback` when the URL has no usable segment.
pub fn fetched_file_name(url: &str, content_type: Option<&str>, fallback: &str) -> String {
    let path = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = path.split(['?', '#']).next().unwrap_or("");
    // The first segment is the host.
    let segment = path.split('/').skip(1).filter(|s| !s.is_empty()).last().unwrap_or("");
    let decoded = percent_decode(segment).unwrap_or_else(|_| segment.to_string());
    let cleaned: String = decoded
        .chars()
        .map(|c| if matches!(c, '/' | '\\') || c.is_control() { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim();
    let base = if cleaned.is_empty() || cleaned == "." || cleaned == ".." { fallback } else { cleaned };

    let Some(ext) = content_type.and_then(extension_for) else {
        return base.to_string();
    };
    let current = base.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match current.as_deref() {
        Some(e) if e == ext || (ext == "jpg" && e == "jpeg") => base.to_string(),
        _ => format!("{base}.{ext}"),
    }
}

/// Decode `encodeURIComponent` output: `%XX` escapes to bytes, read as UTF-8.
pub fn percent_decode(encoded: &str) -> Result<String, String> {
    let raw = encoded.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = encoded
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
                .ok_or_else(|| format!("Invalid escape in file name: {}", encoded))?;
            out.push(hex);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| format!("File name is not UTF-8: {}", encoded))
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
