//! Draws the window with one of the dialogs of this crate, to look at it
//! without a vault of one's own: `shown selector --snap out.png`, with `light`
//! or `dark`, `--frames 20` to wait for what is read, `--script events.json` and
//! what else Rune takes. The names of the dialogs are in `open`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_shell::{Event, Plugin, Shell, Side, Start, Tab, VaultChoice, app, icons};
use cerbruno_testkit::TestHome;
use rune::Tx;
use serde_json::json;

fn has(name: &str) -> bool {
    std::env::args().any(|arg| arg == name)
}

fn run(s: &mut Shell, id: &str, tx: &mut Tx) {
    let action = s.actions().find(|a| a.id == id).expect("an action");
    s.run(action, tx);
}

/// Open what is asked for.
fn open(s: &mut Shell, tx: &mut Tx) {
    let actions = [
        ("selector", "vault.switch"),
        ("new", "vault.new"),
        ("clone", "vault.clone"),
        ("import", "vault.import"),
        ("info", "vault.info"),
        ("remove", "vault.remove"),
    ];
    for (_, action) in actions.iter().filter(|(name, _)| has(name)) {
        run(s, action, tx);
    }
    if has("agent") {
        s.emit(Event::ShowAgentSettings, tx);
    }
    if has("agilo") {
        s.show_panel(Side::Right, true);
        s.show_tab(Some("agent"));
    }
}

static OPENED: AtomicBool = AtomicBool::new(false);

static AROUND: Plugin = Plugin {
    name: "around",
    tabs: &[Tab {
        id: "agent",
        title: "Agent",
        icon: &icons::BOT,
        order: 4,
        badge: |_| None,
        view: |s, cx, _| (s.services().agent_setup)(s, cx),
    }],
    tick: Some(|s, _, tx| {
        let first = !OPENED.swap(true, Ordering::Relaxed);
        if first {
            open(s, tx);
        } else if has("--frames") {
            // So that the picture has what is still being read.
            std::thread::sleep(Duration::from_millis(100));
        }
        first
    }),
    ..Plugin::EMPTY
};

static PLUGINS: &[&Plugin] = &[&cerbruno_vaults::PLUGIN, &AROUND];

fn main() {
    let home = TestHome::new();
    if has("light") || has("dark") {
        let theme = if has("light") { "light" } else { "dark" };
        let settings = UiSettings {
            theme: Some(theme.into()),
            ..UiSettings::default()
        };
        save_ui_settings(home.dirs(), &settings).expect("saved");
    }
    let mut start = Start {
        wait: true,
        ..Start::default()
    };
    if !has("empty") {
        fill(&home, &mut start);
    }
    app(Shell::new(home.backend(), PLUGINS, start)).run();
}

/// Some vaults, the first of them open.
fn fill(home: &TestHome, start: &mut Start) {
    let vault = home.vault("notes");
    vault.mixed();
    vault.library();
    vault.attachments();
    vault.git_init();
    let long = home
        .path()
        .join("a/long/way/down/to/the/folder/of/all/notes");
    home.vault_in(&long, "notes");
    let gone = home.vault("lost");
    std::fs::remove_dir_all(gone.path()).expect("a removed vault");
    let id = &vault.entry().id;
    cerbo_core::agent::set_host_enabled(home.dirs(), id, true).expect("saved");
    for (folder, write) in [(&long, false), (&home.path().join("a"), true)] {
        let folder = folder.display().to_string();
        cerbo_core::agent::add_host_path_checked(home.dirs(), id, &folder, write).expect("saved");
    }
    home.opencode_settings(json!({"mcp": {
        "calendar": {"type": "local", "command": ["calendar-137"]},
        "weather": {"type": "remote", "url": "http://127.0.0.1:1/mcp"},
    }}));
    let gated = if has("rename") {
        home.unsuffixed_vault("Diary")
    } else if has("migrate") {
        home.old_layout_vault("archive")
    } else if has("shared") {
        let old = home.old_layout_vault("archive");
        std::fs::write(old.path().join("main.rs"), "").expect("a new file");
        old
    } else if has("fetch") {
        home.unfetched_vault("archive")
    } else {
        vault
    };
    let mut state = cerbo_core::state::load_state(home.dirs()).expect("the state");
    state.active_vault_id = Some(gated.entry().id.clone());
    cerbo_core::state::save_state(home.dirs(), &state).expect("saved");
    if has("gone-move") {
        let file = cerbo_core::vault_move::progress_path(&home.dirs().config_dir);
        let (from, to) = (gated.path(), home.path().join("moved/notes.cerbo"));
        let text = format!(
            "id = {:?}\nfrom = {:?}\nto = {:?}\nstate = \"renaming\"\n",
            gated.entry().id,
            from.display().to_string(),
            to.display().to_string()
        );
        std::fs::write(file, text).expect("a new file");
    }
    start.vault = VaultChoice::Last;
}
