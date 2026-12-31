//! What the panel knows and decides, without widgets.

pub mod agents;
pub mod agilo;
pub mod attachments;
pub mod choices;
pub mod compose;
pub mod feed;
pub mod permission;
pub mod queue;
pub mod sessions;
pub mod tools;
pub mod usage;

/// A backend's reason as a sentence: "The agent failed to start."
pub fn sentence(reason: &str) -> String {
    let mut chars = reason.trim().chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let rest = chars.as_str();
    format!("{first}{rest}{}", if rest.ends_with(['.', '!', '?']) || rest.is_empty() { "" } else { "." })
}

#[cfg(test)]
mod tests {
    use super::sentence;

    #[test]
    fn a_reason_becomes_a_sentence() {
        assert_eq!(sentence("cannot read page 137"), "Cannot read page 137.");
        assert_eq!(sentence("ödland. "), "Ödland.");
        assert_eq!(sentence(""), "");
    }
}
