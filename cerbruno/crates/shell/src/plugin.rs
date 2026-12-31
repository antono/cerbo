//! What a feature gives the shell. All of it is data, so the app is only a
//! list of plugins and a feature adds a view or a command in its own crate.

use rune::{Cx, El, Icon, KeyEvent, Tx};

use crate::{Chord, Event, Shell, Target, icons};

/// Draws a part of the window. The `Vec` takes popups drawn above everything.
pub type View = fn(&Shell, &mut Cx<Shell>, &mut Vec<El>) -> El;

/// Adds what is drawn above everything.
pub type Overlay = fn(&Shell, &mut Cx<Shell>, &mut Vec<El>);

/// Changes the state when the person or an event asks for it.
pub type Act = fn(&mut Shell, &mut Tx);

pub struct Plugin {
    /// The name of the crate; also the prefix of its element keys.
    pub name: &'static str,
    /// Insert the feature's state and register its services.
    pub init: fn(&mut Shell),
    pub actions: &'static [Action],
    pub parts: &'static [Part],
    pub viewers: &'static [Viewer],
    pub tabs: &'static [Tab],
    /// Dialogs and popups, drawn above everything.
    pub overlay: Option<Overlay>,
    pub on_event: Option<fn(&mut Shell, &Event, &mut Tx)>,
    /// Keys no action claimed, while no text field has the focus.
    pub on_key: Option<fn(&mut Shell, &KeyEvent, &mut Tx) -> bool>,
    /// Called on every poll with the clock; true redraws.
    pub tick: Option<fn(&mut Shell, f64, &mut Tx) -> bool>,
    /// Start saving what is not saved yet and say how far it is. Asked again on
    /// every poll until nothing is left.
    pub flush: Option<fn(&mut Shell, &mut Tx) -> Flush>,
}

impl Plugin {
    /// Does nothing: the base of every plugin.
    pub const EMPTY: Plugin = Plugin {
        name: "",
        init: |_| {},
        actions: &[],
        parts: &[],
        viewers: &[],
        tabs: &[],
        overlay: None,
        on_event: None,
        on_key: None,
        tick: None,
        flush: None,
    };
}

/// Where a [`Part`] is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    ToolbarStart,
    ToolbarEnd,
    Sidebar,
    SidebarFoot,
    AboveMain,
    OverMain,
    RightPanelHead,
}

pub struct Part {
    pub place: Place,
    /// Parts of one place are drawn from the lowest to the highest.
    pub order: i16,
    pub when: fn(&Shell) -> bool,
    pub view: View,
}

/// Shows the target in the main area.
pub struct Viewer {
    pub id: &'static str,
    /// How well it shows the target; the highest wins, `None` is "not at all".
    /// Also asked before the target is open, to learn whether it can be: look at
    /// the target, and at a page with [`Shell::doc_for`].
    pub fits: fn(&Shell, &Target) -> Option<u8>,
    pub view: View,
    pub header: Option<View>,
    /// The ids of the tabs that make sense beside it. Without any, there is no
    /// right panel.
    pub tabs: &'static [&'static str],
}

/// A tab of the right panel.
pub struct Tab {
    /// As stored in `ui.toml`: "links", "agent", ...
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static Icon,
    pub order: i16,
    /// A count or a mark on its icon.
    pub badge: fn(&Shell) -> Option<Badge>,
    pub view: View,
}

/// A mark on the icon of a tab, with the words a screen reader says for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub kind: BadgeKind,
    /// "3 attachments", "Agent working"
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    Count(usize),
    Dot(DotColor),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotColor {
    Good,
    /// Like `Good`, and it pulses.
    Busy,
    Attention,
    /// Only a ring.
    Off,
}

/// A command. The toolbar, the menus, command mode, the help and the keyboard
/// all come from here.
pub struct Action {
    /// The ids of the old app, such as `page.rename`.
    pub id: &'static str,
    pub label: fn(&Shell) -> String,
    pub icon: &'static Icon,
    /// In place of `icon`, for one that changes with the state.
    pub icon_now: Option<fn(&Shell) -> &'static Icon>,
    /// Other words command mode finds it by.
    pub synonyms: &'static [&'static str],
    pub keys: &'static [Chord],
    pub when: fn(&Shell) -> bool,
    /// Its keys also work while a dialog is open, unless that is a question.
    pub over_dialogs: bool,
    /// Its keys belong to the text field that has the focus.
    pub outside_text: bool,
    /// Shown in red.
    pub destructive: bool,
    /// Not listed in command mode.
    pub hidden: bool,
    pub place: Option<ToolbarSpot>,
    pub run: Act,
}

impl Action {
    /// Always available, without keys or a button: the base of every action.
    pub const EMPTY: Action = Action {
        id: "",
        label: |_| String::new(),
        icon: &icons::COMMAND,
        icon_now: None,
        synonyms: &[],
        keys: &[],
        when: |_| true,
        over_dialogs: false,
        outside_text: false,
        destructive: false,
        hidden: false,
        place: None,
        run: |_, _| {},
    };

    /// The icon to draw beside the label.
    pub fn icon(&self, s: &Shell) -> &'static Icon {
        self.icon_now.map_or(self.icon, |icon| icon(s))
    }
}

/// Where the toolbar offers an action, each with its order there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarSpot {
    /// A button after Back and Forward.
    Start(i16),
    /// A button before the one of the right panel. Search is 10, git 20, the
    /// history 30, the trash 40.
    End(i16),
    NewMenu(i16),
    /// The first part of the menu at the right end: what to do with the open
    /// page.
    PageMenu(i16),
    /// The rest of that menu. The shell takes 20 for the theme, 30 to 32 for
    /// the zoom and 100 for Quit. The others, in the old order: all commands
    /// 10, console 40, new folder 50, vault info 60, credentials 70, shortcuts
    /// 80, about 90.
    MoreMenu(i16),
}

/// How far saving is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flush {
    Clean,
    Saving,
    /// It cannot be saved now; the person was told or is told with this text.
    Failed(String),
}
