//! What the migration dialog says and offers.

use cerbo_core::layout_migration::MigrationCheck;

/// More names than this become "and 137 more".
const NAMES_SHOWN: usize = 5;

/// What git can do around the migration. The person can turn it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitOffer {
    /// The vault is alone in its folder and in no repository.
    CreateRepository,
    /// The vault is its own repository. Migrating without git stays possible
    /// for when git cannot commit.
    CommitAround,
}

impl GitOffer {
    pub fn of(check: &MigrationCheck) -> Option<Self> {
        if check.too_old.is_some() || check.shared() {
            None
        } else if check.own_repo {
            Some(GitOffer::CommitAround)
        } else {
            Some(GitOffer::CreateRepository)
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            GitOffer::CreateRepository => "Create Repository",
            GitOffer::CommitAround => "Commit Before and After",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            GitOffer::CreateRepository => {
                "Cerbo can first create a git repository in the vault folder and commit the vault as it is now, then \
                 commit the migration, so the old layout stays one step back in history."
            }
            GitOffer::CommitAround => {
                "This vault is a git repository: its current state is committed first, then the migration. Without \
                 this nothing is committed."
            }
        }
    }
}

pub fn list_names(names: &[String]) -> String {
    let head = names.iter().take(NAMES_SHOWN).map(String::as_str).collect::<Vec<_>>().join(", ");
    match names.len().saturating_sub(NAMES_SHOWN) {
        0 => head,
        more => format!("{head} and {more} more"),
    }
}

pub fn root_files_text(check: &MigrationCheck) -> String {
    format!(
        "Migration puts these at the vault root: {}. Your pages keep their ids and files.",
        check.root_files.join(", ")
    )
}

/// The warnings for a vault that shares its folder or repository, each with
/// the end of its widget name.
pub fn warnings(check: &MigrationCheck) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    if let Some(repo) = &check.foreign_repo {
        let text =
            format!("This vault is inside the git repository at {}, which Cerbo does not manage.", repo.display());
        found.push(("foreign-repo", text));
    }
    if !check.extra_files.is_empty() {
        let names = list_names(&check.extra_files);
        found.push((
            "extra-files",
            format!("The vault folder also holds files that are not part of the vault: {names}."),
        ));
    }
    if check.foreign_repo.is_some() || (check.own_repo && !check.extra_files.is_empty()) {
        let text = "Commit your work in that repository first: migration moves files and adds new ones at the vault \
                    root.";
        found.push(("commit-first", text.into()));
    }
    if check.shared() {
        let text = "We recommend moving the vault into a folder of its own, so that only vault files sit at its root.";
        found.push(("move-advice", text.into()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check() -> MigrationCheck {
        MigrationCheck {
            path: "/home/me/vault-137".into(),
            foreign_repo: None,
            own_repo: false,
            extra_files: vec![],
            root_files: ["cerbo.toml", "vault/", "trash/", "README.md"].map(String::from).into(),
            resuming: false,
            too_old: None,
        }
    }

    fn kinds(check: &MigrationCheck) -> Vec<&'static str> {
        warnings(check).into_iter().map(|w| w.0).collect()
    }

    #[test]
    fn warns_only_about_a_shared_folder() {
        assert!(warnings(&check()).is_empty());
        assert!(warnings(&MigrationCheck { own_repo: true, ..check() }).is_empty());
        let inside = MigrationCheck { foreign_repo: Some("/home/me/project".into()), ..check() };
        assert_eq!(kinds(&inside), ["foreign-repo", "commit-first", "move-advice"]);
        assert!(warnings(&inside)[0].1.contains("/home/me/project"));
        let root = MigrationCheck { own_repo: true, extra_files: vec!["Cargo.toml".into(), "src".into()], ..check() };
        assert_eq!(kinds(&root), ["extra-files", "commit-first", "move-advice"]);
        assert!(warnings(&root)[0].1.contains("Cargo.toml, src"));
        let beside = MigrationCheck { extra_files: vec!["notes.txt".into()], ..check() };
        assert_eq!(kinds(&beside), ["extra-files", "move-advice"]);
    }

    #[test]
    fn shortens_a_long_list() {
        let names: Vec<String> = ["a", "b", "c", "d", "e", "f", "g"].map(String::from).into();
        assert_eq!(list_names(&names), "a, b, c, d, e and 2 more");
        assert_eq!(list_names(&names[..1]), "a");
        assert!(root_files_text(&check()).contains("cerbo.toml, vault/, trash/, README.md."));
    }

    #[test]
    fn offers_git_only_to_a_vault_of_its_own() {
        assert_eq!(GitOffer::of(&check()), Some(GitOffer::CreateRepository));
        assert_eq!(GitOffer::of(&MigrationCheck { own_repo: true, ..check() }), Some(GitOffer::CommitAround));
        for other in [
            MigrationCheck { foreign_repo: Some("/home/me/project".into()), ..check() },
            MigrationCheck { extra_files: vec!["notes.txt".into()], ..check() },
            MigrationCheck { too_old: Some("it is too old".into()), ..check() },
            MigrationCheck { too_old: Some("it is too old".into()), own_repo: true, ..check() },
        ] {
            assert_eq!(GitOffer::of(&other), None);
        }
    }
}
