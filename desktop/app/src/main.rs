//! Cerbo's native desktop: starts the backend, puts the areas into the window
//! and hands every `AppMsg` to its owner. What is about the open vault and the
//! open object is in `navigation.rs`.

mod info;
mod navigation;
mod notifications;

use adw::prelude::*;
use cerbo_core::ui_settings::WindowBounds;
use cerbo_services::{AppEvent, ServiceError, Services};
use cerbo_ui::{AppMsg, Area, AreaCx, AreaId, EventBus, News, Owner, Subscription};
use clap::Parser;
use gtk::gio;
use navigation::Navigation;
use notifications::Notifications;
use relm4::{Component, ComponentParts, ComponentSender};
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "cerbo-gtk", version = cerbo_services::VERSION, about = "Cerbo's native desktop")]
struct Args {
    /// Show the configuration and the vaults, and end
    #[arg(short, long)]
    info: bool,
    /// Say more about errors
    #[arg(short, long)]
    debug: bool,
    /// A link to open: cerbo://<vault>/<object>
    link: Option<String>,
}

fn main() {
    let args = Args::parse();
    if args.info {
        std::process::exit(info::show());
    }
    if args.debug {
        println!("Debug mode enabled");
        // Safety: no other thread runs yet.
        unsafe { std::env::set_var("RUST_BACKTRACE", "1") };
    }
    #[cfg(feature = "test-driver")]
    cerbo_test_driver::start_from_env();

    if let Some(link) = &args.link {
        let ctx = cerbo_core::context::CoreContext::new().map(Into::into).map_err(ServiceError::from);
        match ctx.and_then(|ctx| cerbo_services::local::hand_over(&ctx, link)) {
            Ok(true) => return,
            Ok(false) => {}
            Err(e) => eprintln!("Error: could not hand the link to the running app: {e}"),
        }
    }
    // A start without a link opens a window of its own. Only the first process
    // owns the application id: the clicks on notifications go to it.
    let flags = if already_runs() { gio::ApplicationFlags::NON_UNIQUE } else { gio::ApplicationFlags::empty() };
    let app = adw::Application::builder().application_id(cerbo_ui::APP_ID).flags(flags).build();
    relm4::RelmApp::from_app(app).with_args(Vec::new()).run::<App>(args.link);
    end_now();
}

/// End without running the destructors of the libraries. Everything is saved
/// by now, but a thread may still build the index, and it crashes when the
/// database library is taken apart below it.
fn end_now() -> ! {
    unsafe extern "C" {
        fn _exit(status: std::ffi::c_int) -> !;
    }
    // Safety: it only ends the process.
    unsafe { _exit(0) }
}

/// Whether a process owns the application id on the session bus.
fn already_runs() -> bool {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return false };
    let answer = bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&(cerbo_ui::APP_ID,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    );
    answer.ok().and_then(|a| a.get::<(bool,)>()).is_some_and(|(owned,)| owned)
}

struct App {
    cx: AreaCx,
    areas: Vec<Area>,
    navigation: Navigation,
    notifications: Notifications,
    _news: Subscription,
    _actions: Subscription,
}

impl Component for App {
    type Init = Option<String>;
    type Input = AppMsg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::ApplicationWindow;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder() // hig: the one window
            .title("Cerbo")
            .default_width(1200)
            .default_height(760)
            // The smallest size the HIG asks an app to work at.
            .width_request(360)
            .height_request(294)
            .build()
    }

    fn init(link: Self::Init, window: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        cerbo_ui::init();
        let (events, sink) = EventBus::new();
        let services = Services::start(sink).unwrap_or_else(|e| {
            // Without its own settings directory the app cannot do anything.
            eprintln!("Error: could not start Cerbo: {e}");
            std::process::exit(1);
        });
        restore_size(&services, &window);
        let cx = AreaCx::new(services, events, sender.input_sender().clone(), &window);
        #[cfg(feature = "test-driver")]
        cerbo_test_driver::watch(&cx);
        #[cfg(feature = "test-driver")]
        cerbo_test_driver::register_probe("editor", cerbo_ui_editor::probe);
        #[cfg(feature = "test-driver")]
        cerbo_test_driver::register_probe("canvas.page", |body| {
            cerbo_ui_viewers::ask_canvas(body.as_str().unwrap_or_default())
        });
        #[cfg(feature = "test-driver")]
        cerbo_test_driver::register_probe("knowledge.requests", |_| {
            let asked = cerbo_ui_knowledge::requests();
            serde_json::json!({ "backlinks": asked.backlinks, "outgoing": asked.outgoing, "similar": asked.similar })
        });

        let mut areas = vec![
            cerbo_ui_tree::launch(cx.clone()),
            cerbo_ui_editor::launch(cx.clone()),
            cerbo_ui_preview::launch(cx.clone()),
            cerbo_ui_viewers::launch(cx.clone()),
            cerbo_ui_knowledge::launch(cx.clone()),
            cerbo_ui_vaults::launch(cx.clone()),
            cerbo_ui_agent::launch(cx.clone()),
        ];
        let parts = areas.iter_mut().flat_map(|a| std::mem::take(&mut a.parts)).collect();
        let mut shell = cerbo_ui_shell::launch(cx.clone(), parts);
        for part in std::mem::take(&mut shell.parts) {
            window.set_content(Some(&part.widget));
        }
        areas.push(shell);
        let actions = cx.actions.export(&cx);

        let navigation = Navigation::start(&cx, link);
        let nav = navigation.clone();
        let news = cx.events.subscribe(move |news| {
            if let News::Service(event) = news {
                nav.heard(event);
            }
        });
        // What happened before anybody listened.
        cx.events.publish(News::Service(AppEvent::Daemon(cx.services.daemon_status())));

        let notifications = Notifications::new(&cx);
        let model = App { cx, areas, navigation, notifications, _news: news, _actions: actions };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: AppMsg, _: ComponentSender<Self>, _: &Self::Root) {
        match msg.owner() {
            Owner::Area(id) => self.hand_to(id, msg),
            Owner::App => match msg {
                AppMsg::Notify(notification) => self.notifications.show(notification),
                AppMsg::WithdrawNotification { id } => self.notifications.withdraw(&id),
                msg => self.navigation.request(msg),
            },
        }
    }
}

impl App {
    fn hand_to(&self, id: AreaId, msg: AppMsg) {
        match self.areas.iter().find(|a| a.id == id) {
            Some(area) => (area.inbox)(msg),
            // Every area is launched in `init`.
            None => self.cx.toast(format!("The {} area is not there: {msg:?}", id.name())),
        }
    }
}

/// The size the window had, before it is shown for the first time.
fn restore_size(services: &Arc<Services>, window: &adw::ApplicationWindow) {
    match cerbo_core::ui_settings::load_ui_settings(services.context()) {
        Ok(settings) => {
            if let Some((width, height)) = settings.window_bounds.and_then(usable) {
                window.set_default_size(width, height);
            }
        }
        Err(e) => eprintln!("Error: {e}"),
    }
    match services.gtk_settings() {
        Ok(settings) => window.set_maximized(settings.maximized),
        Err(e) => eprintln!("Error: {e}"),
    }
}

/// A size somebody can work with; `None` for what a broken file may hold.
fn usable(size: WindowBounds) -> Option<(i32, i32)> {
    let fits =
        |value: f64, least: f64| (value.is_finite() && value >= least && value <= 32_767.0).then_some(value as i32);
    Some((fits(size.width, 320.0)?, fits(size.height, 240.0)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_entry_stands_beside_the_other_app_and_leaves_it_the_links() {
        let entry = include_str!("../data/info.antono.cerbo.gtk.desktop");
        let id = cerbo_ui::APP_ID;
        for line in [
            "Name=Cerbo GTK",
            "Comment=A minimalist personal knowledge base",
            "Exec=cerbo-gtk",
            "Categories=Office;Utility;",
            &format!("Icon={id}"),
            &format!("StartupWMClass={id}"),
        ] {
            assert!(entry.lines().any(|l| l == line), "{line}");
        }
        assert!(!entry.contains("MimeType"), "the links stay with the complete app for now");
    }

    #[test]
    fn a_broken_size_is_not_used() {
        let size = |width, height| usable(WindowBounds { width, height });
        assert_eq!(size(1370.0, 760.0), Some((1370, 760)));
        for (width, height) in [(f64::INFINITY, 760.0), (f64::NAN, 760.0), (137.0, 760.0), (1370.0, -1.0)] {
            assert_eq!(size(width, height), None);
        }
    }
}
