//! Every widget of `cerbo_ui::widgets` on one page.
//!
//! `cargo run -p cerbo-ui --example widgets`

use adw::prelude::*;
use cerbo_ui::clipboard::Pasted;
use cerbo_ui::widgets::*;
use cerbo_ui::{AppMsg, Area, AreaCx, AreaId, Change, MainView, Question, Slot, Theme, icons, zoom_in, zoom_out};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Writes what the last press did, for the person and the tests.
type Say = Rc<dyn Fn(&str)>;

fn group(title: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder().title(title).build()
}

fn button_row(name: &str, title: &str, press: impl Fn() + 'static) -> adw::ButtonRow {
    let row = adw::ButtonRow::builder().name(name).title(title).build();
    row.connect_activated(move |_| press());
    row
}

fn card(child: &impl IsA<gtk::Widget>) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("card");
    child.set_margin_top(12);
    child.set_margin_bottom(12);
    child.set_margin_start(12);
    child.set_margin_end(12);
    card.append(child);
    card
}

// ── Dialogs ────────────────────────────────────────────────────────────────

fn ask(cx: &AreaCx, say: &Say, make: fn() -> Question) {
    let (cx, say) = (cx.clone(), say.clone());
    relm4::spawn_local(async move { say(&format!("answer: {}", cx.dialogs.choose(make()).await)) });
}

fn plain() -> Question {
    Question::new("plain", "Fetch the Vault?", "_Fetch").body("Its 137 notes are not on this computer yet.")
}

fn destructive() -> Question {
    Question::new("destructive", "Discard Changes?", "_Discard")
        .destructive()
        .or("save", "_Save")
        .body("What you wrote since 13:37 will be lost.")
}

fn with_extra() -> Question {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
    list.add_css_class("boxed-list");
    for title in ["Meeting 137", "Draft"] {
        list.append(&adw::ActionRow::builder().title(title).build());
    }
    Question::new("extra", "Quit Cerbo?", "_Quit")
        .destructive()
        .body("These temporary objects will be deleted.")
        .extra(&list)
}

fn show_form(cx: &AreaCx, say: &Say) {
    let form = Form::new("sample", "New Vault", "_Create");
    form.describe("A vault is a folder with your notes.");
    let title = adw::EntryRow::builder().name("sample-title").title("Name").build();
    form.entry(&title, Check::filled);
    let folder = PathRow::new("sample-folder", "Folder");
    folder.set_folders(["notes", "notes/rust", "notes/gtk", "work/137"].map(String::from).into());
    form.entry(folder.row(), |text| Check::from_problem(path_problem(text)));
    let due = DateRow::new("sample-date", "Review On", false);
    form.entry(due.row(), |text| Check::from_problem(date_problem(text, false)));

    let stopped = Rc::new(Cell::new(false));
    let s = stopped.clone();
    form.on_stop(move || s.set(true));
    let (weak, say) = (form.dialog().downgrade(), say.clone());
    let progress = {
        // The work must not keep the form alive.
        let form = form.clone();
        move |text: &str, part| form.progress(text, part)
    };
    let progress = Rc::new(progress);
    form.on_submit(move || {
        let (title, stopped, say, progress) = (title.text(), stopped.clone(), say.clone(), progress.clone());
        let path = folder.path();
        let _ = &weak;
        async move {
            stopped.set(false);
            for step in 1..=10 {
                if stopped.get() {
                    return Err("Stopped. Nothing was created.".into());
                }
                progress(&format!("Copying note {} of 137", step * 13), Some(f64::from(step) / 10.0));
                gtk::glib::timeout_future(Duration::from_millis(if title == "slow" { 1000 } else { 20 })).await;
            }
            if title == "taken" {
                return Err("A vault of this name exists already.".into());
            }
            say(&format!("created: {title} in {path:?}"));
            Ok(())
        }
    });
    form.present(cx);
}

fn dialogs(cx: &AreaCx, say: &Say) -> adw::PreferencesGroup {
    let group = group("Dialogs");
    let questions: [(_, _, fn() -> Question); 3] = [
        ("ask-plain", "Ask…", plain),
        ("ask-destructive", "Ask About a Loss…", destructive),
        ("ask-extra", "Ask With a List…", with_extra),
    ];
    for (name, title, make) in questions {
        let (c, s) = (cx.clone(), say.clone());
        group.add(&button_row(name, title, move || ask(&c, &s, make)));
    }
    let (c, s) = (cx.clone(), say.clone());
    group.add(&button_row("open-form", "Fill In a Form…", move || show_form(&c, &s)));
    let c = cx.clone();
    group.add(&button_row("open-shortcuts", "Keyboard Shortcuts", move || c.send(AppMsg::ShowHelp)));
    group
}

// ── Menus ──────────────────────────────────────────────────────────────────

fn row_menu(say: &Say, pinned: &Rc<Cell<bool>>, order: &Rc<RefCell<String>>) -> Menu {
    let said = |text: &'static str| {
        let say = say.clone();
        move || say(text)
    };
    let (p, s) = (pinned.clone(), say.clone());
    let pin = MenuEntry::check("_Pinned", pinned.get(), move |on| {
        p.set(on);
        s(&format!("pinned: {on}"));
    });
    let (o, s) = (order.clone(), say.clone());
    let sort = MenuEntry::radio(order.borrow().clone(), [("title", "By _Title"), ("date", "By _Date")], move |id| {
        o.replace(id.into());
        s(&format!("sort: {id}"));
    });
    let view = |name: &'static str| MenuEntry::new(name, said("added to a view"));
    Menu::new()
        .section([
            MenuEntry::new("_Open", said("open")).accel("Return"),
            MenuEntry::new("Re_name…", said("rename")).accel("F2"),
            MenuEntry::new("Move _Up", said("up")).enabled(false),
            MenuEntry::submenu("Add to _View", Menu::new().section([view("Work"), view("Reading"), view("Archive")])),
        ])
        .section([pin])
        .section([sort])
        .section([MenuEntry::new("Move to _Trash", said("trash")).accel("Delete")])
}

fn menus(say: &Say) -> adw::PreferencesGroup {
    let group = group("Menus");
    let row = adw::ActionRow::builder()
        .name("menu-row")
        .title("Meeting 137")
        .subtitle("Right click, long press, the Menu key or the button")
        .focusable(true)
        .build();
    row.add_prefix(&gtk::Image::from_icon_name(icons::NOTE));
    let (pinned, order) = (Rc::new(Cell::new(true)), Rc::new(RefCell::new("title".to_owned())));
    let (s, p, o) = (say.clone(), pinned.clone(), order.clone());
    row.add_suffix(&more_button("menu-more", "Note Menu", move || row_menu(&s, &p, &o)));
    let s = say.clone();
    context_menu(&row, "menu-context", move |_| Some(row_menu(&s, &pinned, &order)));
    group.add(&row);
    group
}

// ── Choices ────────────────────────────────────────────────────────────────

fn choices(say: &Say) -> adw::PreferencesGroup {
    let group = group("Choices");
    let picker = Picker::new("model-picker", "Search Models");
    let services = ["OpenRouter", "OpenCode Go", "DeepSeek"];
    let models = (1..=137).map(|n| {
        let service = services[n % services.len()];
        let choice = Choice::new(format!("model-{n}"), format!("Model {n}"));
        choice.detail(format!("{}/model-{n}", service.to_lowercase().replace(' ', "-"))).icon(icons::AGENT)
    });
    picker.set_choices(models.collect());
    picker.set_current(Some("model-5"));
    let button = picker.button("model-button", "Model 5");
    button.set_valign(gtk::Align::Center);
    let (b, s, p) = (button.clone(), say.clone(), picker.clone());
    picker.on_pick(move |choice| {
        b.set_label(&choice.label);
        p.set_current(Some(&choice.id));
        s(&format!("picked: {}", choice.id));
    });
    let row = adw::ActionRow::builder().title("Model").activatable_widget(&button).build();
    row.add_suffix(&button);
    group.add(&row);

    let date = DateRow::new("when", "When", true);
    date.set_value(DateValue::parse("2026-12-30 13:37"));
    let (d, s) = (date.clone(), say.clone());
    date.row().connect_changed(move |_| s(&format!("date: {:?}", d.value().map(|v| v.map(|v| v.to_string())))));
    group.add(date.row());
    group
}

// ── Differences and sizes ──────────────────────────────────────────────────

fn differences() -> adw::PreferencesGroup {
    let group = group("What Changed");
    let more: String = (1..=12).map(|n| format!("Paragraph {n} stays as it is.\n")).collect();
    let before = format!("# Setup\n\nThe desktop has 16 GB of memory.\n{more}Ask Anna about the old key.\n");
    let after = format!("# Setup\n\nThe laptop has 32 GB of memory.\n{more}Ask Anna.\nThen buy 137 cables.\n");
    let view = DiffView::new("sample-diff", "Removed", "Added", Some(3));
    view.show(word_diff(&before, &after));
    group.add(&card(view.widget()));
    group
}

fn sizes() -> adw::PreferencesGroup {
    let group = group("Size");
    let bar = SizeBar::new("sample-size");
    let part = |id, label, kb: u64, text: &str, hue| SizePart::new(id, label, kb, text, hue);
    bar.set_parts(&[
        part("text", "Page Text", 1370, "1.3 MB", Hue::Blue),
        part("meta", "Metadata", 40, "40 KB", Hue::Orange),
        part("attachments", "Attachments", 137_000, "134 MB", Hue::Teal),
        part("trash", "Trash", 0, "0 B", Hue::Red),
        part("history", "Git History", 52_000, "51 MB", Hue::Purple),
        part("other", "Other", 9_000, "8.8 MB", Hue::Faint),
    ]);
    group.add(&card(bar.widget()));
    group
}

// ── Messages that stay ─────────────────────────────────────────────────────

fn notices(cx: &AreaCx, say: &Say) -> adw::PreferencesGroup {
    let group = group("Messages That Stay");
    let (l, s) = (cx.notices.clone(), say.clone());
    group.add(&button_row("show-notices", "Show Messages", move || {
        let (s, inner) = (s.clone(), l.clone());
        l.show(
            Notice::new("sync", "3 new commits on main")
                .line("Add the notes of the meeting")
                .line("Rename 137 to 138")
                .line("and 1 more")
                .button("notice-sync", "Sync", move || {
                    inner.show(Notice::new("sync", "Syncing…").busy());
                    let inner = inner.clone();
                    gtk::glib::timeout_add_local_once(Duration::from_millis(100), move || {
                        let done = Notice::new("sync", "Synced: 3 new commits pulled.");
                        inner.show(done.kind(NoticeKind::Success));
                    });
                })
                .on_dismiss(move || s("dismissed: sync")),
        );
        l.show(
            Notice::new("failed", "Sync stopped on 1 conflict")
                .kind(NoticeKind::Warning)
                .button("notice-resolve", "Resolve Conflicts", || {})
                .button("notice-abort", "Abort", || {}),
        );
    }));
    group
}

// ── The clipboard ──────────────────────────────────────────────────────────

fn pasting(say: &Say) -> adw::PreferencesGroup {
    let group = group("Clipboard");
    let say = say.clone();
    group.add(&button_row("paste", "Paste Files or a Picture", move || {
        let say = say.clone();
        relm4::spawn_local(async move {
            let clipboard = gtk::gdk::Display::default().expect("a display").clipboard();
            match cerbo_ui::clipboard::pasted(&clipboard).await {
                Ok(Pasted::Files(files)) => {
                    let files: Vec<_> = files.iter().map(|f| f.display().to_string()).collect();
                    say(&format!("files: {}", files.join(", ")));
                }
                Ok(Pasted::Picture(png)) if png.starts_with(b"\x89PNG") => say("a picture"),
                Ok(Pasted::Picture(_)) => say("a broken picture"),
                Ok(Pasted::Nothing) => say("nothing to paste"),
                Err(e) => say(&format!("failed: {e}")),
            }
        });
    }));
    group
}

fn all_icons() -> adw::PreferencesGroup {
    let group = group("Icons");
    let icons = adw::WrapBox::builder().child_spacing(12).line_spacing(12).build();
    for name in icons::ALL {
        icons.append(&gtk::Image::builder().icon_name(*name).tooltip_text(*name).build());
    }
    group.add(&card(&icons));
    group
}

fn buttons() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.append(&icon_button("sample-search", icons::SEARCH, "Search"));
    row
}

/// What the shell does with the messages these widgets send.
fn shell(cx: &AreaCx, msg: AppMsg) {
    let zoom = |zoom| {
        cx.scale.set_zoom(zoom);
        cx.state.update(Change::Zoom, |_| ());
    };
    match msg {
        AppMsg::SetTheme(theme) => {
            adw::StyleManager::default().set_color_scheme(match theme {
                Theme::System => adw::ColorScheme::Default,
                Theme::Light => adw::ColorScheme::ForceLight,
                Theme::Dark => adw::ColorScheme::ForceDark,
            });
            cx.state.update(Change::Theme, |s| s.theme = theme);
        }
        AppMsg::SetZoom(to) => zoom(to),
        AppMsg::ZoomIn => zoom(zoom_in(cx.scale.zoom())),
        AppMsg::ZoomOut => zoom(zoom_out(cx.scale.zoom())),
        AppMsg::ShowHelp => cx.dialogs.present("shortcuts-dialog", &cx.actions.shortcuts_dialog()),
        AppMsg::RaiseWindow => cx.window.present(),
        other => println!("to the shell: {other:?}"),
    }
}

fn launch(cx: AreaCx) -> Area {
    let result = gtk::Label::builder().name("result").label("Nothing pressed").wrap(true).build();
    result.add_css_class("dimmed");
    let say: Say = {
        let result = result.clone();
        Rc::new(move |text| result.set_label(text))
    };
    let page = adw::PreferencesPage::new();
    // The builder's `name` is the page's name in a dialog.
    page.set_widget_name("widgets-page");
    for group in [
        appearance_group(&cx),
        dialogs(&cx, &say),
        menus(&say),
        choices(&say),
        notices(&cx, &say),
        pasting(&say),
        differences(),
        sizes(),
        all_icons(),
    ] {
        page.add(&group);
    }
    page.set_vexpand(true);
    let content = gtk::Box::builder().name("area-widgets").orientation(gtk::Orientation::Vertical).build();
    content.append(&page);
    let bar = gtk::Box::builder().halign(gtk::Align::Center).build();
    bar.add_css_class("toolbar");
    bar.append(&result);
    content.append(&bar);
    let header = cerbo_ui::HeaderItems::new().end(&buttons());
    // The shell's messages come here.
    Area::new(AreaId::Shell, move |msg| shell(&cx, msg)).part_with(Slot::Main(MainView::Empty), &content, header)
}

fn main() {
    cerbo_test_driver::standalone::run(AreaId::Shell, launch);
}
