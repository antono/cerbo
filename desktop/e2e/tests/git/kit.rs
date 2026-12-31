//! What the git tests share.

use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The page of the fixture vault, inside it.
pub fn page_file(uuid: &str) -> String {
    format!("vault/{uuid}/page.md")
}

/// What git says about a folder.
pub fn git_says(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stderr(Stdio::inherit())
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}

pub fn head(dir: &Path) -> String {
    git_says(dir, &["rev-parse", "HEAD"])
}

pub fn head_message(dir: &Path) -> String {
    git_says(dir, &["log", "-1", "--format=%B"])
}

pub fn is_clean(dir: &Path) -> bool {
    git_says(dir, &["status", "--porcelain"]).is_empty()
}

pub fn append(file: &Path, line: &str) {
    writeln!(fs::File::options().append(true).open(file).unwrap(), "\n{line}").unwrap();
}

/// Waits longer than one background round of the app takes.
pub fn eventually<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        if let Some(it) = ready() {
            return it;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The fixture vault as a repository, and a name for its commits.
pub fn repository() -> Setup {
    let setup = nameless();
    setup.config("git.toml", "[user]\nname = \"E2E User\"\nemail = \"e2e@example.com\"\n");
    setup
}

/// [`repository`] without a name and an email anywhere.
pub fn nameless() -> Setup {
    let setup = Setup::new().vault().env("CERBO_TEST_FETCH_INTERVAL_MS", "1000");
    commit_all(&setup.vault_path());
    setup
}

/// Give the vault a remote, and answer another clone of it: "the laptop".
pub fn with_remote(setup: &Setup) -> Laptop {
    let root = setup.root().to_owned();
    fs::create_dir_all(root.join("srv")).unwrap();
    let (bare, laptop) = (root.join("srv/notes.git"), root.join("laptop"));
    git(&root, &["init", "--quiet", "--bare", "--initial-branch=main", bare.to_str().unwrap()]);
    git(&setup.vault_path(), &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(&setup.vault_path(), &["push", "--quiet", "-u", "origin", "main"]);
    git(&root, &["clone", "--quiet", bare.to_str().unwrap(), laptop.to_str().unwrap()]);
    Laptop { dir: laptop, bare }
}

pub struct Laptop {
    pub dir: PathBuf,
    pub bare: PathBuf,
}

impl Laptop {
    /// Change something there, commit it as `subject` and push.
    pub fn push(&self, subject: &str, change: impl FnOnce(&Path)) -> String {
        git(&self.dir, &["pull", "--quiet", "--ff-only", "origin", "main"]);
        change(&self.dir);
        git(&self.dir, &["add", "--all"]);
        git(&self.dir, &["commit", "--quiet", &format!("--message={subject}")]);
        git(&self.dir, &["push", "--quiet", "origin", "main"]);
        head(&self.dir)
    }

    /// The commit the remote's branch is at.
    pub fn remote_head(&self) -> String {
        git_says(&self.bare, &["rev-parse", "refs/heads/main"])
    }
}

/// OpenCode is the scripted agent; `turns` is what it does with each prompt.
pub fn agent_script(root: &Path, turns: &Value) {
    let home = root.join("data/cerbo/agents/opencode/home");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("fake-acp-script.json"), json!({ "turns": turns }).to_string()).unwrap();
}

/// Let the scripted agent be found.
pub fn with_agent(setup: &Setup, turns: &Value) {
    let daemon = std::env::var_os("CERBOID_BIN").map_or_else(
        || std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("cerboid"),
        PathBuf::from,
    );
    let agent = daemon.with_file_name("fake-acp-agent");
    assert!(agent.exists(), "{} is not built", agent.display());
    let others: String =
        ["claude", "agilo", "codex", "antigravity"].map(|a| format!("{a} = \"/nonexistent/{a}\"\n")).concat();
    setup.config("agents.toml", &format!("[agent]\nsandbox = \"none\"\nopencode = {agent:?}\n{others}"));
    fs::create_dir_all(setup.root().join("data/opencode")).unwrap();
    fs::write(setup.root().join("data/opencode/auth.json"), "{}").unwrap();
    agent_script(setup.root(), turns);
}

/// What the git indicator says in words.
pub fn indicator(app: &App) -> String {
    app.find("git-status").map(|n| n.text().to_owned()).unwrap_or_default()
}

pub fn wait_indicator(app: &App, words: &str) {
    let deadline = Instant::now() + Duration::from_secs(40);
    while !indicator(app).contains(words) {
        assert!(Instant::now() < deadline, "the indicator says “{}”, not “{words}”", indicator(app));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Wait until the app has opened the vault, and commit what opening it changed.
pub fn start_clean(setup: Setup) -> App {
    let app = setup.start();
    app.wait_state("listsLoaded", &json!(true));
    app.get("git-status");
    commit_leftovers(&app.vault());
    wait_indicator(&app, "no changes to commit");
    app
}

pub fn commit_leftovers(vault: &Path) {
    if !is_clean(vault) {
        git(vault, &["add", "--all"]);
        git(vault, &["commit", "--quiet", "--message=after open"]);
    }
}

/// Change the fixture's page, as another program would.
pub fn edit_page(app: &App, line: &str) {
    append(&app.vault().join(page_file(TEST_PAGE)), line);
}

/// The texts of every shown widget of this name.
pub fn texts(app: &App, name: &str) -> Vec<String> {
    app.tree().iter().filter(|n| n.name() == name && n.visible()).map(|n| n.text().to_owned()).collect()
}

/// Wait for the notice of the open vault to have this title.
pub fn wait_notice(app: &App, title: &str) {
    eventually(&format!("the notice “{title}”"), || app.find_text(title));
}

pub fn close_notice(app: &App) {
    app.click(&format!("notices-remote-{VAULT_ID}-close"));
    app.gone(&format!("notices-remote-{VAULT_ID}"));
}

pub fn open_page(app: &App) {
    app.click_text("Index");
    app.wait_state("open", &json!(TEST_PAGE));
}

/// The page as it is on disk.
pub fn on_disk(app: &App) -> String {
    fs::read_to_string(app.vault().join(page_file(TEST_PAGE))).unwrap()
}

/// The app in the dark style, for a look at both.
pub fn dark(setup: &Setup) {
    setup.config("ui.toml", "theme = \"dark\"\n[windowBounds]\nwidth = 1200.0\nheight = 760.0\n");
}

/// Run the command with this id, found by its words in the search dialog.
pub fn command(app: &App, id: &str, words: &str) {
    app.key("ctrl+shift+p");
    app.wait("the commands", || app.find("search-row-search.pages"));
    app.type_text(words);
    let row = format!("search-row-{id}");
    app.wait("the command", || app.find("search-row-search.pages").is_none().then(|| app.find(&row)).flatten());
    app.click(&row);
}
