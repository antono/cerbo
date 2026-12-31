//! The chat: the newest entries of a session, followed at their end unless the
//! person scrolled up.

use super::approval::ApprovalRow;
use super::message::{AgentRow, ChangedRow, NoticeRow, UserRow, hint};
use super::tools::ToolsRow;
use super::{column, only_class};
use crate::logic::agents;
use crate::logic::feed::{self, Body, Entry, SessionView, WINDOW};
use crate::store::{Data, Store};
use cerbo_ui::widgets::{Menu, MenuEntry, context_menu, icon_button};
use cerbo_ui::{AppMsg, AreaCx, SelectionSource, TextSelection, TextSource, icons};
use cerbo_ui_markdown::{
    Context, DiagramStyle, Enlarge, ImageSource, LinkTarget, MarkdownView, ViewEvent, diagram_svg,
};
use gtk::prelude::*;
use gtk::{gdk, glib, graphene};
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// How near to the end still counts as being there.
const NEAR_END: f64 = 24.0;

/// What an empty chat says. Naming a page is told here: the placeholder of the
/// field must be short.
const EMPTY: &str = "Ask the agent about this vault.\nType @ to name a page.";

/// What the rows need to know and do.
#[derive(Clone)]
pub struct Links {
    pub cx: AreaCx,
    pub store: Store,
    /// Of the vault, for links and pictures in replies.
    page: Rc<RefCell<Rc<Context>>>,
    /// Approvals nobody waits for any more.
    stale: Rc<RefCell<HashSet<u64>>>,
    selected: Rc<dyn Fn()>,
}

impl Links {
    pub fn context(&self) -> Rc<Context> {
        self.page.borrow().clone()
    }

    /// The title of any object of the vault, views and temporary ones too.
    pub fn title(&self, uuid: &str) -> Option<String> {
        let s = self.cx.state.read();
        let title = s.title(uuid).or_else(|| s.views.iter().find(|v| v.uuid == uuid).map(|v| v.title.as_str()));
        title.filter(|t| !t.is_empty()).map(Into::into)
    }

    pub fn is_pending(&self, approval: u64) -> bool {
        !self.stale.borrow().contains(&approval)
    }

    pub fn on_view(&self, view: &MarkdownView, event: ViewEvent) {
        match event {
            ViewEvent::Link(target) => self.follow(view, target),
            ViewEvent::Enlarge(Enlarge::Image { source: ImageSource::File(file), alt }) => {
                self.cx.send(AppMsg::ZoomPicture { file, title: alt });
            }
            ViewEvent::Enlarge(Enlarge::Diagram(source)) => {
                let style = DiagramStyle::current();
                let cx = self.cx.clone();
                self.cx.ask(
                    move |_| diagram_svg(&source, &style),
                    move |svg| match svg {
                        Ok(svg) => cx.send(AppMsg::ZoomSvg { svg, title: "Diagram".into() }),
                        Err(e) => cx.toast(format!("Could not draw the diagram: {e}")),
                    },
                );
            }
            ViewEvent::SelectionChanged => (self.selected)(),
            // Pictures from the web are not loaded, so there is nothing to
            // enlarge, and no page stands behind a message.
            ViewEvent::Enlarge(Enlarge::Image { .. })
            | ViewEvent::Task(_)
            | ViewEvent::Edit(_)
            | ViewEvent::UnknownObject(_)
            | ViewEvent::Heading(_) => {}
        }
    }

    fn follow(&self, view: &MarkdownView, target: LinkTarget) {
        let msg = match target {
            LinkTarget::Object { uuid, .. } => AppMsg::OpenHref(cerbo_core::uri::local(&uuid)),
            LinkTarget::Foreign { vault, uuid } => AppMsg::OpenHref(cerbo_core::uri::absolute(&vault, &uuid)),
            LinkTarget::Web(url) => return self.cx.send(AppMsg::OpenHref(url)),
            LinkTarget::Heading(slug) => {
                view.scroll_to_heading(&slug);
                return;
            }
            LinkTarget::Dead(_) => return,
        };
        self.cx.send(msg);
        self.cx.send(AppMsg::CloseDrawers);
    }
}

/// A row of the feed.
pub trait Rows {
    fn widget(&self) -> gtk::Widget;
    /// Show this state of the entry; `false` when the row must be made anew.
    fn update(&self, entry: &Entry, links: &Links) -> bool;
    fn markdown(&self) -> Option<&MarkdownView> {
        None
    }
}

struct Row {
    entry: Entry,
    drawn: Box<dyn Rows>,
}

fn make(entry: &Entry, links: &Links) -> Row {
    let drawn: Box<dyn Rows> = match entry {
        Entry::Tools { .. } => Box::new(ToolsRow::new()),
        Entry::One(item) => match &item.body {
            Body::User { text, context, files } => Box::new(UserRow::new(links, text, context, files)),
            Body::Agent(_) => Box::new(AgentRow::new(links)),
            Body::Approval { info, .. } => Box::new(ApprovalRow::new(info, links)),
            Body::Changed { .. } => Box::new(ChangedRow::new(links)),
            Body::Notice { failed, text, detail } => Box::new(NoticeRow::new(*failed, text, detail.as_deref())),
            Body::Tool(_) | Body::Thought(_) => unreachable!("tool calls and thoughts are grouped"),
        },
    };
    drawn.update(entry, links);
    Row { entry: entry.clone(), drawn }
}

struct Inner {
    root: gtk::Overlay,
    scroll: gtk::ScrolledWindow,
    port: gtk::Viewport,
    list: gtk::Box,
    earlier: gtk::Button,
    empty: gtk::Box,
    spinner: adw::Spinner,
    hint: gtk::Label,
    jump: gtk::Button,
    links: Links,
    rows: RefCell<VecDeque<Row>>,
    /// What is drawn: the session and its feed.
    session: RefCell<Option<String>>,
    view: RefCell<Rc<SessionView>>,
    /// The agent is in a turn: a thought at the end goes on.
    working: Cell<bool>,
    limit: Cell<usize>,
    stuck: Cell<bool>,
    /// The distance to the end that must stay while older entries appear.
    hold: Cell<Option<f64>>,
    /// The height changed and [`Inner::settle`] is due.
    settling: Cell<bool>,
}

#[derive(Clone)]
pub struct FeedView(Rc<Inner>);

/// The menu of the selected text: what is on offer, by the hub's selection.
pub fn selection_menu(cx: &AreaCx, copy: impl Fn() + 'static) -> Menu {
    let send = |msg: AppMsg| {
        let cx = cx.clone();
        move || cx.send(msg.clone())
    };
    Menu::new().section([MenuEntry::new("_Copy", copy).accel("<Control>c")]).section([
        MenuEntry::new("_Add Selection to Chat Context", send(AppMsg::QuoteSelection)),
        MenuEntry::new("Co_mment…", send(AppMsg::CommentSelection)),
    ])
}

impl FeedView {
    pub fn new(cx: &AreaCx, store: &Store) -> Self {
        let list = column("agent-feed-list", 12);
        list.add_css_class("agent-feed");
        let earlier = gtk::Button::builder().name("agent-show-earlier").halign(gtk::Align::Center).build();
        earlier.add_css_class("flat");
        list.append(&earlier);
        // A click into a tall message must not scroll to its top.
        let port = gtk::Viewport::builder().scroll_to_focus(false).child(&list).build();
        let scroll = gtk::ScrolledWindow::builder()
            .name("agent-feed")
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&port)
            .accessible_role(gtk::AccessibleRole::Log)
            .build();
        scroll.update_property(&[gtk::accessible::Property::Label("Agent conversation")]);
        let empty = column("agent-feed-empty", 12);
        empty.set_valign(gtk::Align::Center);
        empty.set_halign(gtk::Align::Center);
        empty.set_can_target(false);
        let spinner = adw::Spinner::builder().height_request(32).build();
        let hint = hint("agent-feed-hint");
        empty.append(&spinner);
        empty.append(&hint);
        let jump = icon_button("agent-jump-latest", icons::TO_END, "Jump to the Newest Message");
        for class in ["circular", "osd"] {
            jump.add_css_class(class);
        }
        jump.remove_css_class("flat");
        jump.set_halign(gtk::Align::End);
        jump.set_valign(gtk::Align::End);
        jump.set_margin_end(18);
        jump.set_margin_bottom(12);
        let root = gtk::Overlay::builder().child(&scroll).vexpand(true).build();
        root.add_overlay(&empty);
        root.add_overlay(&jump);

        let me = Rc::new_cyclic(|me: &Weak<Inner>| {
            let weak = me.clone();
            let links = Links {
                cx: cx.clone(),
                store: store.clone(),
                page: Rc::default(),
                stale: Rc::default(),
                selected: Rc::new(move || {
                    if let Some(me) = weak.upgrade() {
                        me.links.cx.selections.touched(&(me.clone() as Rc<dyn SelectionSource>));
                    }
                }),
            };
            Inner {
                root,
                scroll,
                port,
                list,
                earlier,
                empty,
                spinner,
                hint,
                jump,
                links,
                rows: RefCell::default(),
                session: RefCell::default(),
                view: RefCell::default(),
                working: Cell::new(false),
                limit: Cell::new(WINDOW),
                stuck: Cell::new(true),
                hold: Cell::new(None),
                settling: Cell::new(false),
            }
        });
        me.connect();
        me.set_stuck(true);
        Self(me)
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    pub fn links(&self) -> Links {
        self.0.links.clone()
    }

    pub fn refresh(&self, d: &Data) {
        let me = &self.0;
        let stale = d.view.items.iter().filter_map(|i| match &i.body {
            Body::Approval { info, outcome: None } if !d.is_pending(info.id) => Some(info.id),
            _ => None,
        });
        let stale: HashSet<u64> = stale.collect();
        let restale = *me.links.stale.borrow() != stale;
        me.links.stale.replace(stale);
        if *me.session.borrow() != d.active {
            me.session.replace(d.active.clone());
            me.limit.set(WINDOW);
            me.forget();
            me.set_stuck(true);
        }
        let turned = me.working.replace(d.working()) != d.working();
        if restale || turned || !Rc::ptr_eq(&me.view.borrow(), &d.view) {
            me.view.replace(d.view.clone());
            me.draw(restale);
        }
        let empty = d.view.items.is_empty();
        me.empty.set_visible(empty);
        if empty {
            let starting = d.starting();
            me.spinner.set_visible(starting.is_some() || d.is_loading());
            me.hint.set_label(&match starting {
                Some(agent) => format!("Initializing {}…", agents::label(agent)),
                None if d.is_loading() => "Loading the session…".into(),
                None => EMPTY.into(),
            });
        }
    }

    /// Titles, or what links lead to, may have changed.
    pub fn set_context(&self, context: Context) {
        let new = Rc::new(context);
        if *self.0.links.page.borrow() != new {
            self.0.links.page.replace(new);
        }
        self.0.draw(true);
    }
}

impl Inner {
    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.earlier.connect_clicked(move |_| {
            let Some(me) = weak.upgrade() else { return };
            me.limit.set(me.limit.get() + WINDOW);
            let v = me.scroll.vadjustment();
            me.hold(v.upper() - v.value());
            me.draw(false);
        });
        let weak = Rc::downgrade(self);
        self.jump.connect_clicked(move |_| {
            let Some(me) = weak.upgrade() else { return };
            me.set_stuck(true);
            me.to_end();
        });
        let v = self.scroll.vadjustment();
        let weak = Rc::downgrade(self);
        // After the layout: only then the new height is known.
        v.connect_changed(move |_| {
            let Some(me) = weak.upgrade() else { return };
            if me.settling.replace(true) {
                return;
            }
            // Not at once: a place set while the viewport is being laid out is
            // drawn only with the next change.
            let weak = weak.clone();
            glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
                if let Some(me) = weak.upgrade() {
                    me.settling.set(false);
                    me.settle();
                }
                glib::ControlFlow::Break
            });
        });
        let weak = Rc::downgrade(self);
        v.connect_value_changed(move |v| {
            let Some(me) = weak.upgrade() else { return };
            if me.hold.get().is_none() && !me.settling.get() {
                me.set_stuck(v.upper() - v.value() - v.page_size() <= NEAR_END);
            }
        });
        // The wheel lets go of a place that is being held.
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        wheel.connect_scroll(move |_, _, _| {
            if let Some(me) = weak.upgrade() {
                me.hold.set(None);
            }
            glib::Propagation::Proceed
        });
        self.scroll.add_controller(wheel);

        // The keyboard's focus is brought into view; that of a click is there.
        let weak = Rc::downgrade(self);
        self.links.cx.window.connect_focus_widget_notify(move |window| {
            let Some(me) = weak.upgrade() else { return };
            let Some(focus) = gtk::prelude::GtkWindowExt::focus(window) else { return };
            if window.gets_focus_visible() && focus.is_ancestor(&me.list) && focus.height() < me.scroll.height() {
                me.port.scroll_to(&focus, None);
            }
        });

        // A label says nothing when its selection changes.
        let weak = Rc::downgrade(self);
        let click = gtk::GestureClick::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        click.connect_released(move |_, _, _, _| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(me) = weak.upgrade().filter(|me| me.label().is_some()) {
                    (me.links.selected)();
                }
            });
        });
        self.list.add_controller(click);

        let weak = Rc::downgrade(self);
        context_menu(&self.list, "agent-feed-menu", move |_| {
            let me = weak.upgrade()?;
            let selected = me.selection()?;
            let clipboard = me.list.clipboard();
            Some(selection_menu(&me.links.cx, move || clipboard.set_text(&selected.text)))
        });
    }

    fn set_stuck(&self, stuck: bool) {
        self.stuck.set(stuck);
        self.jump.set_visible(!stuck);
        only_class(&self.scroll, &["stuck", "free"], if stuck { "stuck" } else { "free" });
    }

    /// Go to the place that must stay after the height changed.
    fn settle(&self) {
        let v = self.scroll.vadjustment();
        if let Some(distance) = self.hold.get() {
            v.set_value(v.upper() - distance);
        } else if self.stuck.get() {
            self.to_end();
        }
    }

    fn to_end(&self) {
        let v = self.scroll.vadjustment();
        v.set_value(v.upper() - v.page_size());
    }

    /// Keep the distance to the end until the new rows have their true height.
    fn hold(self: &Rc<Self>, distance: f64) {
        self.hold.set(Some(distance));
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(800), move || {
            if let Some(me) = weak.upgrade() {
                me.hold.set(None);
            }
        });
    }

    fn forget(&self) {
        for row in self.rows.take() {
            self.list.remove(&row.drawn.widget());
        }
        self.view.replace(Rc::default());
    }

    /// `all`: also the rows whose entry is the same; what is around them changed.
    fn draw(&self, all: bool) {
        let view = self.view.borrow().clone();
        let (items, hidden) = feed::window(&view.items, self.limit.get());
        self.earlier.set_visible(hidden > 0);
        self.earlier.set_label(&format!("Show {} Earlier of {hidden}", hidden.min(WINDOW)));
        let mut old = self.rows.take();
        let mut rows = VecDeque::with_capacity(old.len());
        let mut before: gtk::Widget = self.earlier.clone().upcast();
        // Both are sorted by key.
        for entry in feed::group(items, self.working.get()) {
            while let Some(gone) = old.pop_front_if(|r| r.entry.key() < entry.key()) {
                self.list.remove(&gone.drawn.widget());
            }
            let row = match old.pop_front_if(|r| r.entry.key() == entry.key()) {
                Some(row) if row.entry == entry && !all => row,
                Some(mut row) if row.drawn.update(&entry, &self.links) => {
                    row.entry = entry;
                    row
                }
                known => {
                    if let Some(known) = known {
                        self.list.remove(&known.drawn.widget());
                    }
                    let row = make(&entry, &self.links);
                    self.list.insert_child_after(&row.drawn.widget(), Some(&before));
                    row
                }
            };
            before = row.drawn.widget();
            rows.push_back(row);
        }
        old.iter().for_each(|r| self.list.remove(&r.drawn.widget()));
        self.rows.replace(rows);
    }

    /// The label in the feed with selected text.
    fn label(&self) -> Option<gtk::Label> {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.links.cx.window)?;
        let label = focus.downcast::<gtk::Label>().ok()?;
        (label.is_ancestor(&self.list) && label.selection_bounds().is_some()).then_some(label)
    }

    fn label_selection(&self) -> Option<TextSelection> {
        let label = self.label()?;
        let (start, end) = label.selection_bounds()?;
        let shown = label.text();
        let text: String = shown.chars().skip(start as usize).take((end - start) as usize).collect();
        // The rectangle of the last character.
        let bytes = shown.chars().take(end as usize - 1).map(char::len_utf8).sum::<usize>();
        let at = label.layout().index_to_pos(bytes as i32);
        let (dx, dy) = label.layout_offsets();
        let scale = gtk::pango::SCALE;
        let (width, height) = ((at.width() / scale).max(1), at.height() / scale);
        let area = gdk::Rectangle::new(dx + at.x() / scale, dy + at.y() / scale, width, height);
        Some(TextSelection { text, source: TextSource::Chat, area, anchor: label.upcast() })
    }

    fn markdown_selection(&self) -> Option<TextSelection> {
        let rows = self.rows.borrow();
        let view = rows.iter().filter_map(|r| r.drawn.markdown()).find(|v| v.has_selection())?;
        let anchor: gtk::Widget = view.text_view().clone().upcast();
        Some(TextSelection {
            text: view.selected_markdown(),
            source: TextSource::Chat,
            area: view.selection_rect()?,
            anchor,
        })
    }
}

impl SelectionSource for Inner {
    fn selection(&self) -> Option<TextSelection> {
        if !self.list.is_mapped() {
            return None;
        }
        self.markdown_selection().or_else(|| self.label_selection()).filter(|s| !s.text.trim().is_empty())
    }

    fn clear_selection(&self) {
        if let Some(label) = self.label() {
            label.select_region(0, 0);
        }
        for view in self.rows.borrow().iter().filter_map(|r| r.drawn.markdown()).filter(|v| v.has_selection()) {
            let buffer = view.text_view().buffer();
            buffer.place_cursor(&buffer.iter_at_mark(&buffer.get_insert()));
        }
    }
}

/// Where a point of `from` is in `to`.
pub fn translate(from: &impl IsA<gtk::Widget>, to: &impl IsA<gtk::Widget>, x: i32, y: i32) -> Option<(i32, i32)> {
    let point = from.as_ref().compute_point(to, &graphene::Point::new(x as f32, y as f32))?;
    Some((point.x() as i32, point.y() as i32))
}
