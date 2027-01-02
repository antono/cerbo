//! The viewers area alone: `cargo run -p cerbo-ui-viewers --example viewers -- [VAULT]`.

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
    register_probe("canvas.page", |body| cerbo_ui_viewers::ask_canvas(body.as_str().unwrap_or_default()));
    cerbo_ui_viewers::launch(cx)
}

fn main() {
    cerbo_test_driver::standalone::run(AreaId::Viewers, launch);
}
