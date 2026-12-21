//! Background fetch in the daemon (change `add-vault-git`, tasks 8.1–8.2;
//! spec `vault-git`, "Background fetch", "Notify about remote changes";
//! design D8): a timer per vault fetches `origin` on open and then at the
//! vault's interval, never touches the working tree or the local branch, and
//! announces each new remote head once with `RemoteAhead`. Remotes are local
//! bare repositories; no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::{self, fetch, git2};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ClientKind, Event};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::{layout, CerboContext};
use cerboid::fetch::Interval;
use cerboid::{Config, Running};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Env {
    tmp: tempfile::TempDir,
    ctx: CerboContext,
    paths: DaemonPaths,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
    let paths = DaemonPaths::in_dir(tmp.path().join("run").join("cerbo"));
    Env { tmp, ctx, paths }
}

fn author() -> git2::Signature<'static> {
    git2::Signature::now("Test User", "test@example.com").unwrap()
}

/// The vault served by the daemon (`desktop`), another machine's clone of the
/// same repository (`laptop`) and the page both have.
struct Vaults {
    id: String,
    desktop: PathBuf,
    laptop: PathBuf,
    page: String,
}

impl Env {
    fn start(&self, interval: Interval) -> Running {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        config.git_fetch = interval;
        cerboid::spawn(config).unwrap().expect("no other daemon runs")
    }

    fn app(&self) -> Client {
        let mut client = Client::connect(&self.paths.socket, ClientKind::App, Some("desktop")).unwrap();
        client.call(Call::Subscribe { vault: None, remote_changes: true }).unwrap();
        client
    }

    /// A registered git-backed vault pushed to a bare repository, and a clone
    /// of that repository on "another machine".
    fn vaults(&self) -> Vaults {
        let bare = self.tmp.path().join("srv").join("notes.git");
        git2::Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
        let url = bare.to_string_lossy().into_owned();

        let path = self.tmp.path().join("vaults").join("desktop.cerbo");
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, "notes".to_string(), false).unwrap();
        let page_ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: self.ctx.cache_dir.clone() };
        let page = cerbo_core::page::page_create(&page_ctx, "Berlin trip".to_string()).unwrap();
        cerbo_core::page::page_write(&page_ctx, page.clone(), "day one\n".to_string()).unwrap();
        git::init(&vault.path, Some(&url), &author()).unwrap();
        git::open(&vault.path).unwrap().push(None).unwrap();

        let laptop = self.tmp.path().join("laptop");
        git2::Repository::clone(&url, &laptop).unwrap();
        Vaults { id: vault.id, desktop: vault.path, laptop, page }
    }
}

impl Vaults {
    /// Commit a change to the page on the laptop and push it; the new head.
    fn push_from_laptop(&self, text: &str, subject: &str) -> String {
        std::fs::write(layout::object_dir(&self.laptop, &self.page).join(layout::PAGE_FILE), text).unwrap();
        let repo = git::open(&self.laptop).unwrap();
        let id = repo.commit_vault_data(subject, &author()).unwrap().unwrap();
        repo.push(None).unwrap();
        id.to_string()
    }
}

/// Every file of the vault outside the git directory, with its bytes, and
/// HEAD and the local branch.
fn local_state(root: &Path) -> (BTreeMap<String, Vec<u8>>, String, String) {
    let mut files = BTreeMap::new();
    collect(root, root, &mut files);
    let repo = git2::Repository::open(root).unwrap();
    let head = repo.head().unwrap();
    let branch = repo.refname_to_id("refs/heads/main").unwrap().to_string();
    (files, head.name().unwrap().to_string(), branch)
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() && entry.file_name() != ".git" {
            collect(root, &path, out);
        } else if kind.is_file() {
            out.insert(path.strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(&path).unwrap());
        }
    }
}

fn remote_ref(root: &Path) -> Option<String> {
    git2::Repository::open(root).unwrap().refname_to_id("refs/remotes/origin/main").ok().map(|id| id.to_string())
}

/// The `RemoteAhead` events that arrive on `client` within `within`.
fn remote_ahead_events(client: &mut Client, within: Duration, stop_at_first: bool) -> Vec<Event> {
    let deadline = Instant::now() + within;
    let mut out = Vec::new();
    while Instant::now() < deadline {
        if let Some(event) = client.next_event(Duration::from_millis(100)).unwrap()
            && matches!(event, Event::RemoteAhead { .. })
        {
            out.push(event);
            if stop_at_first {
                break;
            }
        }
    }
    out
}

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out waiting for {what}");
}

#[test]
fn new_remote_commits_are_announced_once_per_remote_head_and_leave_the_vault_alone() {
    let env = env();
    let vaults = env.vaults();
    vaults.push_from_laptop("day one\nday two\n", "Edit \"Berlin trip\"");
    let second = vaults.push_from_laptop("day one\nday two\nday three\n", "Edit \"Berlin trip\" again");
    // An uncommitted edit on the desktop stays as it is.
    std::fs::write(layout::object_dir(&vaults.desktop, &vaults.page).join(layout::PAGE_FILE), "draft\n").unwrap();
    let before = local_state(&vaults.desktop);

    let _daemon = env.start(Interval::Every(Duration::from_millis(150)));
    let mut app = env.app();
    // An agent hears page events of its vault only, never remote changes.
    let mut agent =
        Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("claude"), &vaults.id).unwrap();
    agent.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();

    let first = remote_ahead_events(&mut app, Duration::from_secs(10), true);
    let [Event::RemoteAhead { vault, branch, head, count, subjects }] = first.as_slice() else {
        panic!("expected one RemoteAhead, got {first:?}")
    };
    assert_eq!(vault, &vaults.id);
    assert_eq!(branch, "main");
    assert_eq!(head, &second);
    assert_eq!(*count, 2);
    assert_eq!(subjects, &vec!["Edit \"Berlin trip\" again".to_string(), "Edit \"Berlin trip\"".to_string()]);
    assert_eq!(remote_ref(&vaults.desktop).as_deref(), Some(second.as_str()));
    assert_eq!(local_state(&vaults.desktop), before, "the fetch changed a vault file or the local branch");
    // Noted right after the event went out.
    wait_until("the announced head to be noted", || fetch::is_announced(&env.ctx, &vaults.id, &second));
    assert!(fetch::last_fetched(&env.ctx, &vaults.id).is_some());

    // Later fetches find the same remote head: no new notification.
    let again = remote_ahead_events(&mut app, Duration::from_millis(1200), false);
    assert!(again.is_empty(), "the same remote head was announced again: {again:?}");

    // A new remote head is announced, with every commit the branch lacks.
    let third = vaults.push_from_laptop("day four\n", "Edit \"Berlin trip\" once more");
    let next = remote_ahead_events(&mut app, Duration::from_secs(10), true);
    let [Event::RemoteAhead { head, count, subjects, .. }] = next.as_slice() else {
        panic!("expected one RemoteAhead, got {next:?}")
    };
    assert_eq!(head, &third);
    assert_eq!(*count, 3);
    assert_eq!(subjects[0], "Edit \"Berlin trip\" once more");
    assert_eq!(local_state(&vaults.desktop), before);

    let heard = remote_ahead_events(&mut agent, Duration::from_millis(300), false);
    assert!(heard.is_empty(), "an agent connection got {heard:?}");
}

#[test]
fn a_remote_head_is_not_used_up_by_clients_that_do_not_show_it() {
    let env = env();
    let vaults = env.vaults();
    let other = env.tmp.path().join("vaults").join("other.cerbo");
    let (other, _) = cerbo_core::vault::vault_create(&env.ctx, &other, "other".to_string(), false).unwrap();
    let head = vaults.push_from_laptop("day two\n", "Edit \"Berlin trip\"");

    let _daemon = env.start(Interval::Every(Duration::from_millis(100)));
    // Connected while the remote head is fetched and broadcast: an agent, an
    // app that did not ask for remote changes (`cerbo agent run`, a desktop
    // that cannot show them yet) and one that asked for another vault only.
    let mut agent =
        Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("claude"), &vaults.id).unwrap();
    agent.call(Call::Subscribe { vault: None, remote_changes: true }).unwrap();
    let mut plain = Client::connect(&env.paths.socket, ClientKind::App, Some("cli")).unwrap();
    plain.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();
    let mut elsewhere = Client::connect(&env.paths.socket, ClientKind::App, Some("desktop")).unwrap();
    elsewhere.call(Call::Subscribe { vault: Some(other.id.clone()), remote_changes: true }).unwrap();
    wait_until("the fetch", || remote_ref(&vaults.desktop).as_deref() == Some(head.as_str()));
    // Several ticks go by.
    for client in [&mut agent, &mut plain, &mut elsewhere] {
        let heard = remote_ahead_events(client, Duration::from_millis(400), false);
        assert!(heard.is_empty(), "a client that does not show remote changes got {heard:?}");
    }
    assert!(!fetch::is_announced(&env.ctx, &vaults.id, &head), "noted as announced though nobody was told");

    // A client that shows remote changes still hears of it, and only then is
    // it noted.
    let mut app = env.app();
    let heard = remote_ahead_events(&mut app, Duration::from_secs(10), true);
    let [Event::RemoteAhead { head: announced, .. }] = heard.as_slice() else {
        panic!("expected one RemoteAhead, got {heard:?}")
    };
    assert_eq!(announced, &head);
    wait_until("the announced head to be noted", || fetch::is_announced(&env.ctx, &vaults.id, &head));
}

#[test]
fn a_restarted_daemon_does_not_announce_the_same_remote_head_again() {
    let env = env();
    let vaults = env.vaults();
    vaults.push_from_laptop("day two\n", "Edit \"Berlin trip\"");

    let daemon = env.start(Interval::Every(Duration::from_millis(150)));
    let mut app = env.app();
    assert_eq!(remote_ahead_events(&mut app, Duration::from_secs(10), true).len(), 1);
    drop(app);
    daemon.stop().unwrap();

    let _daemon = env.start(Interval::Every(Duration::from_millis(150)));
    let mut app = env.app();
    let again = remote_ahead_events(&mut app, Duration::from_millis(1200), false);
    assert!(again.is_empty(), "announced again after a restart: {again:?}");
}

#[test]
fn the_vault_is_fetched_when_it_opens_and_not_at_all_with_interval_zero() {
    // Default: fetched on open (the 15-minute timer has not fired yet).
    let env_on = env();
    let on = env_on.vaults();
    let pushed = on.push_from_laptop("day two\n", "Edit");
    let _daemon = env_on.start(Interval::FromVault);
    wait_until("the fetch on open", || remote_ref(&on.desktop).as_deref() == Some(pushed.as_str()));
    drop(_daemon);

    // `fetch_interval_minutes = 0` in the vault's cerbo.toml: never fetched.
    let env_off = env();
    let off = env_off.vaults();
    let config = layout::config_file(&off.desktop);
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("\n[git]\nfetch_interval_minutes = 0\n");
    std::fs::write(&config, text).unwrap();
    let before = remote_ref(&off.desktop);
    off.push_from_laptop("day two\n", "Edit");
    let _daemon = env_off.start(Interval::FromVault);
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(remote_ref(&off.desktop), before, "a vault with fetch turned off was fetched");
}

#[test]
fn a_vault_without_git_is_served_without_fetching() {
    let env = env();
    let path = env.tmp.path().join("vaults").join("plain.cerbo");
    let (vault, _) = cerbo_core::vault::vault_create(&env.ctx, &path, "plain".to_string(), false).unwrap();
    let _daemon = env.start(Interval::Every(Duration::from_millis(50)));
    let mut app = env.app();
    assert!(remote_ahead_events(&mut app, Duration::from_millis(400), false).is_empty());
    assert!(!vault.path.join(".git").exists());
    assert_eq!(fetch::last_fetched(&env.ctx, &vault.id), None);
}

#[test]
fn a_head_fetched_before_the_window_listened_is_announced_when_it_subscribes() {
    // The 15-minute timer: only the fetch on open runs during the test, and
    // nobody shows remote changes while it does (add-vault-git 9.3: the
    // desktop subscribes with `remote_changes` once its window listens).
    let env = env();
    let vaults = env.vaults();
    let head = vaults.push_from_laptop("day two\n", "Edit \"Berlin trip\"");
    let _daemon = env.start(Interval::FromVault);
    wait_until("the fetch on open", || remote_ref(&vaults.desktop).as_deref() == Some(head.as_str()));
    let mut early = Client::connect(&env.paths.socket, ClientKind::App, Some("desktop")).unwrap();
    early.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();
    assert!(remote_ahead_events(&mut early, Duration::from_millis(300), false).is_empty());
    assert!(!fetch::is_announced(&env.ctx, &vaults.id, &head));

    // The window listens now: the head is announced at once, no new fetch.
    early.call(Call::Subscribe { vault: None, remote_changes: true }).unwrap();
    let heard = remote_ahead_events(&mut early, Duration::from_secs(5), true);
    let [Event::RemoteAhead { head: announced, count, subjects, .. }] = heard.as_slice() else {
        panic!("expected one RemoteAhead, got {heard:?}")
    };
    assert_eq!(announced, &head);
    assert_eq!(*count, 1);
    assert_eq!(subjects, &vec!["Edit \"Berlin trip\"".to_string()]);
    wait_until("the announced head to be noted", || fetch::is_announced(&env.ctx, &vaults.id, &head));

    // Subscribing again does not announce the same head again.
    let mut later = env.app();
    assert!(remote_ahead_events(&mut later, Duration::from_millis(600), false).is_empty());
}
