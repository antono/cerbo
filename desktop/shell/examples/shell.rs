//! The shell alone, around empty parts and with a page open:
//! `cargo run -p cerbo-ui-shell --example shell -- [VAULT]`.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_ui::{
    AgentBadge, AppMsg, Area, AreaCx, AreaId, Change, MainView, Panel, Part, Shown, Slot, Toast, Viewer, empty_part,
};

fn launch(cx: AreaCx) -> Area {
    let id = AreaId::Shell;
    let part =
        |slot, what: &str, label: &str| Area::new(id, |_| ()).part(slot, &empty_part(id, what, label)).parts.remove(0);
    let mut parts: Vec<Part> = vec![part(Slot::Sidebar, "sidebar", "Page Tree")];
    parts.extend(
        MainView::ALL.into_iter().filter(|v| *v != MainView::Empty).map(|v| part(Slot::Main(v), v.name(), v.name())),
    );
    parts.extend(Panel::ALL.map(|p| part(Slot::Panel(p), p.id(), p.label())));
    let shell = cerbo_ui_shell::launch(cx.clone(), parts);
    let page = ObjectEntry {
        uuid: "137".into(),
        title: "A Page with a Rather Long Title".into(),
        object_type: ObjectType::Note,
        virtual_path: None,
        has_page: true,
        file: None,
    };
    cx.state.update(Change::Lists, |s| s.objects = vec![page]);
    let shown = Shown { uuid: "137".into(), viewer: None, temporary: false, edit_title: false };
    cx.state.update(Change::Main, |s| s.shown = Some(shown));
    let c = cx.clone();
    cerbo_test_driver::register_probe("shell.set", move |args| set(&c, args));
    shell
}

/// What the other areas would do: `{"attachments": 137}`, `{"agent": "Working"}`,
/// `{"unsaved": true}`, `{"viewer": "canvas"}`, `{"toast": "…", "stays": true}`,
/// `{"busy": "Opening Vault…"}`, `{"notice": "…"}`.
fn set(cx: &AreaCx, args: &serde_json::Value) -> serde_json::Value {
    if let Some(n) = args["attachments"].as_u64() {
        cx.state.update(Change::Attachments, |s| s.attachment_count = n as usize);
    }
    if let Some(name) = args["agent"].as_str() {
        let all =
            [AgentBadge::Disconnected, AgentBadge::Connected, AgentBadge::Working, AgentBadge::WaitingForApproval];
        let badge = all.into_iter().find(|b| format!("{b:?}") == name).expect("a state of the agent");
        cx.state.update(Change::Agent, |s| s.agent_badge = badge);
    }
    if let Some(on) = args["unsaved"].as_bool() {
        cx.state.update(Change::Unsaved, |s| s.unsaved = on);
    }
    if let Some(viewer) = args.get("viewer") {
        let viewer = (viewer == "canvas").then_some(Viewer::Canvas);
        let shown = Shown { uuid: "137".into(), viewer, temporary: false, edit_title: false };
        cx.state.update(Change::Main, |s| s.shown = Some(shown));
    }
    if let Some(text) = args["toast"].as_str() {
        let toast = Toast::new(text);
        cx.toast(if args["stays"] == true { toast.stays() } else { toast });
    }
    if let Some(text) = args["notice"].as_str() {
        cx.notices.show(cerbo_ui::widgets::Notice::new("example", text));
    }
    if let Some(what) = args.get("busy") {
        cx.send(AppMsg::Busy(what.as_str().map(str::to_owned)));
    }
    true.into()
}

fn main() {
    cerbo_test_driver::standalone::run(AreaId::Shell, launch);
}
