//! What must be decided before a vault can open: its folder is renamed, its
//! layout is brought up to date, or its files are fetched.

use std::time::Duration;

use cerbo_core::git::{self, git2, migrate::GitMigrationOutcome};
use cerbo_core::layout_migration::{self, MigrationCheck, Outcome};
use cerbo_core::rpc::Call;
use cerbo_core::vault::{self, Vault};
use cerbo_core::vault_move;
use cerbruno_backend::{FolderRename, Gate, NotFetched, Notice};
use cerbruno_shell::{Backend, Lane, Shell, SignInPurpose, Toast, ToastKind, widgets};
use rune::{Cx, El, Key, KeyEvent, Tx, col};
use rune_kit::{Checkbox, Kit, KitCx};

use crate::sign_in::{self, Answers, Asked};
use crate::{identity, list, moving, parts};

/// How long the daemon may fetch.
const FETCHING: Duration = Duration::from_secs(600);
/// How many foreign files a warning names.
const FILES: usize = 5;

/// The question of [`Shell::gate`] while it is on screen.
#[derive(Default)]
pub(crate) struct Question {
    /// The vault it is about.
    vault: Option<String>,
    busy: Option<Step>,
    /// The person read the warnings of a migration.
    read: bool,
    error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Rename,
    Migrate,
    /// With a commit before and after.
    MigrateInGit,
    Fetch,
}

/// The shell tells nobody that a vault waits, so look.
pub(crate) fn tick(s: &mut Shell, tx: &mut Tx) -> bool {
    let vault = s.gate().map(|(vault, _)| vault.id.clone());
    let shown = &s.get::<Question>().vault;
    if *shown == vault {
        return false;
    }
    match (shown.is_some(), vault.is_some()) {
        (false, true) => {
            s.close_dialogs(tx);
            s.blocking_modal(true);
        }
        (true, false) => s.blocking_modal(false),
        _ => {}
    }
    s.insert(Question {
        vault,
        ..Question::default()
    });
    true
}

fn is_busy(s: &Shell) -> bool {
    s.get::<Question>().busy.is_some()
}

/// Nothing changes, and what was open before stays open.
fn cancel(s: &mut Shell, tx: &mut Tx) {
    if is_busy(s) || identity::is_open(s) {
        return;
    }
    s.close_gate();
    if s.vault().is_none() {
        s.close_vault(tx);
    }
}

/// The way is free: open the vault after all, and in it what was asked for.
fn go_on(s: &mut Shell, id: String, tx: &mut Tx) {
    list::reload(s);
    s.open_vault(id, None, tx);
    // Only now: opening remembers what was asked for as long as the gate is
    // there. The vault may come back with another question.
    s.close_gate();
    s.get_mut::<Question>().vault = None;
    s.blocking_modal(false);
}

/// Run `work` and go on with the vault whose id it answers.
fn run(
    s: &mut Shell,
    step: Step,
    work: impl FnOnce(&Backend) -> Result<String, String> + Send + 'static,
) {
    let question = s.get_mut::<Question>();
    question.busy = Some(step);
    question.error = None;
    s.spawn(Lane::Free, work, |s, result, tx| match result {
        Ok(id) => go_on(s, id, tx),
        Err(e) => failed(s, e),
    });
}

fn failed(s: &mut Shell, why: String) {
    let question = s.get_mut::<Question>();
    question.busy = None;
    question.error = Some(why);
    // A move may have stopped half way.
    moving::look(s);
}

/// The main button, which Enter presses too.
fn main_step(s: &mut Shell, _: &mut Tx) {
    if is_busy(s) || identity::is_open(s) {
        return;
    }
    match s.gate().cloned() {
        Some((vault, Gate::RenameFolder(rename))) => rename_folder(s, vault.id, rename),
        Some((_, Gate::Migrate(check))) => migrate(s, in_git(&check).is_some()),
        Some((vault, Gate::NotFetched(gate))) => fetch(s, vault.id, gate, Answers::default()),
        _ => {}
    }
}

fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let enter = ev.key == Key::Enter;
    if enter {
        main_step(s, tx);
    }
    enter
}

// Renaming the folder.

fn rename_folder(s: &mut Shell, id: String, rename: FolderRename) {
    run(s, Step::Rename, move |b| {
        let close = |id: &str, _: &std::path::Path| moving::close_in_daemon(b.dirs(), id);
        vault_move::move_vault(b.dirs(), &id, Some(&rename.to), close)?;
        Ok(id)
    });
}

// Bringing the layout up to date.

/// The label of the button that also commits, where Cerbo may commit.
fn in_git(check: &MigrationCheck) -> Option<&'static str> {
    if check.too_old.is_some() || check.shared() {
        None
    } else if check.own_repo {
        Some("Commit and migrate")
    } else {
        Some("Create repository and migrate")
    }
}

fn may_migrate(s: &Shell) -> bool {
    match s.gate() {
        Some((_, Gate::Migrate(check))) => {
            check.too_old.is_none() && (!check.shared() || s.get::<Question>().read)
        }
        _ => false,
    }
}

fn migrate(s: &mut Shell, with_git: bool) {
    if is_busy(s) || !may_migrate(s) {
        return;
    }
    let Some(vault) = s.gate().map(|(vault, _)| vault.clone()) else {
        return;
    };
    if with_git {
        identity::ensure(s, "migration", "Save and migrate", move |s, _| {
            run(s, Step::MigrateInGit, move |b| migrated(b, vault, true));
        });
    } else {
        run(s, Step::Migrate, move |b| migrated(b, vault, false));
    }
}

/// `asked` may be a folder that is in no list, given at the start of the app.
fn migrated(b: &Backend, asked: Vault, with_git: bool) -> Result<String, String> {
    let dirs = b.dirs();
    let id = asked.id.clone();
    let vault = vault::registered_with_id(dirs, &id)?.unwrap_or(asked);
    let name = Some(vault.name.as_str());
    // A vault from before there were ids keeps the one it is registered with.
    let known = id.clone();
    let warnings = if with_git {
        let identity = git::cerbo_identity(&dirs.config_dir);
        let identity = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
        match git::migrate::migrate_named(
            &dirs.cache_dir,
            &vault.path,
            name,
            move || known,
            identity,
        )? {
            GitMigrationOutcome::Migrated { report, .. } => report.guide_warnings,
            _ => Vec::new(),
        }
    } else {
        match layout_migration::migrate_named(&dirs.cache_dir, &vault.path, name, move || known)? {
            Outcome::Migrated(report) => report.guide_warnings,
            Outcome::NothingToMigrate => Vec::new(),
        }
    };
    if !warnings.is_empty() {
        b.notify(Notice::Warnings(warnings));
    }
    Ok(id)
}

/// What the person should know before a vault that shares its folder or its
/// repository with other things is migrated.
fn warnings(check: &MigrationCheck) -> Vec<String> {
    if !check.shared() {
        return Vec::new();
    }
    let foreign = check.foreign_repo.as_ref().map(|repo| {
        format!(
            "This vault is inside the git repository at {}, which Cerbo does not manage.",
            repo.display()
        )
    });
    let extra = (!check.extra_files.is_empty()).then(|| {
        format!(
            "The vault folder also holds files that are not part of the vault: {}.",
            list::shorten(&check.extra_files, FILES)
        )
    });
    let commit = (foreign.is_some() || check.own_repo).then(|| {
        "Commit your work in that repository first: migration moves files and adds new ones at the vault root.".to_owned()
    });
    let advice = "We recommend moving the vault into a folder of its own, so that only vault files sit at its root.";
    [foreign, extra, commit, Some(advice.to_owned())]
        .into_iter()
        .flatten()
        .collect()
}

// Fetching the files.

enum Fetched {
    Done { id: String, missing: usize },
    Asked(Asked),
}

fn fetch(s: &mut Shell, id: String, gate: NotFetched, answers: Answers) {
    let question = s.get_mut::<Question>();
    question.busy = Some(Step::Fetch);
    question.error = None;
    let given = answers.clone();
    let job = (id.clone(), gate.clone());
    s.spawn(
        Lane::Free,
        move |b| fetch_now(b, &job.0, &job.1, &given),
        move |s, fetched, tx| match fetched {
            Ok(Fetched::Done { id, missing }) => {
                go_on(s, id, tx);
                if let Some(title) = not_downloaded(missing) {
                    s.toast(Toast {
                        kind: ToastKind::Warning,
                        title,
                        ..Toast::default()
                    });
                }
            }
            Ok(Fetched::Asked(asked)) => {
                let then = move |s: &mut Shell, answers: Result<Answers, String>, _: &mut Tx| {
                    match answers {
                        Ok(answers) => fetch(s, id, gate, answers),
                        Err(why) => failed(s, why),
                    }
                };
                sign_in::ask(s, SignInPurpose::Fetch, asked, answers, then, tx);
            }
            Err(e) => failed(s, e),
        },
    );
}

fn fetch_now(
    b: &Backend,
    id: &str,
    gate: &NotFetched,
    answers: &Answers,
) -> Result<Fetched, String> {
    let ssh = &answers.ssh;
    let call = Call::VaultFetch {
        vault: id.to_owned(),
        auth: answers.auth.clone(),
        ssh: (ssh.passphrase.is_some() || ssh.trust_host.is_some()).then(|| ssh.clone()),
    };
    let answer = match b.daemon().call_slow(call, FETCHING) {
        Ok(answer) => answer,
        Err(e) => {
            return sign_in::of_daemon(e, &address(gate), answers).map(Fetched::Asked);
        }
    };
    // The files brought the id of the vault with them.
    let fetched = answer["vault"].as_str().map(str::to_owned);
    let vaults = b.vaults()?;
    let known = |v: &&Vault| fetched.as_deref() == Some(&v.id);
    let there = |v: &&Vault| v.path == gate.path;
    let vault = vaults.iter().find(known).or(vaults.iter().find(there));
    let missing = answer["not_downloaded"].as_array().map_or(0, Vec::len);
    Ok(Fetched::Done {
        id: vault.map_or_else(|| id.to_owned(), |v| v.id.clone()),
        missing,
    })
}

/// Where the project says the submodule comes from. Only for the question.
fn address(gate: &NotFetched) -> String {
    let find = || {
        let project = git2::Repository::open(&gate.project).ok()?;
        let inside = gate.path.strip_prefix(&gate.project).ok()?;
        let module = project.find_submodule(inside.to_str()?).ok()?;
        module.url().ok().flatten().map(str::to_owned)
    };
    find().unwrap_or_default()
}

fn not_downloaded(count: usize) -> Option<String> {
    let what = match count {
        0 => return None,
        1 => "1 attachment was".to_owned(),
        n => format!("{n} attachments were"),
    };
    Some(format!(
        "The vault was fetched, but {what} not downloaded; the next sync downloads them."
    ))
}

// Drawing.

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some((vault, gate)) = s.gate() else {
        return;
    };
    let question = s.get::<Question>();
    if question.vault.is_none() {
        return;
    }
    let k = cx.kit();
    let name = &vault.name;
    match gate {
        Gate::RenameFolder(rename) => rename_view(question, name, rename, &k, layer),
        Gate::Migrate(check) => migrate_view(s, question, name, check, &k, layer),
        Gate::NotFetched(gate) => fetch_view(question, name, gate, &k, layer),
        Gate::Ready | Gate::Refused(_) => {}
    }
}

/// The frame of all three: what it is about, why it went wrong, "Cancel" and
/// the ways forward.
fn dialog(
    question: &Question,
    title: &str,
    body: Vec<El>,
    buttons: Vec<El>,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    let busy = question.busy.is_some();
    let error = question.error.as_ref().map(|e| parts::error(k, e));
    // Keys go to what has the focus. Here that is no button, so that Enter
    // means the main one.
    let body = parts::body(body.into_iter().chain(error))
        .key("vaults-gate-body")
        .role("group")
        .label(title.to_owned())
        .focusable(true)
        .autofocus()
        .no_focus_ring();
    let cancel_button = parts::cancel(k, busy, cancel).key("vaults-gate-cancel");
    let buttons = std::iter::once(cancel_button).chain(buttons);
    widgets::dialog("vaults-gate", title.to_owned())
        .child(body)
        .footer(widgets::footer(k, "", buttons).flex_wrap())
        .body_scrollable(true)
        .click_outside(false)
        .close_disabled(busy)
        .on_close_tx(cancel)
        .on_key(on_key)
        .build(k, layer);
}

/// The button Enter presses too.
fn main_button(label: &str, disabled: bool, k: &Kit) -> El {
    widgets::primary(label)
        .disabled(disabled)
        .on_press(main_step)
        .build(k)
        .key("vaults-gate-main")
}

fn rename_view(
    question: &Question,
    name: &str,
    rename: &FolderRename,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    let place = |label: &str, path| {
        col()
            .w_full()
            .gap(2.0)
            .child(parts::heading(k, label))
            .child(parts::path(k, path))
    };
    let words = format!(
        "Every Cerbo vault folder ends in .cerbo, so you and other programs can tell it is a vault. The folder of {name} does not, so it is renamed before the vault opens. Its pages and git history stay as they are."
    );
    let body = vec![
        parts::words(k, words),
        place("From", &rename.from),
        place("To", &rename.to),
    ];
    let busy = question.busy.is_some();
    let label = if busy { "Renaming…" } else { "Rename folder" };
    let go = main_button(label, busy, k);
    dialog(
        question,
        "Rename the vault folder",
        body,
        vec![go],
        k,
        layer,
    );
}

fn migrate_view(
    s: &Shell,
    question: &Question,
    name: &str,
    check: &MigrationCheck,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    let mut body = vec![
        parts::words(
            k,
            format!(
                "{name} uses the old layout, where Cerbo kept everything in a hidden .cerbo/ folder. This version keeps vault data at the vault root, so other tools and a git host can read it."
            ),
        ),
        parts::path(k, &check.path),
    ];
    let title = "Update the vault layout";
    if let Some(why) = &check.too_old {
        let why = format!("This vault cannot be migrated: {why}.");
        body.push(parts::error(k, &why));
        return dialog(question, title, body, Vec::new(), k, layer);
    }
    body.push(parts::words(
        k,
        format!(
            "Migration puts these at the vault root: {}. Your pages keep their ids and files.",
            check.root_files.join(", ")
        ),
    ));
    if in_git(check).is_some() {
        body.push(parts::words(k, if check.own_repo {
            "This vault is a git repository: Commit and migrate commits its current state first, then the migration. Migrate alone commits nothing."
        } else {
            "Cerbo can first create a git repository in the vault folder and commit the vault as it is now, then commit the migration, so the old layout stays one step back in history."
        }));
    }
    if check.resuming {
        body.push(parts::words(
            k,
            "An earlier migration of this vault was interrupted; Migrate finishes it.",
        ));
    }
    let warnings = warnings(check);
    if !warnings.is_empty() {
        let lines = warnings
            .into_iter()
            .map(|w| parts::words(k, format!("• {w}")));
        body.push(col().role("list").w_full().gap(6.0).children(lines));
        body.push(
            Checkbox::new(question.read)
                .label("I have read this and want to migrate the vault where it is")
                .wrap()
                .on_toggle(|s: &mut Shell| {
                    let question = s.get_mut::<Question>();
                    question.read = !question.read;
                })
                .build(k)
                .key("vaults-gate-read"),
        );
    }
    let may = question.busy.is_none() && may_migrate(s);
    let label = |step, label| {
        if question.busy == Some(step) {
            "Migrating…"
        } else {
            label
        }
    };
    let plain = label(Step::Migrate, "Migrate");
    let buttons = match in_git(check) {
        Some(with_git) => {
            let alone = widgets::secondary(plain)
                .disabled(!may)
                .on_press(|s: &mut Shell| migrate(s, false))
                .build(k)
                .key("vaults-gate-other");
            let with_git = label(Step::MigrateInGit, with_git);
            vec![alone, main_button(with_git, !may, k)]
        }
        None => vec![main_button(plain, !may, k)],
    };
    dialog(question, title, body, buttons, k, layer);
}

fn fetch_view(question: &Question, name: &str, gate: &NotFetched, k: &Kit, layer: &mut Vec<El>) {
    let words = format!(
        "{name} is a submodule of a code project that was cloned without its submodules, so its folder is empty. Fetch downloads this vault only; the project itself is not changed."
    );
    let body = vec![
        parts::words(k, words),
        parts::path(k, &gate.path),
        parts::hint(k, format!("Project: {}", gate.project.display())),
    ];
    let busy = question.busy.is_some();
    let label = if busy { "Fetching…" } else { "Fetch" };
    let go = main_button(label, busy, k);
    dialog(question, "Vault data not fetched", body, vec![go], k, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check() -> MigrationCheck {
        MigrationCheck {
            path: "/notes.cerbo".into(),
            foreign_repo: None,
            own_repo: false,
            extra_files: Vec::new(),
            root_files: Vec::new(),
            resuming: false,
            too_old: None,
        }
    }

    #[test]
    fn cerbo_commits_only_where_the_vault_is_alone() {
        assert_eq!(in_git(&check()), Some("Create repository and migrate"));
        let own = MigrationCheck {
            own_repo: true,
            ..check()
        };
        assert_eq!(in_git(&own), Some("Commit and migrate"));
        let shared = MigrationCheck {
            extra_files: vec!["main.rs".into()],
            ..own.clone()
        };
        assert_eq!(in_git(&shared), None);
        let old = MigrationCheck {
            too_old: Some("it is old".into()),
            ..own
        };
        assert_eq!(in_git(&old), None);
    }

    #[test]
    fn a_shared_vault_is_warned_about() {
        assert!(warnings(&check()).is_empty());
        let extra = MigrationCheck {
            extra_files: ["a", "b", "c", "d", "e", "f", "g"].map(String::from).into(),
            ..check()
        };
        let lines = warnings(&extra);
        assert_eq!(lines.len(), 2, "no repository, so nothing to commit");
        assert!(
            lines[0].ends_with("a, b, c, d, e and 2 more."),
            "{}",
            lines[0]
        );
        let inside = MigrationCheck {
            foreign_repo: Some("/project".into()),
            ..check()
        };
        let lines = warnings(&inside);
        assert_eq!(lines.len(), 3);
        assert!(lines[1].starts_with("Commit your work in that repository first"));
    }
}
