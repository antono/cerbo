//! Vaults: the selector, new, cloned and imported vaults, what must be asked
//! before a vault opens, its info, and the settings of the agents.

mod agent;
mod agilo;
mod clone;
mod gates;
mod host;
mod identity;
mod import;
mod info;
mod list;
mod mcp;
mod moving;
mod new_vault;
mod parts;
mod progress;
mod remote;
mod selector;
mod setup;
mod sign_in;
mod sizes;
mod slot;
mod welcome;

use cerbruno_shell::{
    Action, Chord, Event, Part, Place, Plugin, Shell, ToolbarSpot, Viewer, icons,
};
use rune::Tx;

use list::Vaults;

pub static PLUGIN: Plugin = Plugin {
    name: "vaults",
    init,
    actions: ACTIONS,
    parts: &[
        Part {
            place: Place::Sidebar,
            order: 10,
            when: |s| s.vault().is_none(),
            view: welcome::sidebar,
        },
        Part {
            place: Place::AboveMain,
            order: 10,
            when: moving::is_pending,
            view: moving::bar,
        },
        Part {
            place: Place::OverMain,
            order: 50,
            when: |s| welcome::working(s).is_some(),
            view: welcome::progress,
        },
    ],
    viewers: &[Viewer {
        id: "vaults.welcome",
        fits: welcome::fits,
        view: welcome::view,
        header: None,
        tabs: &[],
    }],
    overlay: Some(|s, cx, layer| {
        selector::view(s, cx, layer);
        new_vault::view(s, cx, layer);
        clone::view(s, cx, layer);
        import::view(s, cx, layer);
        agent::view(s, cx, layer);
        info::view(s, cx, layer);
        gates::view(s, cx, layer);
        identity::view(s, cx, layer);
    }),
    on_event: Some(on_event),
    tick: Some(|s, clock, tx| {
        gates::tick(s, tx) | clone::tick(s) | import::tick(s) | agilo::tick(s, clock, tx)
    }),
    ..Plugin::EMPTY
};

const ACTIONS: &[Action] = &[
    Action {
        id: "vault.switch",
        label: |_| "Switch vault".to_owned(),
        icon: &icons::FOLDER_OPEN,
        synonyms: &["open vault", "vault selector"],
        keys: &[Chord::ctrl('o')],
        over_dialogs: true,
        run: selector::toggle,
        ..Action::EMPTY
    },
    Action {
        id: "vault.add",
        label: |_| "Add vault".to_owned(),
        icon: &icons::PACKAGE_PLUS,
        synonyms: &["new vault", "register vault"],
        keys: &[Chord::ctrl_shift('o')],
        over_dialogs: true,
        when: |s| !s.is_mobile(),
        run: list::add,
        ..Action::EMPTY
    },
    Action {
        id: "vault.new",
        label: |_| "New vault".to_owned(),
        icon: &icons::FOLDER_PLUS,
        synonyms: &["create vault", "vault storage", "empty vault"],
        run: new_vault::show,
        ..Action::EMPTY
    },
    Action {
        id: "vault.clone",
        label: |_| "Add vault from git".to_owned(),
        icon: &icons::GIT_BRANCH,
        synonyms: &[
            "clone",
            "git clone",
            "repository",
            "remote",
            "forge",
            "new vault",
        ],
        run: clone::show,
        ..Action::EMPTY
    },
    Action {
        id: "vault.import",
        label: |_| "Import vault…".to_owned(),
        icon: &icons::IMPORT,
        synonyms: &[
            "obsidian",
            "tolaria",
            "import notes",
            "import obsidian vault",
        ],
        when: |s| !s.is_mobile(),
        run: import::show,
        ..Action::EMPTY
    },
    Action {
        id: "vault.info",
        label: |_| "Vault info".to_owned(),
        icon: &icons::HARD_DRIVE,
        synonyms: &[
            "vault",
            "size",
            "disk",
            "statistics",
            "stats",
            "path",
            "git",
            "commits",
            "objects",
        ],
        when: |s| s.vault().is_some(),
        place: Some(ToolbarSpot::MoreMenu(60)),
        run: info::show_open,
        ..Action::EMPTY
    },
    Action {
        id: "vault.showFolder",
        label: |_| "Open vault in file manager".to_owned(),
        icon: &icons::FOLDER_OPEN,
        synonyms: &[
            "show folder",
            "show vault folder",
            "reveal",
            "open folder",
            "vault path",
            "vault storage",
            "where",
        ],
        when: |s| s.vault().is_some() && !s.is_mobile(),
        run: list::show_folder,
        ..Action::EMPTY
    },
    Action {
        id: "vault.remove",
        label: |_| "Remove vault from list".to_owned(),
        icon: &icons::FOLDER_X,
        synonyms: &[
            "delete vault",
            "forget vault",
            "unregister",
            "remove vault",
            "close vault",
        ],
        when: |s| s.vault().is_some(),
        destructive: true,
        run: remove_open,
        ..Action::EMPTY
    },
];

fn init(s: &mut Shell) {
    s.insert(Vaults::default());
    s.insert(welcome::Empty::default());
    slot::add::<selector::Selector>(s);
    s.insert(gates::Question::default());
    s.insert(identity::Identity::default());
    s.insert(moving::Pending::default());
    slot::add::<new_vault::NewVault>(s);
    slot::add::<clone::Clone>(s);
    slot::add::<info::Info>(s);
    slot::add::<import::Import>(s);
    slot::add::<agent::Settings>(s);
    s.insert(agilo::Agilo::default());
    s.services_mut().agent_setup = agilo::tab;
    agilo::load(s);
    s.insert(import::Choosing::default());
    moving::look(s);
    list::reload(s);
}

fn remove_open(s: &mut Shell, tx: &mut Tx) {
    let Some(id) = s.vault().map(|v| v.id.clone()) else {
        return;
    };
    s.close_dialogs(tx);
    list::ask_remove(s, vec![id]);
}

fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::VaultOpened => {
            s.insert(welcome::Empty::default());
            list::reload(s);
        }
        Event::Opened(target) => welcome::opened(s, target),
        Event::ShowVaultInfo(id) => info::show(s, id.clone(), tx),
        Event::ShowAgentSettings => agent::show(s, tx),
        Event::ShowVaults => selector::toggle(s, tx),
        Event::CloseDialogs => {
            slot::hide::<selector::Selector>(s);
            new_vault::close(s, tx);
            clone::close(s, tx);
            info::close(s, tx);
            import::close(s, tx);
            agent::close(s, tx);
            identity::close(s, tx);
        }
        _ => {}
    }
}
