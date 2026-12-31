//! Write mode: the open page's Markdown, shown as it will read while it is
//! typed, and saved as it is typed.
//!
//! `text` is what an edit does to a text, without widgets; `view` shows a text;
//! `page` reads, saves and compares the open page's file.

mod page;
mod text;
mod view;

use cerbo_ui::actions::{Action, HelpGroup, Hotkey, Scope};
use cerbo_ui::{AppMsg, Area, AreaCx, AreaId, HeaderItems, MainView, Mode, Slot, icons};
use relm4::prelude::*;

pub use page::Probe;

thread_local! {
    static PROBE: std::cell::RefCell<Option<Probe>> = const { std::cell::RefCell::new(None) };
}

/// What the test driver's probe `editor` answers: the caret, what is shown, and
/// how long keys took. `{"at": 137}` asks about that byte, `{"reset": true}`
/// forgets the times.
pub fn probe(args: &serde_json::Value) -> serde_json::Value {
    PROBE.with_borrow(|p| p.as_ref().map_or(serde_json::Value::Null, |p| p.answer(args)))
}

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    cerbo_ui::style::add(include_str!("editor.css"));
    contribute(&cx);
    let page = page::Page::builder().launch(cx).detach();
    PROBE.set(Some(Probe(page.model().editor())));
    let (inbox, root) = (page.sender().clone(), page.widget().clone());
    Area::new(AreaId::Editor, move |msg| inbox.emit(page::Msg::App(msg)))
        .part_with(Slot::Main(MainView::Editor), &root, HeaderItems::new())
        .keep(page)
}

fn contribute(cx: &AreaCx) {
    let key = |name: &'static [&'static str]| Hotkey::named(name).scope(Scope::Preview);
    let write = Action::new("page.write", "Edit This Page", icons::EDIT, AppMsg::SetMode(Mode::Write))
        .help("Edit the page")
        .hotkey(key(&["i"]))
        .also(key(&["i"]).ctrl())
        .when(|s| s.has_modes() && s.mode == Mode::Preview)
        .hidden();
    cx.actions.contribute(write, None);
    for (keys, text) in [
        ("<Control>b", "Bold"),
        ("<Control>i", "Italic"),
        ("<Control>f", "Find in the page"),
        ("Escape", "Back to the preview"),
        ("Tab", "Indent the line"),
        ("<Shift>Tab", "Unindent the line"),
        ("bracketleft", "Link to an object"),
    ] {
        cx.actions.contribute_help(HelpGroup::Editor, keys, text);
    }
}
