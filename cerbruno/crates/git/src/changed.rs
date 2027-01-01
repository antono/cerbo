//! Objects with changes, as the daemon names them in the status and in
//! commits.

use cerbo_core::object::ObjectType;
use cerbruno_shell::icons;
use rune::Icon;
use serde_json::Value;

use crate::json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub uuid: String,
    pub kind: ObjectType,
    pub title: String,
    /// `created`, `edited`, `renamed`, ...
    pub changes: Vec<String>,
}

/// A file of the vault that belongs to no object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub change: String,
}

/// Both lists of a status or a commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub objects: Vec<Changed>,
    pub files: Vec<ChangedFile>,
}

impl Changes {
    pub fn read(v: &Value) -> Changes {
        let objects = json::list(v, "objects").map(|o| Changed {
            uuid: json::text(o, "uuid"),
            kind: kind(&json::text(o, "kind")),
            title: json::text(o, "title"),
            changes: json::texts(o, "changes"),
        });
        let files = json::list(v, "files").map(|f| ChangedFile {
            path: json::text(f, "path"),
            change: json::maybe(f, "change").unwrap_or_else(|| "changed".into()),
        });
        Changes {
            objects: objects.collect(),
            files: files.collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.objects.len() + self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Git calls every note a page.
fn kind(name: &str) -> ObjectType {
    let types = ObjectType::table().into_iter().map(|t| t.object_type);
    types
        .into_iter()
        .find(|t| t.as_str().eq_ignore_ascii_case(name))
        .unwrap_or(ObjectType::Note)
}

/// What to do with an object whose changes are discarded.
pub struct Plan {
    pub text: String,
    pub yes: &'static str,
}

impl Changed {
    pub fn has(&self, change: &str) -> bool {
        self.changes.iter().any(|c| c == change)
    }

    /// `edited, renamed`
    pub fn words(&self) -> String {
        if self.changes.is_empty() {
            "changed".into()
        } else {
            self.changes.join(", ")
        }
    }

    pub fn icon(&self) -> &'static Icon {
        icons::of(self.kind)
    }

    /// Whether its text was changed and can be compared.
    pub fn has_text_change(&self) -> bool {
        self.kind.diffable() && (self.has("created") || self.has("edited"))
    }

    /// An object that is new and in the trash already has nothing to go back to.
    pub fn can_be_discarded(&self) -> bool {
        !(self.has("created") && self.has("trashed"))
    }

    pub fn plan(&self) -> Plan {
        let what = self.kind.label().to_lowercase();
        if self.has("created") {
            Plan {
                text: format!(
                    "This {what} was created after the last commit. It will be moved to the \
                     trash, where it can be restored."
                ),
                yes: "Move to trash",
            }
        } else if self.has("trashed") || self.has("deleted") {
            Plan {
                text: format!(
                    "This {what} will come back as the last commit has it. Changes made to it \
                     since then will be lost. This cannot be undone."
                ),
                yes: "Bring back",
            }
        } else if self.has("restored") {
            Plan {
                text: format!(
                    "The last commit has this {what} in the trash. It will be moved back there, \
                     and changes made to it since then will be lost. This cannot be undone."
                ),
                yes: "Discard changes",
            }
        } else {
            Plan {
                text: format!(
                    "The {what} will go back to the last commit. Its uncommitted changes will be \
                     lost. This cannot be undone."
                ),
                yes: "Discard changes",
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(kind: ObjectType, changes: &[&str]) -> Changed {
        Changed {
            uuid: "137".into(),
            kind,
            title: "Plans".into(),
            changes: changes.iter().map(|c| (*c).to_owned()).collect(),
        }
    }

    #[test]
    fn a_kind_is_known_by_its_name() {
        assert_eq!(kind("page"), ObjectType::Note);
        assert_eq!(kind("database"), ObjectType::Database);
        assert_eq!(kind("ontology"), ObjectType::Ontology);
    }

    #[test]
    fn only_a_changed_text_can_be_compared() {
        assert!(changed(ObjectType::Note, &["edited"]).has_text_change());
        assert!(changed(ObjectType::Note, &["created"]).has_text_change());
        assert!(!changed(ObjectType::Note, &["renamed"]).has_text_change());
        assert!(!changed(ObjectType::Attachment, &["created"]).has_text_change());
    }

    #[test]
    fn discarding_says_what_happens() {
        let plan = |changes: &[&str]| changed(ObjectType::Note, changes).plan();
        assert_eq!(plan(&["created"]).yes, "Move to trash");
        assert_eq!(plan(&["trashed"]).yes, "Bring back");
        assert_eq!(plan(&["edited", "deleted"]).yes, "Bring back");
        let restored = plan(&["restored"]);
        assert!(restored.text.starts_with("The last commit has this note"));
        assert!(plan(&["edited"]).text.contains("will go back"));
        assert!(!changed(ObjectType::Note, &["created", "trashed"]).can_be_discarded());
        assert!(changed(ObjectType::Note, &["trashed"]).can_be_discarded());
    }
}
