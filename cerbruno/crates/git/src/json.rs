//! Reads the answers of the daemon.

use serde_json::Value;

/// `""` when it is not there.
pub fn text(v: &Value, key: &str) -> String {
    maybe(v, key).unwrap_or_default()
}

pub fn maybe(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::to_owned)
}

pub fn number(v: &Value, key: &str) -> Option<usize> {
    v[key].as_u64().and_then(|n| usize::try_from(n).ok())
}

pub fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    v[key].as_array().into_iter().flatten()
}

pub fn texts(v: &Value, key: &str) -> Vec<String> {
    list(v, key)
        .filter_map(|t| t.as_str().map(str::to_owned))
        .collect()
}
