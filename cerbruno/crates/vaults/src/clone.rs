//! Adding a vault by cloning its repository.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use cerbo_core::git::credentials::{self, Credentials, PassphraseRequest, Prompt, PromptRequest};
use cerbo_core::git::ssh::HostKey;
use cerbo_core::git::{self, BasicAuth, CloneOptions, CloneOutcome, CloneProgress, ProgressSink};
use cerbo_core::vault_folder;
use cerbruno_shell::{Backend, Lane, Shell, SignInPurpose, Toast, ToastKind, widgets};
use rune::{Cx, El, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, KitCx, Progress, Spinner};

use crate::progress::{self, Feed, Throttle};
use crate::remote::{self, Kind, Remote};
use crate::sign_in::{self, Answers, Asked};
use crate::{list, new_vault, parts, slot};

#[derive(Default)]
pub(crate) struct Clone {
    remote: Remote,
    folder: TextEdit,
    name: TextEdit,
    /// The person typed the name, so it does not follow the address any more.
    named: bool,
    /// The repository is empty: ask whether to make a vault in it.
    empty: bool,
    busy: bool,
    feed: Feed<CloneProgress>,
    progress: Option<CloneProgress>,
    answers: Answers,
    error: Option<String>,
}

impl Clone {
    fn problem(&self) -> Option<&'static str> {
        url_problem(&self.remote.url.text_with_preedit())
            .or_else(|| new_vault::folder_problem(&self.folder.text_with_preedit()))
    }

    /// The name follows the folder, or else the address.
    fn follow(&mut self) {
        if !self.named {
            let folder = self.folder.text_with_preedit();
            let folder = folder.trim();
            self.name = TextEdit::new(if folder.is_empty() {
                vault_folder::name_from_url(self.remote.url.text_with_preedit().trim())
            } else {
                list::name_of(Path::new(folder))
            });
        }
    }
}

pub(crate) fn show(s: &mut Shell, tx: &mut Tx) {
    slot::show(s, Clone::default(), tx);
    list::reload(s);
}

pub(crate) fn close(s: &mut Shell, _: &mut Tx) {
    if slot::get::<Clone>(s).is_some_and(|d| !d.busy) {
        slot::hide::<Clone>(s);
    }
}

/// Why this address cannot be cloned. It is not repeated, as it may hold a
/// secret.
fn url_problem(url: &str) -> Option<&'static str> {
    let url = url.trim();
    if url.is_empty() {
        return Some("Enter the repository URL.");
    }
    let (_, rest) = url.split_once("://")?;
    let (user, _) = rest.split('/').next()?.rsplit_once('@')?;
    if remote::kind(url) != Some(Kind::Ssh) {
        Some(
            "Remove the user name or token from the URL; Cerbo asks for credentials and keeps them in the system credential store.",
        )
    } else {
        // The user of an SSH address names the account.
        user.contains(':')
            .then_some("Remove the password from the URL; Cerbo signs in with your SSH key.")
    }
}

/// What a clone wants when it cannot go on, answered from what the person said
/// before. Each answer is given once: a second question means it was wrong.
struct Given(Answers);

impl Prompt for Given {
    fn ask(&mut self, _: &PromptRequest) -> Option<BasicAuth> {
        self.0.auth.take().map(|auth| BasicAuth {
            username: auth.username,
            password: auth.token,
        })
    }

    fn passphrase(&mut self, _: &PassphraseRequest) -> Option<String> {
        self.0.ssh.passphrase.take()
    }

    fn trust_host(&mut self, key: &HostKey) -> bool {
        let trusted = self.0.ssh.trust_host.take();
        trusted.is_some_and(|fingerprint| fingerprint == key.fingerprint)
    }
}

enum Answer {
    /// The id of the vault and what to tell about it.
    Done(String, Vec<String>),
    Empty,
    Asked(Asked),
}

struct Job {
    url: String,
    folder: String,
    name: String,
    init_empty: bool,
    answers: Answers,
    feed: Feed<CloneProgress>,
}

fn run(b: &Backend, job: Job) -> Result<Answer, String> {
    let Job {
        url,
        folder,
        name,
        init_empty,
        answers,
        feed,
    } = job;
    let wake = b.clone();
    let throttle = Arc::new(Throttle::new(move |p| feed.send(p, &wake)));
    let sink = throttle.clone();
    let options = CloneOptions {
        name: Some(name).filter(|n| !n.is_empty()),
        init_empty,
        register_old_layout: true,
        progress: Some(ProgressSink::new(move |p| sink.offer(p, Instant::now()))),
    };
    let prompt = Given(answers.clone());
    let mut creds = Credentials::new(credentials::os_store()).with_prompt(Box::new(prompt));
    let cloned = if folder.is_empty() {
        git::clone_vault_to_storage(b.dirs(), &url, &options, &mut creds)
    } else {
        git::clone_vault(b.dirs(), &url, Path::new(&folder), &options, &mut creds)
    };
    throttle.flush();
    match cloned {
        Ok(CloneOutcome::Cloned { vault, lfs, .. }) => {
            let missing = not_downloaded(lfs.not_downloaded.len());
            let notes = missing.into_iter().chain(creds.notes().to_vec()).collect();
            Ok(Answer::Done(vault.id, notes))
        }
        Ok(CloneOutcome::OldLayout {
            vault: Some(vault), ..
        }) => Ok(Answer::Done(vault.id, Vec::new())),
        Ok(CloneOutcome::OldLayout { path, .. }) => Err(format!(
            "The vault in {} has an old layout and was not registered.",
            path.display()
        )),
        Ok(CloneOutcome::EmptyRepository) => Ok(Answer::Empty),
        Err(e) => sign_in::of_git(&e, &url, &answers).map(Answer::Asked),
    }
}

fn not_downloaded(count: usize) -> Option<String> {
    let it = match count {
        0 => return None,
        1 => "it",
        _ => "them",
    };
    let were = if count == 1 { "was" } else { "were" };
    let what = parts::plural(count, "attachment");
    Some(format!(
        "{what} {were} not downloaded; the next sync downloads {it}."
    ))
}

fn submit(s: &mut Shell, _: &mut Tx) {
    if slot::get::<Clone>(s).is_some_and(|d| !d.empty) {
        start(s, false);
    }
}

fn make_in_empty(s: &mut Shell, _: &mut Tx) {
    start(s, true);
}

fn start(s: &mut Shell, init_empty: bool) {
    let Some(dialog) = slot::get_mut::<Clone>(s) else {
        return;
    };
    if dialog.busy || dialog.problem().is_some() {
        return;
    }
    dialog.busy = true;
    dialog.error = None;
    dialog.progress = None;
    dialog.feed = Feed::default();
    let job = Job {
        url: dialog.remote.url.text_with_preedit().trim().to_owned(),
        folder: dialog.folder.text_with_preedit().trim().to_owned(),
        name: dialog.name.text_with_preedit().trim().to_owned(),
        init_empty,
        answers: dialog.answers.clone(),
        feed: dialog.feed.clone(),
    };
    s.spawn(
        Lane::Free,
        move |b| run(b, job),
        move |s, answer, tx| answered(s, answer, init_empty, tx),
    );
}

fn answered(s: &mut Shell, answer: Result<Answer, String>, init_empty: bool, tx: &mut Tx) {
    let Some(dialog) = slot::get_mut::<Clone>(s) else {
        return;
    };
    match answer {
        Ok(Answer::Done(id, notes)) => {
            slot::hide::<Clone>(s);
            list::open_new(s, id, tx);
            if !notes.is_empty() {
                s.toast(Toast {
                    kind: ToastKind::Warning,
                    title: "The vault was cloned".into(),
                    detail: notes.join(" "),
                    action: None,
                });
            }
        }
        Ok(Answer::Empty) => {
            dialog.busy = false;
            dialog.empty = true;
        }
        Ok(Answer::Asked(asked)) => {
            // Still busy: the question is a part of the clone.
            let answers = dialog.answers.clone();
            let then = move |s: &mut Shell, answers: Result<Answers, String>, _: &mut Tx| {
                let Some(dialog) = slot::get_mut::<Clone>(s) else {
                    return;
                };
                dialog.busy = false;
                match answers {
                    Ok(answers) => {
                        dialog.answers = answers;
                        start(s, init_empty);
                    }
                    Err(why) => dialog.error = Some(why),
                }
            };
            sign_in::ask(s, SignInPurpose::Clone, asked, answers, then, tx);
        }
        Err(e) => {
            dialog.busy = false;
            dialog.error = Some(e);
        }
    }
}

pub(crate) fn tick(s: &mut Shell) -> bool {
    let Some(dialog) = slot::get_mut::<Clone>(s) else {
        return false;
    };
    // Rune does not tell about a word that the keyboard has not finished.
    let typing = [&dialog.remote.url, &dialog.folder];
    if typing.iter().any(|edit| edit.preedit().is_some()) {
        dialog.follow();
    }
    let Some(news) = dialog.feed.take() else {
        return false;
    };
    dialog.progress = Some(progress::merge(dialog.progress.take(), news));
    true
}

fn back(s: &mut Shell, _: &mut Tx) {
    if let Some(dialog) = slot::get_mut::<Clone>(s).filter(|d| !d.busy) {
        dialog.empty = false;
        dialog.error = None;
    }
}

fn choose(_: &mut Shell, tx: &mut Tx) {
    let chosen = |s: &mut Shell, folder: std::path::PathBuf, _: &mut Tx| {
        if let Some(dialog) = slot::get_mut::<Clone>(s) {
            let name = vault_folder::name_from_url(dialog.remote.url.text_with_preedit().trim());
            dialog.folder = TextEdit::new(new_vault::in_folder(&folder, &name));
            dialog.follow();
        }
    };
    parts::choose_folder("Folder for the vault", chosen, tx);
}

fn of(s: &mut Shell) -> Option<&mut Remote> {
    let dialog = slot::get_mut::<Clone>(s)?;
    Some(&mut dialog.remote)
}

fn changed(s: &mut Shell, _: &mut Tx) {
    if let Some(dialog) = slot::get_mut::<Clone>(s) {
        // What the person said to one host is not for another.
        dialog.answers = Answers::default();
        dialog.follow();
    }
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(dialog) = slot::get::<Clone>(s) else {
        return;
    };
    let k = cx.kit();
    let busy = dialog.busy;
    let mut body = if dialog.empty {
        let folder = dialog.folder.text_with_preedit();
        let folder = folder.trim();
        let place = if folder.is_empty() {
            let name =
                vault_folder::folder_name(&dialog.name.text_with_preedit()).unwrap_or_default();
            let storage = &s.get::<list::Vaults>().storage;
            Path::new(storage).join(name).display().to_string()
        } else {
            folder.to_owned()
        };
        vec![parts::words(
            &k,
            format!(
                "The repository is empty. Cerbo can create a new vault in {place} with this repository as its remote. Nothing is committed until you commit."
            ),
        )]
    } else {
        form(s, dialog, &k)
    };
    body.extend(busy.then(|| running(dialog.progress.as_ref(), &k)));
    body.extend(dialog.error.as_ref().map(|e| parts::error(&k, e)));

    let (leave, go) = if dialog.empty {
        (
            widgets::secondary("Back").on_press(back),
            widgets::primary("Create vault")
                .disabled(busy)
                .on_press(make_in_empty),
        )
    } else {
        (
            widgets::secondary("Cancel").on_press(close),
            widgets::primary("Clone")
                .disabled(busy || dialog.problem().is_some())
                .on_press(submit),
        )
    };
    let buttons = [
        leave.disabled(busy).build(&k).key("vaults-clone-cancel"),
        go.build(&k).key("vaults-clone-go"),
    ];
    widgets::dialog("vaults-clone", "Add vault from git")
        .child(parts::body(body))
        .footer(widgets::footer(&k, "Esc to cancel", buttons))
        .body_scrollable(true)
        .close_disabled(busy)
        .click_outside(!busy)
        .on_close_tx(close)
        .build(&k, layer);
}

/// A message of core, which starts small and quotes commands for a terminal.
fn sentence(words: &str) -> String {
    let words = words.replace('`', "");
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    format!("{}{}.", first.collect::<String>(), letters.as_str())
}

fn form(s: &Shell, dialog: &Clone, k: &Kit) -> Vec<El> {
    let busy = dialog.busy;
    let url = dialog.remote.url.text_with_preedit();
    let url = url.trim();
    let address = dialog.remote.field(
        remote::Look {
            key: "vaults-clone-url",
            label: "Repository URL",
            disabled: busy,
            invalid: false,
            of,
            changed,
            submit,
        },
        k,
    );
    // Nothing to say about an address that is only `https://` so far.
    let begun = url.trim_end_matches(['/', '\\']);
    let about_url = match url_problem(url) {
        _ if begun.is_empty() || begun.ends_with(':') => None,
        Some(problem) => Some(problem.to_owned()),
        None => vault_folder::url_warning(url).map(|w| sentence(&w)),
    };
    let folder = parts::input(&dialog.folder, "Folder (optional)")
        .placeholder("Cerbo's vault storage")
        .disabled(busy)
        .on_edit_opt(|s: &mut Shell| slot::get_mut::<Clone>(s).map(|d| &mut d.folder))
        .on_change(changed)
        .on_submit(submit)
        .build(k)
        .key("vaults-clone-folder");
    let choose = widgets::secondary("Choose…")
        .disabled(busy)
        .on_press(choose)
        .build(k)
        .key("vaults-clone-choose");
    let about_folder = if dialog.folder.text_with_preedit().trim().is_empty() {
        new_vault::storage_hint(s, &dialog.name.text_with_preedit())
    } else {
        new_vault::folder_problem(&dialog.folder.text_with_preedit()).map(str::to_owned)
    };
    let name = parts::input(&dialog.name, "Name")
        .disabled(busy)
        .on_edit_opt(|s: &mut Shell| slot::get_mut::<Clone>(s).map(|d| &mut d.name))
        .on_change(|s: &mut Shell, _: &mut Tx| {
            if let Some(dialog) = slot::get_mut::<Clone>(s) {
                dialog.named = true;
            }
        })
        .on_submit(submit)
        .build(k)
        .key("vaults-clone-name");
    let about = if s.is_mobile() {
        "Clone a vault repository into Cerbo's vault storage. Its attachments are downloaded too."
    } else {
        "Clone a vault repository into Cerbo's vault storage, or into a folder that is missing or empty. Its attachments are downloaded too."
    };
    let folder = (!s.is_mobile()).then(|| {
        let hints = about_folder.map(|h| parts::hint(k, h));
        new_vault::folder_field(k, folder, choose, hints.into_iter().collect())
    });
    [
        Some(parts::hint(k, about)),
        Some(parts::field(
            k,
            "Repository URL",
            address,
            about_url.map(|words| parts::hint(k, words)),
        )),
        folder,
        Some(parts::field(k, "Name", name, None)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn running(progress: Option<&CloneProgress>, k: &Kit) -> El {
    let stage = progress.map_or("Connecting…", |p| progress::stage_label(p.stage));
    let known = progress.and_then(progress::fraction);
    let counts = progress.map(progress::counts).unwrap_or_default();
    let mut line = row().w_full().gap(8.0).center_y();
    if known.is_none() {
        line = line.child(
            Spinner::new()
                .size(14.0)
                .build(k)
                .key("vaults-clone-spinner"),
        );
    }
    let line = line.child(text(stage).font(k.ty.ui).color(k.c.text_base));
    let bar = known.map(|value| {
        Progress::new(Some(value))
            .label("Clone progress")
            .value_text(counts.clone())
            .build(k)
            .key("vaults-clone-bar")
            .w_full()
    });
    let counts = (!counts.is_empty()).then(|| parts::hint(k, counts));
    col()
        .role("status")
        .label(stage)
        .w_full()
        .gap(8.0)
        .child(line)
        .children(bar)
        .children(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_with_a_secret_is_refused() {
        assert_eq!(url_problem(" "), Some("Enter the repository URL."));
        let token = url_problem("https://person:token@forge.example/x.git");
        assert!(token.unwrap().starts_with("Remove the user name or token"));
        let password = url_problem("ssh://git:secret@forge.example/x.git");
        assert!(password.unwrap().starts_with("Remove the password"));
        for fine in [
            "https://forge.example/x@y.git",
            "ssh://git@forge.example/x.git",
            "git@forge.example:x.git",
            "/srv/x.git",
        ] {
            assert_eq!(url_problem(fine), None, "{fine}");
        }
    }

    #[test]
    fn a_warning_of_core_becomes_a_sentence() {
        assert_eq!(sentence("use `git clone` now"), "Use git clone now.");
    }

    #[test]
    fn attachments_that_did_not_come_are_counted() {
        assert_eq!(not_downloaded(0), None);
        assert_eq!(
            not_downloaded(1).unwrap(),
            "1 attachment was not downloaded; the next sync downloads it."
        );
        assert_eq!(
            not_downloaded(137).unwrap(),
            "137 attachments were not downloaded; the next sync downloads them."
        );
    }
}
