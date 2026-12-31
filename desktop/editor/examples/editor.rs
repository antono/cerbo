//! The editor area alone: `cargo run -p cerbo-ui-editor --example editor -- [VAULT]`.

use cerbo_test_driver::register_probe;
use cerbo_ui::{AppMsg, Area, AreaCx, AreaId};

/// The area with what its tests ask for: to open an object, which the tree
/// does in the whole app, and where the copy of the vault is.
fn launch(cx: AreaCx) -> Area {
    let opener = cx.clone();
    register_probe("open", move |uuid| {
        opener.send(AppMsg::open(uuid.as_str().unwrap_or_default()));
        true.into()
    });
    let vaults = cx.clone();
    register_probe("folder", move |_| vaults.state.read().vaults.first().map(|v| v.path.display().to_string()).into());
    register_probe("editor", cerbo_ui_editor::probe);
    cerbo_ui_editor::launch(cx)
}

fn main() {
    cerbo_test_driver::standalone::run(AreaId::Editor, launch);
}
