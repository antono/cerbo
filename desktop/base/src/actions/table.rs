//! The app's actions with their labels, words and hotkeys: those of inventory
//! `shell.md`, 3.1, with labels in Header Capitalization and GNOME's standard
//! keys added. E2e tests rely on the texts.

use super::{Action, Hotkey, OverDialogs, Physical, Scope};
use crate::scale::percent;
use crate::{AppMsg, AppState, Mode, Overlay, Panel, icons, zoom_in, zoom_out};
use cerbo_core::object::ObjectType;

/// The menu about the open page (`view-more-symbolic`).
pub const PAGE_MENU: &[&[&str]] = &[&["page.rename", "page.move"], &["page.copyLink", "page.reveal"], &["page.delete"]];

/// The primary menu (`open-menu-symbolic`, F10). The HIG wants the last
/// section like this; Quit is not in it, and what makes something is in
/// [`NEW_MENU`].
pub const PRIMARY_MENU: &[&[&str]] = &[
    &["search.commands", "sparql.console"],
    &["vault.info", "vault.history", "vault.trash"],
    &["git.credentials", "git.identity"],
    &["view.zoomIn", "view.zoomOut", "view.zoomReset"],
    &["theme.toggle"],
    &["app.preferences", "help.shortcuts", "app.about"],
];

/// The New menu (`list-add-symbolic`) of the sidebar.
pub const NEW_MENU: &[&[&str]] =
    &[&["page.new", "object.new.view", "object.new.database", "object.new.canvas"], &["folder.new"]];

const CLOSE: OverDialogs = OverDialogs::CloseFirst;
const KEEP: OverDialogs = OverDialogs::Keep;

fn vault(s: &AppState) -> bool {
    s.vault().is_some()
}

fn page(s: &AppState) -> bool {
    s.page().is_some()
}

pub(super) fn standard() -> Vec<Action> {
    let key = |k: &'static [&'static str]| Hotkey::named(k);
    let mut all = vec![
        Action::new("search.pages", "Search Pages", icons::SEARCH, AppMsg::ToggleSearch { prefill: String::new() })
            .hotkey(key(&["p"]).ctrl())
            .toggles("search-dialog")
            .synonyms(&["find", "open page", "go to"])
            .help("Open page search"),
        Action::new(
            "search.commands",
            "Show All Commands",
            icons::COMMANDS,
            AppMsg::ToggleSearch { prefill: ">".into() },
        )
        .hotkey(key(&["p"]).ctrl().shift().over_dialogs(CLOSE))
        .toggles("search-dialog")
        .synonyms(&["command palette"])
        .hidden()
        .help("Search commands (command mode)"),
        Action::new("search.text", "Search Text of Pages", icons::SEARCH, AppMsg::ToggleSearch { prefill: "?".into() })
            .hotkey(key(&["f"]).ctrl())
            .toggles("search-dialog")
            .synonyms(&["find", "full text", "content"])
            .help("Search the text of pages"),
        Action::new("search.clearHistory", "Clear Search History", icons::PANEL_HISTORY, AppMsg::ClearSearchHistory)
            .synonyms(&["forget recent", "recent pages"])
            .when(vault),
        // ── Vault ──────────────────────────────────────────────────────────
        Action::new("vault.switch", "Switch Vault…", icons::FOLDER_OPEN, AppMsg::ToggleVaultSelector)
            .hotkey(key(&["o"]).ctrl())
            .toggles("vault-selector-dialog")
            .synonyms(&["open vault", "vault selector"])
            .help("Open vault selector"),
        Action::new("vault.add", "Add Vault…", icons::ADD, AppMsg::AddVault)
            .hotkey(key(&["o"]).ctrl().shift())
            .synonyms(&["new vault", "register vault"])
            .help("Add a vault"),
        Action::new("vault.new", "New Vault…", icons::NEW_FOLDER, AppMsg::NewVault).synonyms(&[
            "create vault",
            "vault storage",
            "empty vault",
        ]),
        Action::new("vault.clone", "Add Vault From Git…", icons::GIT, AppMsg::CloneVault).synonyms(&[
            "clone",
            "git clone",
            "repository",
            "remote",
            "forge",
            "new vault",
        ]),
        Action::new("vault.info", "Vault Info", icons::VAULT, AppMsg::VaultInfo { vault: None })
            .synonyms(&["vault", "size", "disk", "statistics", "stats", "path", "git", "commits", "objects"])
            .when(vault),
        Action::new(
            "vault.showFolder",
            "Open Vault in File Manager",
            icons::FOLDER_OPEN,
            AppMsg::ShowVaultFolder { vault: None },
        )
        .synonyms(&[
            "show folder",
            "show vault folder",
            "reveal",
            "open folder",
            "vault path",
            "vault storage",
            "where",
        ])
        .when(vault),
        Action::new(
            "vault.remove",
            "Remove Vault From List…",
            icons::TAKE_OFF,
            AppMsg::AskRemoveVaults { vaults: Vec::new() },
        )
        .msg_from(|e| AppMsg::AskRemoveVaults { vaults: e.state.vault.iter().cloned().collect() })
        .synonyms(&["delete vault", "forget vault", "unregister", "remove vault", "close vault"])
        .when(vault)
        .destructive(),
        Action::new("vault.import", "Import Vault…", icons::IMPORT, AppMsg::ImportVault).synonyms(&[
            "obsidian",
            "tolaria",
            "import notes",
            "import obsidian vault",
        ]),
        // ── Panels and mode ────────────────────────────────────────────────
        Action::new("panel.left", "", icons::SIDEBAR, AppMsg::ToggleTree)
            .label_from(|e| if e.state.tree_shown { "Hide Sidebar" } else { "Show Sidebar" }.into())
            .pressed(|s| s.tree_shown)
            .hotkey(Hotkey::physical(Physical::Backslash).ctrl())
            .synonyms(&["page tree", "sidebar", "left panel", "toggle"])
            .also(key(&["f9"]))
            .help("Show or hide the sidebar"),
        Action::new("panel.right", "", icons::RIGHT_PANEL, AppMsg::ToggleRightPanel)
            .label_from(|e| if e.state.right_shown { "Hide Right Panel" } else { "Show Right Panel" }.into())
            .pressed(|s| s.right_shown)
            .hotkey(Hotkey::physical(Physical::Backslash).ctrl().shift())
            .synonyms(&["right panel", "backlinks", "similar", "attachments", "files", "toggle"])
            .help("Show or hide the right panel"),
    ];
    let tabs: [(Panel, &str, &str, &[&str]); 5] = [
        (Panel::Attachments, "panel.right.attachments", "Show Attachments", &["right panel", "tab", "attachments"]),
        (Panel::Links, "panel.right.links", "Show Links", &["right panel", "tab", "links"]),
        (Panel::Outline, "panel.right.outline", "Show Outline", &["right panel", "tab", "outline"]),
        (Panel::Agent, "panel.right.agent", "Show Agent", &["right panel", "tab", "agent"]),
        (Panel::History, "panel.right.history", "Show History", &["right panel", "tab", "history"]),
    ];
    let help = [
        "Show Attachments (hide the right panel if already shown)",
        "Show Links (hide the right panel if already shown)",
        "Show Outline (hide the right panel if already shown)",
        "Show Agent (hide the right panel if already shown)",
        "Show History (hide the right panel if already shown)",
    ];
    for (i, (panel, id, label, words)) in tabs.into_iter().enumerate() {
        all.push(
            Action::new(id, label, panel.icon(), AppMsg::TogglePanel(panel))
                .hotkey(Hotkey::physical(Physical::Digit(i as u8 + 1)).ctrl().alt())
                .synonyms(words)
                .when(move |s| s.panels().contains(&panel))
                .help(help[i]),
        );
    }
    all.extend([
        Action::new("page.mode", "", "", AppMsg::ToggleMode)
            .label_from(|e| if e.state.mode == Mode::Write { "Switch to Preview" } else { "Switch to Write" }.into())
            .icon_from(|e| if e.state.mode == Mode::Write { icons::READ } else { icons::EDIT })
            .hotkey(key(&["e"]).ctrl())
            .synonyms(&["edit", "preview", "read", "mode", "toggle"])
            .when(AppState::has_modes)
            .help("Switch between edit and preview"),
        // ── Navigation ─────────────────────────────────────────────────────
        Action::new("nav.back", "Go Back", icons::BACK, AppMsg::Back)
            .hotkey(key(&["left"]).alt().scope(Scope::NoInput).shown("←"))
            .synonyms(&["history", "previous"])
            .when(|s| s.step_towards(-1).is_some())
            .help("Go back in history"),
        Action::new("nav.forward", "Go Forward", icons::FORWARD, AppMsg::Forward)
            .hotkey(key(&["right"]).alt().scope(Scope::NoInput).shown("→"))
            .synonyms(&["history", "next"])
            .when(|s| s.step_towards(1).is_some())
            .help("Go forward in history"),
        Action::new("nav.next", "Next Page", icons::DOWN, AppMsg::Step(1))
            .hotkey(key(&["j"]).shift().scope(Scope::Preview).shown("J"))
            .synonyms(&["down"])
            // Attachments, databases and canvases are rows as well.
            .when(|s| s.open_uuid().is_some())
            .help("Next page (Vim-style)"),
        Action::new("nav.prev", "Previous Page", icons::UP, AppMsg::Step(-1))
            .hotkey(key(&["k"]).shift().scope(Scope::Preview).shown("K"))
            .synonyms(&["up"])
            // Attachments, databases and canvases are rows as well.
            .when(|s| s.open_uuid().is_some())
            .help("Previous page (Vim-style)"),
        // ── Page ───────────────────────────────────────────────────────────
        Action::new("page.new", "New Note", icons::NEW_NOTE, AppMsg::NewNote { folder: None })
            .hotkey(key(&["n"]).ctrl().over_dialogs(CLOSE))
            .synonyms(&["create note", "add note", "new page", "create page", "add page"])
            .when(vault)
            .help("Create new note"),
        Action::new("page.rename", "Rename…", icons::RENAME, AppMsg::AskRename { uuid: None })
            .hotkey(key(&["r"]).scope(Scope::Preview))
            .synonyms(&["title", "rename page"])
            .when(page)
            .help("Rename current note"),
        Action::new("page.move", "Move…", icons::MOVE, AppMsg::AskMove { uuid: None })
            .hotkey(key(&["m"]).scope(Scope::Preview))
            .synonyms(&["folder", "path", "move page"])
            .when(page)
            .help("Move current note to a folder"),
        Action::new("page.copyLink", "Copy Link", icons::LINK, AppMsg::CopyLink)
            .synonyms(&["copy page link", "clipboard", "reference"])
            .when(page),
        Action::new("page.reveal", "Reveal in Sidebar", icons::LOCATE, AppMsg::ShowTree)
            .msg_from(|e| AppMsg::Reveal { uuid: e.state.page().unwrap_or_default().into() })
            .synonyms(&["show in tree", "locate", "sidebar"])
            .when(page),
        Action::new("page.delete", "Move to Trash", icons::DELETE, AppMsg::Delete { uuid: None })
            .hotkey(key(&["delete", "backspace"]).scope(Scope::Preview).shown("Del"))
            .synonyms(&["remove", "trash", "delete page"])
            .when(page)
            .destructive()
            .help("Delete current note"),
        Action::new("folder.new", "New Folder…", icons::NEW_FOLDER, AppMsg::AskNewFolder { parent: String::new() })
            .synonyms(&["create folder", "add folder", "directory"])
            .when(vault),
        Action::new(
            "object.new.view",
            "New View",
            icons::VIEW,
            AppMsg::NewObject { object_type: ObjectType::View, folder: None },
        )
        .synonyms(&["create view", "add view"])
        .when(vault),
        Action::new(
            "object.new.database",
            "New Database",
            icons::DATABASE,
            AppMsg::NewObject { object_type: ObjectType::Database, folder: None },
        )
        .synonyms(&["create database", "add database"])
        .when(vault),
        Action::new(
            "object.new.canvas",
            "New Canvas",
            icons::CANVAS,
            AppMsg::NewObject { object_type: ObjectType::Canvas, folder: None },
        )
        .synonyms(&["create canvas", "add canvas"])
        .when(vault),
        Action::new("view.rename", "Rename View…", icons::RENAME, AppMsg::AskRenameView { view: None })
            .synonyms(&["view title", "sidebar view"])
            .when(AppState::has_own_view),
        Action::new("view.delete", "Move View to Trash", icons::DELETE, AppMsg::DeleteView { view: None })
            .synonyms(&["remove view", "sidebar view"])
            .when(AppState::has_own_view)
            .destructive(),
        // ── App ────────────────────────────────────────────────────────────
        // Named after the style it switches to.
        Action::new("theme.toggle", "", "", AppMsg::ToggleTheme)
            .label_from(|e| if e.dark { "Light Style" } else { "Dark Style" }.into())
            .icon_from(|e| if e.dark { icons::LIGHT } else { icons::DARK })
            .hotkey(key(&["t"]).ctrl().over_dialogs(KEEP))
            .synonyms(&["theme", "dark", "light", "appearance", "color"])
            .help("Toggle light/dark theme"),
        // Plain Ctrl+- stays free for the editor, so Shift is part of these.
        Action::new("view.zoomIn", "", icons::ZOOM_IN, AppMsg::ZoomIn)
            .label_from(|e| format!("Zoom In ({})", percent(zoom_in(e.zoom))))
            .hotkey(Hotkey::physical(Physical::Equal).ctrl().shift().over_dialogs(KEEP))
            .synonyms(&["zoom", "scale", "bigger", "enlarge", "larger", "interface size"])
            .help("Enlarge the interface (up to 200%)"),
        Action::new("view.zoomOut", "", icons::ZOOM_OUT, AppMsg::ZoomOut)
            .label_from(|e| format!("Zoom Out ({})", percent(zoom_out(e.zoom))))
            .hotkey(Hotkey::physical(Physical::Minus).ctrl().shift().over_dialogs(KEEP))
            .synonyms(&["zoom", "scale", "smaller", "shrink", "interface size"])
            .help("Shrink the interface (down to 50%)"),
        Action::new("view.zoomReset", "Reset Zoom (100%)", icons::ZOOM_RESET, AppMsg::SetZoom(1.0))
            .hotkey(Hotkey::physical(Physical::Digit(0)).ctrl().shift().over_dialogs(KEEP))
            .synonyms(&["zoom", "scale", "actual size", "default size", "100%"])
            .help("Reset the interface zoom to 100%"),
        Action::new("sparql.console", "SPARQL Console", icons::DATABASE, AppMsg::ToggleSparql)
            .hotkey(key(&["e"]).ctrl().shift().over_dialogs(CLOSE))
            .toggles("sparql-dialog")
            .synonyms(&["query", "graph", "rdf"])
            .help("SPARQL console"),
        Action::new("git.commit", "Commit Changes…", icons::COMMIT, AppMsg::ToggleCommit)
            .toggles("commit-dialog")
            .synonyms(&["git", "commit", "save version", "record changes"])
            .when(AppState::is_git_backed),
        Action::new("git.sync", "Sync With Remote", icons::SYNC, AppMsg::SyncVault)
            .synonyms(&["git", "sync", "pull", "push", "fetch", "merge", "remote"])
            .when(AppState::is_git_backed),
        Action::new("git.credentials", "Git Credentials…", icons::KEY, AppMsg::ToggleGitCredentials)
            .synonyms(&["git", "token", "logout", "sign out", "forget", "password", "remote"]),
        Action::new("git.identity", "Git Name and Email…", icons::PERSON, AppMsg::ToggleGitIdentity).synonyms(&[
            "git",
            "author",
            "identity",
            "user name",
            "email",
            "commit author",
        ]),
        Action::new("app.preferences", "Preferences", icons::PREFERENCES, AppMsg::ShowPreferences { page: None })
            .hotkey(key(&[","]).ctrl())
            .toggles("preferences-dialog")
            .synonyms(&["settings", "options", "configuration"])
            .help("Preferences"),
        Action::new("help.shortcuts", "Keyboard Shortcuts", icons::KEYBOARD, AppMsg::ShowHelp)
            .hotkey(key(&["f1"]).over_dialogs(CLOSE))
            .also(key(&["?"]).ctrl().shift().over_dialogs(CLOSE))
            .toggles("shortcuts-dialog")
            .synonyms(&["help", "hotkeys", "keys"])
            .help("Show this help"),
        Action::new("app.about", "About Cerbo", icons::ABOUT, AppMsg::ShowAbout)
            .synonyms(&["version", "about", "build", "commit", "git hash"]),
        Action::new("app.quit", "Quit", icons::QUIT, AppMsg::AskQuit)
            .hotkey(key(&["q"]).ctrl())
            .also(key(&["w"]).ctrl())
            .synonyms(&["exit", "close", "quit cerbo"])
            .help("Quit application"),
    ]);
    // Two doors to the same rooms the tree has; today they have no command.
    all.extend([
        Action::new("vault.history", "Vault History", icons::COMMIT, AppMsg::ToggleOverlay(Overlay::History))
            .when(AppState::is_git_backed)
            .hidden(),
        Action::new("vault.trash", "Trash", icons::DELETE, AppMsg::ToggleOverlay(Overlay::Trash)).when(vault).hidden(),
    ]);
    all
}
