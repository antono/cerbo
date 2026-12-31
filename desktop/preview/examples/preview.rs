//! The preview area alone: `cargo run -p cerbo-ui-preview --example preview -- [VAULT]`.

use cerbo_services::AppEvent;
use cerbo_ui::{AppMsg, Area, AreaCx, Change, News};

fn main() {
    cerbo_test_driver::standalone::run(cerbo_ui::AreaId::Preview, launch);
}

/// The text of the open page comes from the editor's area in the app. Here it
/// is read from the file, and again when that changes.
fn launch(cx: AreaCx) -> Area {
    let c = cx.clone();
    cerbo_test_driver::register_probe("preview.open", move |uuid| {
        c.send(AppMsg::open(uuid.as_str().unwrap_or_default()));
        true.into()
    });
    let c = cx.clone();
    cerbo_test_driver::register_probe("preview.vault", move |_| c.state.read().vault().map(|v| v.path.display().to_string()).into());
    let reader = cx.clone();
    let news = cx.events.subscribe(move |news| {
        if matches!(news, News::State(Change::Main) | News::Service(AppEvent::ObjectFileChanged { .. })) {
            read_text(&reader);
        }
    });
    cerbo_ui_preview::launch(cx).keep(news)
}

fn read_text(cx: &AreaCx) {
    let (page, vault) = {
        let s = cx.state.read();
        (s.page().map(str::to_owned), s.vault.clone())
    };
    let (Some(page), Some(vault)) = (page, vault) else { return };
    let (cx, id) = (cx.clone(), page.clone());
    cx.clone().ask(
        move |s| s.page_read(&vault, &id),
        move |r| match r {
            Ok(text) if cx.state.read().page() == Some(&page) => {
                cx.state.update(Change::Text, |s| s.text = text.as_str().into());
            }
            Ok(_) => {}
            Err(e) => eprintln!("page_read: {e}"),
        },
    );
}
