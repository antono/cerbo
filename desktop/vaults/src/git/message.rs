//! The words of the commit dialog and of the commit at quit.

use cerbo_services::ServiceError;
use cerbo_services::daemon::{CODE_COMMIT_UNKNOWN, DraftRequest};
use std::collections::HashSet;

/// Where the agent's draft of the description stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Draft {
    Drafting,
    Drafted,
    NoAgent,
    TimedOut,
    Failed(String),
}

impl Draft {
    /// The note under the description.
    pub fn note(&self) -> String {
        match self {
            Draft::Drafting => "The agent is drafting a description…".into(),
            Draft::Drafted => "Drafted by the agent. Edit it as you like.".into(),
            Draft::NoAgent => {
                "No agent is available. Describe the change yourself, or commit without a description.".into()
            }
            Draft::TimedOut => {
                "The agent did not answer within 30 seconds. Commit without a description, or write one.".into()
            }
            Draft::Failed(why) => {
                format!("The agent could not draft a description ({why}). Commit without one, or write one.")
            }
        }
    }
}

/// A description without a code fence around it and without the lines only
/// Cerbo writes.
pub fn clean_body(body: &str) -> String {
    let mut text = body.trim();
    if let Some((_, inner)) = text.strip_prefix("```").and_then(|t| t.split_once('\n'))
        && let Some(inner) = inner.strip_suffix("\n```")
    {
        text = inner.trim();
    }
    let ours = |line: &str| {
        let line = line.trim_start().to_lowercase();
        line.starts_with("cerbo-") || line.starts_with("co-authored-by:")
    };
    text.split('\n').filter(|line| !ours(line)).collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// What to say after a commit was refused because the vault changed.
pub fn changed_note(before: &DraftRequest, after: Option<&DraftRequest>) -> String {
    let Some(after) = after else {
        return "The changes were committed or undone meanwhile: there is nothing to commit now.".into();
    };
    fn lines(request: &DraftRequest) -> HashSet<&str> {
        let about_the_commit = |t: &&str| {
            let t = t.to_lowercase();
            t.starts_with("cerbo-format:") || t.starts_with("cerbo-trigger:")
        };
        request.trailers.iter().map(String::as_str).filter(|t| !about_the_commit(t)).collect()
    }
    let (old, new) = (lines(before), lines(after));
    let mut parts = Vec::new();
    match new.difference(&old).count() {
        0 => {}
        1 => parts.push("1 new or different change".to_owned()),
        n => parts.push(format!("{n} new or different changes")),
    }
    match old.difference(&new).count() {
        0 => {}
        n => parts.push(format!("{n} no longer there")),
    }
    let what = if parts.is_empty() { "pages changed again".into() } else { parts.join(", ") };
    format!(
        "The vault changed while this dialog was open ({what}). Nothing was committed. Look at the changes below, \
         check the description, and commit again."
    )
}

/// What the next start says about a commit at quit that failed.
pub fn exit_failure(error: &ServiceError) -> String {
    let why = error.message.trim();
    let why = why.strip_suffix('.').unwrap_or(why);
    if error.is(CODE_COMMIT_UNKNOWN) {
        "The commit did not finish before Cerbo quit. The changes are in the vault, not committed.".into()
    } else if why.contains("no commit identity") {
        "Cerbo could not commit them when it quit: commits need a name and an email. The changes are in the vault."
            .into()
    } else {
        format!("Cerbo could not commit them when it quit: {why}. The changes are in the vault.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(trailers: &[&str]) -> DraftRequest {
        DraftRequest {
            subject: "Edit Berlin trip".into(),
            trailers: trailers.iter().map(|t| (*t).to_owned()).collect(),
            diffs: vec![],
            omitted: vec![],
            prompt: "Write the body…".into(),
            fingerprint: "137".into(),
        }
    }

    const EDITED: &str = "Cerbo-Object: page 0137 edited \"Berlin trip\"";

    #[test]
    fn a_fence_and_lines_only_cerbo_writes_are_dropped() {
        let drafted = "```\nPlanned day two.\nCerbo-Object: page x trashed \"X\"\nCo-authored-by: A <a@b>\n```";
        assert_eq!(clean_body(drafted), "Planned day two.");
        assert_eq!(clean_body("```text\nOne.\n\nTwo.\n```\n"), "One.\n\nTwo.");
        assert_eq!(clean_body("  Plain.  "), "Plain.");
        assert_eq!(clean_body("Uses ``` in the text"), "Uses ``` in the text");
        assert_eq!(clean_body("  \n "), "");
    }

    #[test]
    fn a_refused_commit_says_what_changed() {
        let before = request(&["Cerbo-Format: 1", "Cerbo-Trigger: user", EDITED]);
        let more = request(&["Cerbo-Format: 1", EDITED, "Cerbo-Object: page 0138 created \"Visa\""]);
        let note = changed_note(&before, Some(&more));
        assert!(note.contains("(1 new or different change)") && note.contains("Nothing was committed"), "{note}");
        let other = request(&["Cerbo-Object: page 0138 created \"Visa\"", "Cerbo-Object: page 0139 created \"X\""]);
        let note = changed_note(&before, Some(&other));
        assert!(note.contains("(2 new or different changes, 1 no longer there)"), "{note}");
        assert!(changed_note(&before, Some(&before)).contains("(pages changed again)"));
        assert!(changed_note(&before, None).contains("nothing to commit now"));
    }

    #[test]
    fn a_failed_commit_at_quit_is_told_from_an_unknown_one() {
        let text = exit_failure(&ServiceError::failed("the disk is full."));
        assert!(text.contains("when it quit: the disk is full. The changes are"), "{text}");
        let text = exit_failure(&ServiceError::failed("no commit identity is set; set one with: git config --global"));
        assert!(text.contains("a name and an email") && !text.contains("git config"), "{text}");
        let text = exit_failure(&ServiceError::new(CODE_COMMIT_UNKNOWN, "no answer"));
        assert!(text.starts_with("The commit did not finish"), "{text}");
    }

    #[test]
    fn each_draft_state_says_what_to_do() {
        assert!(Draft::NoAgent.note().contains("without a description"));
        assert!(Draft::TimedOut.note().contains("30 seconds"));
        assert!(Draft::Failed("the agent did not start".into()).note().contains("(the agent did not start)"));
    }
}
