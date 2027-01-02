//! What every area of the native desktop shares. Read `desktop/README.md`
//! first; it shows the message flow.
//!
//! | To | use |
//! |---|---|
//! | ask another area for something | [`AreaCx::send`] with an [`AppMsg`] |
//! | hear what happened | [`EventBus::subscribe`], [`News`] |
//! | read what is open, listed, chosen | [`AreaCx::state`], [`AppState`] |
//! | call the backend | [`AreaCx::ask`], [`AreaCx::write`], [`AreaCx::wait`] |
//! | show a dialog or ask a question | [`AreaCx::dialogs`], [`Dialogs`], [`Question`] |
//! | say something short, offer Undo | [`AreaCx::toast`], [`Toast`] |
//! | say that a call failed | [`AreaCx::failed`] |
//! | say something about a lasting state | an `AdwBanner` in [`Slot::Banner`] |
//! | add a command or hotkey | [`actions::ActionRegistry::contribute`] |
//! | make a menu or a button for actions | [`actions::live_menu`], [`widgets::action_button`] |
//! | add a page to Preferences | [`Preferences::contribute`] |
//! | ask for a file or folder | [`AreaCx::pick`] |
//! | keep a message in the corner of the window | [`AreaCx::notices`], [`widgets::Notice`] |
//! | paste files or a picture | [`clipboard::pasted`] |
//! | offer selected text to the agent | [`SelectionSource`] |
//! | save something before the vault closes | [`LeaveHooks`] |
//! | name an icon | [`icons`] |

pub mod actions;
mod area;
mod bus;
pub mod clipboard;
mod cx;
mod dialogs;
mod epoch;
pub mod icons;
mod leave;
mod link;
mod lists;
mod msg;
pub mod pick;
mod preferences;
mod scale;
mod selection;
mod state;
pub mod style;
mod toast;
pub mod widgets;

pub use area::{Area, AreaId, HeaderItems, MainView, Panel, Part, Slot, empty_part};
pub use bus::{EventBus, News, Subscription};
pub use cx::AreaCx;
pub use dialogs::{Dialogs, Hotkeys, Question, Tone};
pub use epoch::{Stamp, VaultEpoch};
pub use leave::{LeaveHooks, LeaveReason};
pub use link::markdown_link;
pub use lists::Lists;
pub use msg::{AppMsg, OpenHow, OpenRequest, Owner};
pub use preferences::{Preferences, PreferencesPage};
pub use scale::{Scale, zoom_in, zoom_out};
pub use selection::{SelectionHub, SelectionSource, TextSelection, TextSource, chat_menu};
pub use state::{
    AgentBadge, AppState, Change, DiffView, GitState, Mode, Overlay, Shown, StateHandle, Step, Theme, Viewer,
    WidthClass,
};
pub use toast::{Notification, Toast};

/// The application id, also the name of the app's icon.
pub const APP_ID: &str = "info.antono.cerbo.gtk";

/// Load the icons and the style sheet. Call it once, after GTK started.
pub fn init() {
    gtk::gio::resources_register_include!("cerbo.gresource").expect("the bundled icons");
    let display = gtk::gdk::Display::default().expect("a display");
    gtk::IconTheme::for_display(&display).add_resource_path("/info/antono/cerbo/gtk/icons");
    style::add(include_str!("style.css"));
    gtk::Window::set_default_icon_name(APP_ID);
}
