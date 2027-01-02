//! Sync with the remote, and the cards that tell about remote changes and what
//! became of a sync, one per vault.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use cerbo_core::git::{self, fetch};
use cerbo_core::rpc::{
    self, CODE_AUTH_REQUIRED, CODE_SSH_HOST_UNKNOWN, CODE_SSH_PASSPHRASE_REQUIRED, Call, GitAuth,
    RpcError, SshAnswer,
};
use cerbo_core::vault;
use cerbruno_backend::Backend;
use cerbruno_shell::{
    Colors, Event, Lane, SaveHold, Shell, SignInAnswer, SignInAsk, SignInPurpose, SignInQuestion,
    icons, toolbar_height, widgets,
};
use chrono::Utc;
use rune::{Cx, El, Tx, col, icon, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx};
use serde_json::Value;

use crate::notification::Notifications;
use crate::saved::{self, save_then};
use crate::{commit, conflicts, identity, json, sign_in, status, ui, words};

/// Large vaults and slow servers.
const LIMIT: Duration = Duration::from_secs(600);
/// How many subjects a card has, and a notification.
const SUBJECTS: usize = 5;
const FEW_SUBJECTS: usize = 3;
/// How far the cards stay from the bottom, so that the round button of a page
/// (44 high, 16 from the bottom) can be pressed.
const BOTTOM: f32 = 72.0;
/// How far a message over a dialog stays from the toolbar: away from the
/// buttons of the dialog and the messages of the shell.
const TOP: f32 = 16.0;
/// How long a card says that all went well, in seconds.
const DONE: f64 = 8.0;

pub struct Sync {
    running: Option<Running>,
    cards: Vec<Card>,
    /// The head of each remote that was told last, by vault.
    told: HashMap<String, String>,
    notifications: Notifications,
    /// The window has the focus.
    focused: bool,
}

impl Default for Sync {
    fn default() -> Sync {
        Sync {
            running: None,
            cards: Vec::new(),
            told: HashMap::new(),
            notifications: Notifications::default(),
            focused: true,
        }
    }
}

struct Running {
    vault: String,
    /// Goes on after the last conflict, for the dialog of the conflicts.
    resumed: bool,
    /// Only while git works: a question to the person may stay open for long.
    hold: Option<SaveHold>,
}

struct Card {
    vault: String,
    /// The name of the vault.
    name: String,
    remote: Option<Remote>,
    outcome: Option<Outcome>,
}

/// Commits on the remote that the vault does not have.
#[derive(Clone)]
struct Remote {
    branch: String,
    count: usize,
    /// The newest first.
    subjects: Vec<String>,
}

struct Outcome {
    kind: Kind,
    text: String,
    /// When it goes away, on the window's clock.
    until: Option<f64>,
    /// It is bad news and a dialog hides the card, so it is told above that.
    above: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Done,
    Conflicts,
    Uncommitted,
    Failed,
}

/// The vault a sync runs for.
pub fn running(s: &Shell) -> Option<&str> {
    Some(&s.get::<Sync>().running.as_ref()?.vault)
}

pub fn has_conflicts(s: &Shell, vault: &str) -> bool {
    let cards = s.get::<Sync>().cards.iter();
    cards.filter(|c| c.vault == vault).any(|c| {
        c.outcome
            .as_ref()
            .is_some_and(|o| o.kind == Kind::Conflicts)
    })
}

fn is_open(s: &Shell, vault: &str) -> bool {
    s.vault().is_some_and(|v| v.id == vault)
}

/// The command: sync the open vault.
pub fn run_open(s: &mut Shell, tx: &mut Tx) {
    if let Some(vault) = s.vault() {
        run(s, vault.id.clone(), tx);
    }
}

/// Fetch, merge and push. Changes of the open vault are committed first.
pub fn run(s: &mut Shell, vault: String, tx: &mut Tx) {
    if running(s).is_some() {
        return;
    }
    if !is_open(s, &vault) {
        ask_name(s, vault, tx);
        return;
    }
    let of = vault.clone();
    let looked = move |s: &mut Shell, tx: &mut Tx| {
        if status::known(s).is_some_and(|known| !known.changes.is_empty()) {
            commit_first(s, &vault, tx);
        } else {
            ask_name(s, vault, tx);
        }
    };
    let saved = move |s: &mut Shell, saved: bool, _: &mut Tx| {
        if saved {
            status::refresh_then(s, looked);
        } else if !has_conflicts(s, &of) {
            // Else the card goes on leading to them; the shell says why.
            set_outcome(s, &of, Some((Kind::Failed, saved::FAILED.to_owned())));
        }
    };
    save_then(s, saved, tx);
}

/// A merge has an author.
fn ask_name(s: &mut Shell, vault: String, tx: &mut Tx) {
    let ready = move |s: &mut Shell, named: bool, _: &mut Tx| {
        if named {
            start(s, vault, false);
        }
    };
    identity::ensure(s, "sync", ready, tx);
}

/// Every conflict is resolved: make the merge commit and push.
pub fn resume(s: &mut Shell, vault: String) {
    start(s, vault, true);
}

fn start(s: &mut Shell, vault: String, resumed: bool) {
    if running(s).is_some() {
        return;
    }
    s.get_mut::<Sync>().running = Some(Running {
        vault: vault.clone(),
        resumed,
        hold: None,
    });
    if resumed {
        // Until it is done, the card says that it is stopped.
        status::tell(s);
    } else {
        set_outcome(s, &vault, None);
    }
    attempt(s, vault, None, None);
}

struct Refused {
    error: RpcError,
    /// The address of the remote, for a question about it.
    url: String,
}

fn hold(s: &mut Shell, hold: Option<SaveHold>) {
    if let Some(running) = &mut s.get_mut::<Sync>().running {
        running.hold = hold;
    }
}

fn attempt(s: &mut Shell, vault: String, auth: Option<GitAuth>, ssh: Option<SshAnswer>) {
    let saves = s.hold_saves("sync");
    hold(s, Some(saves));
    let typed = auth.is_some();
    let id = vault.clone();
    s.spawn(
        Lane::Free,
        move |b| {
            let call = Call::GitSync {
                vault: id.clone(),
                merge_only: false,
                start: None,
                auth,
                ssh,
            };
            let answer = b.daemon().call_slow(call, LIMIT);
            if answer.is_ok() {
                // It asked the remote, but the daemon counts only its own looks.
                // Without the time only the age that is shown is wrong.
                fetch::record_fetched(b.dirs(), &id, Utc::now()).ok();
            }
            answer.map_err(|error| Refused {
                error,
                url: remote_url(b, &id).unwrap_or_default(),
            })
        },
        move |s, answer, tx| match answer {
            Ok(report) => finished(s, &vault, &report, tx),
            Err(refused) => match question(&refused, typed) {
                Some(question) => ask(s, vault, question, refused.error, tx),
                None => failed(s, &vault, &refused.error.message, tx),
            },
        },
    );
}

fn root_of(b: &Backend, id: &str) -> Option<PathBuf> {
    let vaults = vault::list_all_vaults(b.dirs()).ok()?;
    vaults.into_iter().find(|v| v.id == id).map(|v| v.path)
}

fn remote_url(b: &Backend, id: &str) -> Option<String> {
    git::remote_url(&root_of(b, id)?).ok()?
}

/// What a person can answer, so that the sync goes on.
fn question(refused: &Refused, typed: bool) -> Option<SignInQuestion> {
    let Refused { error, url } = refused;
    let none = Value::Null;
    let data = error.data.as_ref().unwrap_or(&none);
    match error.code.as_str() {
        CODE_AUTH_REQUIRED => Some(SignInQuestion::Https {
            host: sign_in::host_of(url),
            url: sign_in::shown_url(url),
            refused: typed.then(|| error.message.clone()),
        }),
        CODE_SSH_PASSPHRASE_REQUIRED => Some(SignInQuestion::Passphrase {
            key_file: json::text(data, "key"),
            wrong: data["wrong"] == true,
        }),
        CODE_SSH_HOST_UNKNOWN => Some(SignInQuestion::UnknownHost {
            host: json::text(data, "host"),
            port: json::number(data, "port")
                .and_then(|p| u16::try_from(p).ok())
                .unwrap_or(22),
            key_type: json::text(data, "key_type"),
            fingerprint: json::text(data, "fingerprint"),
        }),
        _ => None,
    }
}

fn ask(s: &mut Shell, vault: String, question: SignInQuestion, error: RpcError, tx: &mut Tx) {
    let ask = SignInAsk {
        purpose: SignInPurpose::Sync,
        question,
    };
    let done = move |s: &mut Shell, answer: SignInAnswer, tx: &mut Tx| {
        let (auth, ssh) = match answer {
            SignInAnswer::Https(auth) => (Some(auth), None),
            SignInAnswer::Ssh(ssh) => (None, Some(ssh)),
            SignInAnswer::Cancelled => return failed(s, &vault, &error.message, tx),
        };
        let saved = move |s: &mut Shell, saved: bool, tx: &mut Tx| {
            if saved {
                attempt(s, vault, auth, ssh);
            } else {
                failed(s, &vault, saved::FAILED, tx);
            }
        };
        save_then(s, saved, tx);
    };
    // Git has answered: what was typed meanwhile is saved while the question
    // is open.
    hold(s, None);
    (s.services().sign_in)(s, ask, Box::new(done), tx);
}

/// The sync does not run any more. Whether it was one that went on.
fn end(s: &mut Shell) -> bool {
    let running = s.get_mut::<Sync>().running.take();
    status::refresh(s);
    status::tell(s);
    running.is_some_and(|r| r.resumed)
}

fn finished(s: &mut Shell, vault: &str, report: &Value, tx: &mut Tx) {
    let resumed = end(s);
    if is_open(s, vault) {
        s.reload_objects();
    }
    if report["status"] == "conflicts" {
        let open = json::list(report, "conflicts").filter(|c| c["resolved"].is_null());
        stopped(s, vault, open.count());
        forget_remote(s, vault);
        if tx.text_focused() {
            // The dialog would swallow what the person is typing, and the next
            // space would press its button. The card leads to it.
            conflicts::look_again(s, vault);
        } else {
            conflicts::open(s, vault.to_owned(), tx);
        }
        return;
    }
    set_outcome(s, vault, Some((Kind::Done, done_text(report))));
    forget_remote(s, vault);
    if resumed {
        conflicts::close(s, tx);
    }
}

fn failed(s: &mut Shell, vault: &str, why: &str, tx: &mut Tx) {
    let why = words::of_server(why);
    if end(s) && conflicts::sync_failed(s, vault, why) {
        return;
    }
    let uncommitted = why.to_lowercase().contains("uncommitted");
    if uncommitted && is_open(s, vault) {
        // Something changed after the last look.
        commit_first(s, vault, tx);
        return;
    }
    let kind = if uncommitted {
        Kind::Uncommitted
    } else {
        Kind::Failed
    };
    set_outcome(s, vault, Some((kind, why.to_owned())));
}

/// Git moves commits, so the dialog commits and then syncs.
fn commit_first(s: &mut Shell, vault: &str, tx: &mut Tx) {
    dismiss(s, vault);
    commit::open(s, false, tx);
}

/// A sync of this vault waits for the person, whoever ran it.
pub fn stopped(s: &mut Shell, vault: &str, count: usize) {
    let conflicts = words::count(count, "conflict", "conflicts");
    let text = format!("Sync stopped on {conflicts}");
    set_outcome(s, vault, Some((Kind::Conflicts, text)));
}

/// Somebody else finished or aborted that sync.
pub fn none_stopped(s: &mut Shell, vault: &str) {
    if has_conflicts(s, vault) {
        set_outcome(s, vault, None);
    }
}

pub fn aborted(s: &mut Shell, vault: &str) {
    let text = "Sync aborted: the vault is as it was before.".to_owned();
    set_outcome(s, vault, Some((Kind::Done, text)));
}

fn done_text(report: &Value) -> String {
    let pushed = !report["pushed"].is_null();
    let and_pushed = if pushed { " and pushed" } else { "" };
    let commits = words::new_commits(json::number(report, "remote_commits").unwrap_or(0));
    let mut said = match report["outcome"].as_str() {
        Some("fast_forward") => format!("Synced: {commits} pulled{and_pushed}."),
        Some("merged") => format!("Synced: {commits} merged{and_pushed}."),
        _ if pushed => "Synced: local commits pushed.".to_owned(),
        _ => "Already up to date.".to_owned(),
    };
    match json::list(report, "not_downloaded").count() {
        0 => {}
        1 => said += " 1 attachment is not downloaded yet; the next sync tries again.",
        n => {
            said += &format!(" {n} attachments are not downloaded yet; the next sync tries again.")
        }
    }
    said
}

// The cards.

fn card<'a>(s: &'a mut Shell, vault: &str) -> &'a mut Card {
    let open = s.vault().filter(|v| v.id == vault);
    let name = open.map(|v| v.name.clone());
    let cards = &mut s.get_mut::<Sync>().cards;
    let at = cards.iter().position(|c| c.vault == vault);
    let at = at.unwrap_or_else(|| {
        cards.push(Card {
            vault: vault.to_owned(),
            name: name.unwrap_or_default(),
            remote: None,
            outcome: None,
        });
        cards.len() - 1
    });
    &mut cards[at]
}

fn set_outcome(s: &mut Shell, vault: &str, outcome: Option<(Kind, String)>) {
    let covered = s.dialog_open();
    card(s, vault).outcome = outcome.map(|(kind, text)| Outcome {
        kind,
        text,
        until: None,
        above: covered && matches!(kind, Kind::Failed | Kind::Uncommitted),
    });
    tidy(s);
    status::tell(s);
}

/// Good news goes away by itself, and bad news above a dialog with that dialog.
/// True when some did.
pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let mut over = false;
    if !s.dialog_open() {
        // The card can be seen again, and says the same.
        let cards = s.get_mut::<Sync>().cards.iter_mut();
        for outcome in cards.filter_map(|c| c.outcome.as_mut()) {
            over |= std::mem::take(&mut outcome.above);
        }
    }
    for card in &mut s.get_mut::<Sync>().cards {
        let Some(good) = card.outcome.as_mut().filter(|o| o.kind == Kind::Done) else {
            continue;
        };
        let until = *good.until.get_or_insert(clock + DONE);
        if clock < until {
            tx.wake_at(until);
        } else {
            card.outcome = None;
            over = true;
        }
    }
    if over {
        tidy(s);
    }
    over
}

/// A card with nothing to say goes away.
fn tidy(s: &mut Shell) {
    let sync = s.get_mut::<Sync>();
    let running = sync.running.as_ref().map(|r| &r.vault);
    sync.cards
        .retain(|c| c.remote.is_some() || c.outcome.is_some() || running == Some(&c.vault));
}

fn forget_remote(s: &mut Shell, vault: &str) {
    s.get::<Sync>().notifications.withdraw(vault);
    card(s, vault).remote = None;
    tidy(s);
}

/// "Later"
fn dismiss(s: &mut Shell, vault: &str) {
    forget_remote(s, vault);
    set_outcome(s, vault, None);
}

pub fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::SyncNow => run_open(s, tx),
        Event::VaultOpened => {
            // Only now is there a place to show them: the daemon tells about a
            // commit once.
            s.spawn(
                Lane::Daemon,
                |b| b.daemon().show_remote_changes(),
                |_, (), _| {},
            );
            look_for_stopped(s);
        }
        Event::Focused(focused) => {
            let sync = s.get_mut::<Sync>();
            sync.focused = *focused;
            if *focused {
                for card in &sync.cards {
                    sync.notifications.withdraw(&card.vault);
                }
            }
        }
        Event::Daemon(rpc::Event::RemoteAhead {
            vault,
            branch,
            head,
            count,
            subjects,
        }) => {
            let told = &mut s.get_mut::<Sync>().told;
            if told.insert(vault.clone(), head.clone()).as_ref() == Some(head) {
                return;
            }
            let remote = Remote {
                branch: branch.clone(),
                count: *count,
                subjects: subjects.clone(),
            };
            named(s, vault.clone(), move |s, vault, name| {
                remote_ahead(s, vault, name, remote);
            });
        }
        Event::Daemon(rpc::Event::SyncConflict {
            vault, conflicts, ..
        }) => {
            let count = conflicts.len();
            named(s, vault.clone(), move |s, vault, name| {
                card(s, vault).name = name;
                stopped(s, vault, count);
                conflicts::look_again(s, vault);
            });
        }
        _ => {}
    }
}

/// Find the name of a vault that may not be the open one.
fn named(
    s: &mut Shell,
    vault: String,
    then: impl FnOnce(&mut Shell, &str, String) + Send + 'static,
) {
    let id = vault.clone();
    s.spawn(
        Lane::Files,
        move |b| {
            let vaults = vault::list_all_vaults(b.dirs()).unwrap_or_default();
            vaults.into_iter().find(|v| v.id == id).map(|v| v.name)
        },
        move |s, name, _| {
            let open = s.vault().filter(|v| v.id == vault);
            let name = name.or_else(|| open.map(|v| v.name.clone()));
            then(s, &vault, name.unwrap_or_else(|| "Cerbo".into()));
        },
    );
}

fn remote_ahead(s: &mut Shell, vault: &str, name: String, remote: Remote) {
    let title = format!(
        "{name}: {} on {}",
        words::new_commits(remote.count),
        remote.branch
    );
    let text = notification_text(&remote);
    let card = card(s, vault);
    card.name = name;
    card.remote = Some(remote);
    // A sync that waits for the person still does.
    card.outcome.take_if(|o| o.kind != Kind::Conflicts);
    status::refresh(s);
    let sync = s.get_mut::<Sync>();
    if !sync.focused {
        sync.notifications.show(vault, title, text);
    }
}

fn notification_text(remote: &Remote) -> String {
    let mut lines: Vec<String> = remote
        .subjects
        .iter()
        .take(FEW_SUBJECTS)
        .map(|subject| format!("• {subject}"))
        .collect();
    let more = remote.count.saturating_sub(lines.len());
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    lines.push("Open Cerbo to sync.".into());
    lines.join("\n")
}

/// A sync may have stopped on conflicts before the app was started.
fn look_for_stopped(s: &mut Shell) {
    s.spawn_vault(
        Lane::Daemon,
        |b, vault| {
            if !git::is_git_backed(&vault.root) {
                return None;
            }
            let id = vault.id.clone();
            let list = b.daemon().call(Call::GitConflicts { vault: id.clone() });
            let list = list.ok().filter(|list| !list.is_null())?;
            Some((id, json::list(&list, "conflicts").count()))
        },
        |s, found, _| {
            if let Some((vault, count)) = found {
                stopped(s, &vault, count);
            }
        },
    );
}

pub fn has_cards(s: &Shell) -> bool {
    !s.get::<Sync>().cards.is_empty()
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let cards = s.get::<Sync>().cards.iter();
    col()
        .key("git-cards")
        .pin(None, None, Some(16.0), Some(BOTTOM))
        .w(340.0)
        .gap(8.0)
        .children(cards.map(|card| card_view(s, card, &k)))
}

/// Failures whose card is behind a dialog.
pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    if !s.dialog_open() {
        return;
    }
    let k = cx.kit();
    let mut told = Vec::new();
    for card in &s.get::<Sync>().cards {
        if let Some(outcome) = card.outcome.as_ref().filter(|o| o.above) {
            told.push(told_above(s, card, &outcome.text, &k));
        }
    }
    if told.is_empty() {
        return;
    }
    layer.push(
        col()
            .key("git-failures")
            .pin(None, Some(toolbar_height(&k) + TOP), Some(16.0), None)
            .w(340.0)
            .gap(8.0)
            .children(told),
    );
}

fn told_above(s: &Shell, card: &Card, why: &str, k: &Kit) -> El {
    let id = &card.vault;
    let mut title = "Could not sync".to_owned();
    if !is_open(s, id) {
        title = format!("{}: {title}", card.name);
    }
    let vault = id.clone();
    let close = IconButton::new(&icons::X)
        .variant(IconButtonVariant::Ghost)
        .label("Close message")
        .help("Close message")
        .on_press(move |s: &mut Shell| {
            if let Some(outcome) = &mut self::card(s, &vault).outcome {
                outcome.above = false;
            }
        })
        .build(k)
        .key(format!("git-failure-close-{id}"))
        // The focus stays in the dialog.
        .focusable(false)
        .preserve_focus_on_press(true);
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(title.clone())
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .truncate()
                .grow(1.0),
        )
        .child(close);
    col()
        .key(format!("git-failure-{id}"))
        .role("group")
        .label(title)
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .fill(k.ext::<Colors>().sidebar)
        .shadow(8.0, 32.0, k.c.black.alpha(0.25))
        // A press on it is not one beside the dialog, which would close that.
        .modal_exempt(true)
        .on_press(|_: &mut Shell, tx: &mut Tx| tx.live_only())
        .focusable(false)
        .preserve_focus_on_press(true)
        .child(head)
        .child(ui::error(k, why))
}

fn card_view(s: &Shell, card: &Card, k: &Kit) -> El {
    let id = &card.vault;
    let runs = running(s) == Some(id);
    let mut title = match &card.remote {
        _ if runs => "Syncing…".to_owned(),
        Some(remote) => format!("{} on {}", words::new_commits(remote.count), remote.branch),
        None => "Sync".to_owned(),
    };
    if !is_open(s, id) {
        title = format!("{}: {title}", card.name);
    }
    let vault = id.clone();
    let later = IconButton::new(&icons::X)
        .variant(IconButtonVariant::Ghost)
        .label("Later")
        .help("Later")
        .disabled(runs)
        .on_press(move |s: &mut Shell| dismiss(s, &vault))
        .build(k)
        .key(format!("git-later-{id}"));
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            icon(&icons::CLOUD_DOWNLOAD, 16.0)
                .color(k.c.icon_accent)
                .a11y_hidden(),
        )
        .child(
            text(title.clone())
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .truncate()
                .grow(1.0),
        )
        .child(later);
    let mut body = col()
        .key(format!("git-card-{id}"))
        .role("status")
        .label(title)
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .fill(k.ext::<Colors>().sidebar)
        // Nothing under it takes the pointer, wherever it is pressed, and a
        // click changes no focus.
        .on_hover(|_: &mut Shell| {})
        .on_press(|_: &mut Shell, tx: &mut Tx| tx.live_only())
        .focusable(false)
        .preserve_focus_on_press(true)
        .child(head);
    if runs {
        return body;
    }
    if let Some(remote) = &card.remote {
        let line = |words: String, color| {
            text(words)
                .font(k.ty.ui_compact)
                .color(color)
                .truncate()
                .w_full()
        };
        let shown = remote.subjects.iter().take(SUBJECTS);
        let mut lines: Vec<El> = shown
            .map(|t| line(format!("• {t}"), k.c.text_base))
            .collect();
        let more = remote.count.saturating_sub(lines.len());
        if more > 0 {
            lines.push(line(format!("and {more} more"), k.c.text_muted));
        }
        body = body.child(col().key("subjects").w_full().gap(2.0).children(lines));
    }
    let kind = card.outcome.as_ref().map(|o| o.kind);
    if let Some(outcome) = &card.outcome {
        body = body.child(
            match outcome.kind {
                Kind::Done | Kind::Conflicts => ui::plain(k, outcome.text.clone()),
                Kind::Uncommitted | Kind::Failed => ui::error(k, outcome.text.clone()),
            }
            .key("outcome"),
        );
    }
    let vault = id.clone();
    let action = match kind {
        Some(Kind::Conflicts) => {
            let open = move |s: &mut Shell, tx: &mut Tx| conflicts::open(s, vault.clone(), tx);
            Some(widgets::primary("Resolve conflicts").on_press(open))
        }
        Some(Kind::Uncommitted) if is_open(s, id) => {
            let first = move |s: &mut Shell, tx: &mut Tx| commit_first(s, &vault, tx);
            Some(widgets::primary("Commit first…").on_press(first))
        }
        Some(Kind::Failed) => Some(sync_button("Try again", vault, s)),
        _ if card.remote.is_some() => Some(sync_button("Sync", vault, s)),
        _ => None,
    };
    let action = action.map(|button| button.build(k).key(format!("git-card-sync-{id}")));
    body.children(action.map(|button| row().key("action").w_full().justify_end().child(button)))
}

fn sync_button(label: &str, vault: String, s: &Shell) -> rune_kit::Button {
    widgets::primary(label)
        .disabled(running(s).is_some())
        .on_press(move |s: &mut Shell, tx: &mut Tx| run(s, vault.clone(), tx))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_sync_says_what_it_did() {
        let said = |report: Value| done_text(&report);
        let up = |pushed| json!({"outcome": "up_to_date", "remote_commits": 0, "pushed": pushed});
        assert_eq!(said(up(Value::Null)), "Already up to date.");
        assert_eq!(said(up(json!({}))), "Synced: local commits pushed.");
        let pulled = json!({"outcome": "fast_forward", "remote_commits": 1});
        assert_eq!(said(pulled), "Synced: 1 new commit pulled.");
        let merged = json!({"outcome": "merged", "remote_commits": 137, "pushed": {},
            "not_downloaded": ["a"]});
        assert_eq!(
            said(merged),
            "Synced: 137 new commits merged and pushed. 1 attachment is not downloaded yet; the \
             next sync tries again."
        );
    }

    #[test]
    fn a_notification_has_a_few_subjects() {
        let remote = Remote {
            branch: "main".into(),
            count: 137,
            subjects: ["a", "b", "c", "d"].map(str::to_owned).to_vec(),
        };
        let text = notification_text(&remote);
        assert_eq!(text, "• a\n• b\n• c\nand 134 more\nOpen Cerbo to sync.");
    }
}
