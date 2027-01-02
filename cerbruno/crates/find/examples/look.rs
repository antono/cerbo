//! Draws a window of this crate over a made-up vault into a picture:
//! `cargo run -p cerbruno-find --example look -- search.commands --snap a.png --at 2`
//!
//! The first argument is the action to run, `links`, or what to type into
//! search. The rest is read by the toolkit: `--size`, `--theme`, `--scale`.

use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_find::PLUGIN;
use cerbruno_shell::{Colors, Plugin, Shell, Start, VaultChoice, Viewer, app};
use cerbruno_testkit::TestHome;
use rune::{TextStyle, col, text};
use rune_kit::KitCx;

/// What to do, and how far it is.
struct Drive {
    what: String,
    started: bool,
}

static DRIVE: Plugin = Plugin {
    name: "drive",
    viewers: &[Viewer {
        id: "page",
        fits: |s, target| s.doc_for(target).map(|_| 1),
        view: |s, cx, _| {
            let k = cx.kit();
            let words = s.doc().map(|d| d.text().to_owned()).unwrap_or_default();
            col().padding(32.0).w_full().child(
                text(words)
                    .font(TextStyle::new(15.0, 400.0).lh(24.0))
                    .color(k.c.text_base)
                    .fill(k.ext::<Colors>().editor)
                    .wrap(),
            )
        },
        header: None,
        tabs: &["links"],
    }],
    tick: Some(|s, clock, tx| {
        // The clock of a picture does not wait for the threads.
        std::thread::sleep(std::time::Duration::from_millis(20));
        tx.wake_at(clock + 0.02);
        let drive = s.get_mut::<Drive>();
        if drive.started || clock < 0.3 {
            return false;
        }
        drive.started = true;
        let what = drive.what.clone();
        let named = s.actions().find(|a| a.id == what);
        if let Some(action) = named {
            s.run(action, tx);
        } else if what != "links" {
            cerbruno_find::search_for(s, &what, tx);
        }
        true
    }),
    ..Plugin::EMPTY
};

static PLUGINS: &[&Plugin] = &[&DRIVE, &PLUGIN];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let what = args.get(1).cloned().unwrap_or_default();
    let dark = args.iter().any(|a| a == "dark");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let settings = UiSettings {
        theme: Some(if dark { "dark" } else { "light" }.to_owned()),
        ..UiSettings::default()
    };
    save_ui_settings(home.dirs(), &settings).expect("the config folder is ours");
    let boiler = "The boiler was serviced in May by the plumber, who says that the pump \
                  has to be replaced before the next winter comes.";
    let mixed = vault.mixed();
    vault.library();
    let rule = format!("[Trip rule](cerbo:///{})", mixed.memory);
    let text = format!("# House\n\nSee {rule}.\n\n## Cellar\n\n{boiler}\n");
    let house = vault.page("House", &text);
    let link = format!("[House](cerbo:///{house})");
    vault.page("Boiler repair", &format!("Of the {link}. {boiler}"));
    vault.page("Garden", &format!("Behind the {link}."));
    let start = Start {
        vault: VaultChoice::Folder(vault.path().into()),
        page: Some(house),
        wait: true,
        mobile: false,
    };
    let mut shell = Shell::new(home.backend(), PLUGINS, start);
    shell.insert(Drive {
        what,
        started: false,
    });
    app(shell).run();
}
