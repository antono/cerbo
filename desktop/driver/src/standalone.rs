//! One area in a window of its own, with a real backend in a temporary home.
//! It is how an area is built and tested without the others.

use adw::prelude::*;
use cerbo_core::CerboContext;
use cerbo_services::{AppEvent, Services};
use cerbo_ui::{
    AppMsg, Area, AreaCx, AreaId, Change, EventBus, Lists, MainView, Mode, News, Owner, Panel, Shown, Slot,
    Subscription, Viewer, actions,
};
use relm4::{Component, ComponentParts, ComponentSender};
use std::path::{Path, PathBuf};

type Launch = fn(AreaCx) -> Area;

struct Init {
    id: AreaId,
    launch: Launch,
    vault: Option<PathBuf>,
}

/// The `main` of an area's example:
///
/// ```ignore
/// fn main() {
///     cerbo_test_driver::standalone::run(cerbo_ui::AreaId::Tree, cerbo_ui_tree::launch);
/// }
/// ```
///
/// `cargo run -p cerbo-ui-tree --example tree -- [VAULT]` works on a copy of
/// the vault folder. Config, cache and the copy are gone when it ends.
///
/// The window has a page per part. Messages for the area itself reach it.
/// `Open`, `CloseObject`, `SetMode`, `ToggleMode`, `JumpToHeading`, `ReloadLists` and
/// `Toast` work in a simple way; every other message is printed.
pub fn run(id: AreaId, launch: Launch) {
    crate::start_from_env();
    let vault = std::env::args_os().nth(1).map(PathBuf::from);
    let app = adw::Application::builder()
        .application_id(format!("{}.{}", cerbo_ui::APP_ID, id.name()))
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    relm4::RelmApp::from_app(app).with_args(Vec::new()).run::<Alone>(Init { id, launch, vault });
}

struct Alone {
    cx: AreaCx,
    area: Area,
    toasts: adw::ToastOverlay,
    _news: [Subscription; 2],
    _home: tempfile::TempDir,
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

impl Alone {
    fn open_vault(cx: &AreaCx, folder: &Path, home: &Path) -> Result<(), String> {
        let copy = home.join("vault.cerbo");
        copy_dir(folder, &copy).map_err(|e| format!("copy {}: {e}", folder.display()))?;
        let vault = cerbo_core::vault::vault_add(cx.services.context(), "Example".into(), copy.display().to_string())?;
        let id = vault.id.clone();
        cx.state.update(Change::Vaults, |s| s.vaults = vec![vault]);
        cx.state.update(Change::Vault, |s| s.vault = Some(id.clone()));
        let open = id.clone();
        cx.write(
            move |s| s.vault_open(&open),
            |r| {
                if let Err(e) = r {
                    eprintln!("vault_open: {e}");
                }
            },
        );
        cx.send(AppMsg::ReloadLists);
        Ok(())
    }

    fn main_message(&self, msg: AppMsg) {
        let state = &self.cx.state;
        match msg {
            AppMsg::Open(open) => {
                let shown = state.read().object(&open.uuid).map(|o| Shown {
                    uuid: o.uuid.clone(),
                    viewer: Viewer::of(o),
                    temporary: false,
                    edit_title: open.how.edit_title,
                });
                match shown {
                    Some(shown) => state.update(Change::Main, |s| s.shown = Some(shown)),
                    None => eprintln!("no object {}", open.uuid),
                }
            }
            AppMsg::CloseObject => state.update(Change::Main, |s| s.shown = None),
            AppMsg::SetMode(mode) => state.update(Change::Mode, |s| s.mode = mode),
            AppMsg::ToggleMode => state.update(Change::Mode, |s| {
                s.mode = if s.mode == Mode::Write { Mode::Preview } else { Mode::Write };
            }),
            AppMsg::JumpToHeading { index } => {
                let mode = state.read().mode;
                self.cx.send(match mode {
                    Mode::Write => AppMsg::EditorHeading { index },
                    Mode::Preview => AppMsg::PreviewHeading { index },
                });
            }
            AppMsg::ReloadLists => {
                let Some(vault) = state.read().vault.clone() else { return };
                let state = state.clone();
                self.cx.ask(
                    move |s| Lists::read(s, &vault),
                    move |r| match r {
                        Ok(lists) => lists.apply(&state),
                        Err(e) => eprintln!("lists: {e}"),
                    },
                );
            }
            other => println!("to the app: {other:?}"),
        }
    }
}

fn title(slot: Slot) -> &'static str {
    match slot {
        Slot::Sidebar => "Sidebar",
        Slot::SidebarTitle => "Title",
        Slot::SidebarFooter => "Footer",
        Slot::Main(view) => view.name(),
        Slot::Panel(panel) => panel.label(),
        Slot::Window | Slot::Banner | Slot::Cover => "",
    }
}

impl Component for Alone {
    type Init = Init;
    type Input = AppMsg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::ApplicationWindow;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder().default_width(900).default_height(640).build()
    }

    fn init(init: Init, window: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        cerbo_ui::init();
        let home = tempfile::tempdir().expect("a temporary home");
        let ctx = CerboContext { config_dir: home.path().join("config"), cache_dir: home.path().join("cache") };
        for dir in [&ctx.config_dir, &ctx.cache_dir] {
            std::fs::create_dir_all(dir).expect("create the temporary home");
        }
        let (events, sink) = EventBus::new();
        let services = Services::start_in(ctx, sink).expect("start the services");
        let cx = AreaCx::new(services, events, sender.input_sender().clone(), &window);
        crate::watch(&cx);

        let mut area = (init.launch)(cx.clone());
        let stack = adw::ViewStack::new();
        let header = adw::HeaderBar::new();
        let page = adw::ToolbarView::new();
        page.add_top_bar(&header);
        page.set_content(Some(&stack));
        let over = gtk::Overlay::builder().child(&page).build();
        let mut items = Vec::new();
        let mut whole = None;
        for part in std::mem::take(&mut area.parts) {
            match part.slot {
                Slot::Banner => page.add_top_bar(&part.widget),
                Slot::Window => whole = Some(part.widget),
                Slot::Cover => over.add_overlay(&part.widget),
                slot => {
                    let name = format!("{slot:?}");
                    stack.add_titled(&part.widget, Some(&name), title(slot));
                    part.header.start.iter().for_each(|w| header.pack_start(w));
                    part.header.end.iter().for_each(|w| header.pack_end(w));
                    items.push((name, part.header));
                }
            }
        }
        if items.len() > 1 {
            header.set_title_widget(Some(&adw::InlineViewSwitcher::builder().stack(&stack).build()));
        }
        let show_items = move |stack: &adw::ViewStack| {
            let now = stack.visible_child_name();
            for (name, header) in &items {
                let on = now.as_deref() == Some(name);
                header.start.iter().chain(&header.end).for_each(|w| w.set_visible(on));
            }
        };
        show_items(&stack);
        stack.connect_visible_child_name_notify(show_items);

        let toasts = adw::ToastOverlay::new();
        match whole {
            // The shell has header bars, keys and toasts of its own.
            Some(content) => window.set_content(Some(&content)),
            None => {
                over.add_overlay(cx.notices.widget());
                toasts.set_child(Some(&over));
                window.set_content(Some(&toasts));
                actions::install_keys(&cx);
            }
        }
        window.set_title(Some(init.id.name()));
        let exported = cx.actions.export(&cx);
        let (state, pages, lists) = (cx.state.clone(), stack.clone(), cx.clone());
        let follow = cx.events.subscribe(move |news| {
            // As the app does it.
            if let News::Service(AppEvent::ObjectsChanged { .. }) = news {
                lists.send(AppMsg::ReloadLists);
            }
            if let News::State(Change::Main | Change::Mode) = news {
                let view: MainView = state.read().main_view();
                let name = format!("{:?}", Slot::Main(view));
                if pages.child_by_name(&name).is_some() {
                    pages.set_visible_child_name(&name);
                }
            }
        });
        if let Some(folder) = &init.vault
            && let Err(e) = Self::open_vault(&cx, folder, home.path())
        {
            eprintln!("Error: {e}");
        }
        window.present();
        ComponentParts { model: Alone { cx, area, toasts, _news: [follow, exported], _home: home }, widgets: () }
    }

    fn update(&mut self, msg: AppMsg, _: ComponentSender<Self>, _: &Self::Root) {
        match (msg.owner(), msg) {
            (Owner::Area(id), msg) if id == self.area.id => (self.area.inbox)(msg),
            (_, AppMsg::Toast(toast)) => self.toasts.add_toast(toast.into_widget(&self.cx)),
            (_, AppMsg::ShowPanel(panel) | AppMsg::TogglePanel(panel)) => self.show_panel(panel),
            (Owner::App, msg) => self.main_message(msg),
            (Owner::Area(id), msg) => println!("to {}: {msg:?}", id.name()),
        }
    }
}

impl Alone {
    fn show_panel(&self, panel: Panel) {
        self.cx.state.update(Change::Layout, |s| {
            s.chosen_panel = panel;
            s.right_shown = true;
        });
    }
}
