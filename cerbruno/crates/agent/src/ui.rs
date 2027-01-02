//! What the tab itself remembers, and the small parts its views share.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use cerbo_core::agilo;
use cerbo_core::rpc::AgentKind;
use cerbruno_shell::{ChatItem, Lane, LinkStatus, Shell, widgets};
use rune::{El, Icon, TextEdit, Tx, icon, row, text};
use rune_kit::{ControlSize, CopyButton, IconButton, IconButtonVariant, Kit, SelectState};

use crate::chat::{self, Chat};
use crate::comment;
use crate::feed::WINDOW;
use crate::models::Models;
use crate::settings;
use crate::status::{self, Screen};

/// How long a copy button says "Copied", in seconds.
const COPIED: f64 = 1.5;
/// While Agilo is not set up, look this often whether it is.
const LOOK: Duration = Duration::from_millis(500);

pub struct Panel {
    /// The list of sessions is open under the header.
    pub sessions: bool,
    pub settings: bool,
    /// The session the fields below belong to.
    session: Option<String>,
    /// So many of the newest entries are shown.
    pub limit: usize,
    /// The person scrolled away from the end.
    pub away: bool,
    /// What the person opened: thoughts, groups of calls, long texts.
    unfolded: HashSet<String>,
    /// The one tool call that is open.
    pub call: Option<String>,
    copied: Option<(String, f64)>,
    pub picker: SelectState,
    pub effort: SelectState,
    pub default_effort: SelectState,
    /// The open list of models.
    pub models: Option<Models>,
    pub usage: bool,
    pub menu: Option<comment::Menu>,
    /// The passage that is selected.
    pub passage: Option<ChatItem>,
    /// It stays as it is: nobody drags over the text any more.
    pub settled: bool,
    settles: f64,
    pub comment: Option<Comment>,
    /// What the agents may do here, in words.
    pub access: Option<String>,
    visible: bool,
    /// Some dialog of the app was open.
    dialog: bool,
    /// When to look for the settings of Agilo.
    look: Option<Instant>,
}

/// So long a selection must stay the same before something appears over it, in
/// seconds.
const SETTLE: f64 = 0.25;

/// The dialog in which a passage gets a comment.
pub struct Comment {
    pub item: ChatItem,
    pub edit: TextEdit,
}

impl Default for Panel {
    fn default() -> Panel {
        Panel {
            sessions: false,
            settings: false,
            session: None,
            limit: WINDOW,
            away: false,
            unfolded: HashSet::new(),
            call: None,
            copied: None,
            picker: SelectState::default(),
            effort: SelectState::default(),
            default_effort: SelectState::default(),
            models: None,
            usage: false,
            menu: None,
            passage: None,
            settled: false,
            settles: 0.0,
            comment: None,
            access: None,
            visible: false,
            dialog: false,
            look: None,
        }
    }
}

impl Panel {
    pub fn is_open(&self, what: &str) -> bool {
        self.unfolded.contains(what)
    }

    pub fn toggle(&mut self, what: &str) {
        if !self.unfolded.remove(what) {
            self.unfolded.insert(what.to_owned());
        }
    }
}

pub fn panel(s: &mut Shell) -> &mut Panel {
    s.get_mut::<Panel>()
}

pub fn is_visible(s: &Shell) -> bool {
    s.panel_shown(cerbruno_shell::Side::Right) && s.tab() == Some("agent")
}

/// Keep up with what is shown. True when the view changed.
pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let passage = comment::passage(s, tx);
    let visible = is_visible(s);
    let dialog = s.dialog_open();
    let open = s.get::<Chat>().open.clone();
    let panel = panel(s);
    let mut changed = false;
    if panel.passage != passage {
        panel.passage = passage;
        panel.settled = false;
        panel.settles = clock + SETTLE;
        tx.wake_at(panel.settles);
        changed = true;
    } else if !panel.settled && clock >= panel.settles {
        panel.settled = true;
        changed = true;
    }
    if panel.session != open {
        panel.session = open;
        panel.limit = WINDOW;
        panel.away = false;
        panel.unfolded.clear();
        panel.call = None;
        panel.usage = false;
        panel.models = None;
        changed = true;
    }
    if panel.copied.take_if(|(_, until)| clock >= *until).is_some() {
        changed = true;
    }
    let shown = !std::mem::replace(&mut panel.visible, visible) && visible;
    // The dialog with the settings of the agents may have been the one that
    // closed.
    let closed = std::mem::replace(&mut panel.dialog, dialog) && !dialog;
    let choosing = panel.settings;
    let linked = matches!(s.link(), LinkStatus::Connected { .. });
    if shown || closed && visible && linked {
        // An agent may have been installed, or signed in to, meanwhile.
        chat::load_agents(s);
    }
    if closed && choosing && linked {
        // The API of Agilo tells which models there are.
        chat::load_options(s);
    }
    if shown || closed {
        settings::read_access(s);
    }
    if visible {
        look_for_agilo(s, clock, tx);
    }
    changed
}

/// The form that sets Agilo up is of another feature, which only stores what
/// was typed. So look for the file while the form is shown.
fn look_for_agilo(s: &mut Shell, clock: f64, tx: &mut Tx) {
    let chat = s.get::<Chat>();
    let screen = status::screen(s.link(), chat.agents.as_deref(), chat.chosen);
    if screen != Screen::SignedOut(AgentKind::Agilo) {
        return;
    }
    let now = Instant::now();
    let look = &mut panel(s).look;
    if let Some(at) = look.filter(|at| now < *at) {
        tx.wake_at(clock + (at - now).as_secs_f64());
        return;
    }
    *look = Some(now + LOOK);
    tx.wake_at(clock + LOOK.as_secs_f64());
    s.spawn(
        Lane::Files,
        |b| agilo::path(&b.dirs().config_dir).is_file(),
        |s, ready, _| {
            if ready {
                chat::load_agents(s);
                if panel(s).settings {
                    chat::load_options(s);
                }
            }
        },
    );
}

/// A small button with only an icon; its name is also its tooltip.
pub fn tool(k: &Kit, icon: &'static Icon, label: impl Into<String>) -> IconButton {
    let label = label.into();
    IconButton::new(icon)
        .variant(IconButtonVariant::Ghost)
        .side(widgets::target(k, 28.0))
        .help(label.clone())
        .label(label)
}

/// The height of a box that scrolls inside the feed. On a phone the feed itself
/// is hardly higher than that, and a finger must find a place beside the box.
pub fn box_height(k: &Kit, points: f32) -> f32 {
    if k.touch_controls() {
        points.min(120.0)
    } else {
        points
    }
}

/// Copies `value`. `key` is unique in the window.
pub fn copy(s: &Shell, key: String, label: &str, value: &str, k: &Kit) -> El {
    let copied = s.get::<Panel>().copied.as_ref();
    let copied = copied.is_some_and(|(of, _)| *of == key);
    let of = key.clone();
    CopyButton::new(value)
        .label(label)
        .help(label)
        .copied_label("Copied")
        .copied(copied)
        .icon_variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_copy(move |s: &mut Shell, tx: &mut Tx| {
            let until = tx.clock() + COPIED;
            panel(s).copied = Some((of.clone(), until));
            tx.wake_at(until);
        })
        .build(k)
        .key(key)
}

pub fn small_icon(of: &'static Icon, k: &Kit) -> El {
    icon(of, 14.0).color(k.c.icon_muted).a11y_hidden()
}

/// A line of small muted text.
pub fn quiet(k: &Kit, line: impl Into<String>) -> El {
    text(line.into())
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap()
}

/// The frame of a chip: an icon, words and a button.
pub fn chip(k: &Kit) -> El {
    row()
        .role("listitem")
        .shrink()
        .min_w(0.0)
        .h(widgets::target(k, 24.0))
        .px(6.0)
        .gap(4.0)
        .center_y()
        .radius(k.radius.sm)
        .border(1.0, k.c.border_base)
        .fill(k.c.bg_base)
}

/// Words of one line in a chip.
pub fn word(k: &Kit, word: impl Into<String>) -> El {
    text(word.into())
        .font(k.ty.small)
        .color(k.c.text_base)
        .truncate()
        .min_w(0.0)
}

/// The head of something that opens and closes.
pub fn fold(what: String, label: &str, open: bool, k: &Kit) -> El {
    use cerbruno_shell::icons;
    let arrow = if open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    row()
        .key(what.clone())
        .role("button")
        .label(label.to_owned())
        .expanded(open)
        .focusable(true)
        .center_y()
        .gap(4.0)
        .px(4.0)
        .h(widgets::target(k, 22.0))
        .radius(k.radius.sm)
        .hover_fill(k.c.hover)
        .on_press(move |s: &mut Shell| panel(s).toggle(&what))
        .child(small_icon(arrow, k))
        .child(
            text(label.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted),
        )
}
