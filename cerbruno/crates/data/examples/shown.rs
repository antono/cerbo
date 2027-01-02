//! Draws the window with an object of the test vault, to look at it without a
//! vault of one's own: `shown library|hardware|board --snap out.png`, with
//! `light` or `dark`, `--script events.json` and what else Rune takes.

use cerbo_core::ui_settings::UiSettings;
use cerbruno_shell::{Plugin, Shell, Start, VaultChoice, app};
use cerbruno_testkit::TestHome;

static PLUGINS: &[&Plugin] = &[&cerbruno_data::PLUGIN];

fn main() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let args: Vec<_> = std::env::args().collect();
    let has = |arg: &str| args.iter().any(|a| a == arg);
    let page = if has("hardware") {
        vault.hardware().database
    } else if has("board") {
        vault.board().canvas
    } else {
        vault.library().database
    };
    if has("light") || has("dark") {
        let theme = if has("light") { "light" } else { "dark" };
        let settings = UiSettings {
            theme: Some(theme.into()),
            ..UiSettings::default()
        };
        cerbo_core::ui_settings::save_ui_settings(home.dirs(), &settings).expect("saved");
    }
    let start = Start {
        vault: VaultChoice::Folder(vault.path().into()),
        page: Some(page.to_owned()),
        wait: true,
        mobile: false,
    };
    app(Shell::new(home.backend(), PLUGINS, start)).run();
}
