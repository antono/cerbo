//! Read mode: the open page as [`MarkdownView`] draws it, and what a press in
//! it does.

use crate::zoom;
use adw::prelude::*;
use cerbo_core::vault::VaultObject;
use cerbo_services::{AppEvent, ServiceResult};
use cerbo_ui::actions::KeyPress;
use cerbo_ui::{
    AppMsg, AreaCx, Change, MainView, Mode, News, SelectionSource, Subscription, TextSelection, TextSource,
};
use cerbo_ui_markdown::{
    Context, Enlarge, Heading, LinkTarget, MarkdownView, Task, ViewEvent, ViewKind, listed,
};
use gtk::{gdk, glib};
use relm4::{Component, ComponentParts, ComponentSender};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// One press of J, K or an arrow.
const STEP: f64 = 100.0;
/// Pictures of unknown objects within this time ask for one reading.
const TOGETHER: Duration = Duration::from_millis(150);
/// The outline follows the reader at most this often.
const HEADING_EVERY: Duration = Duration::from_millis(120);

pub fn contribute_help(cx: &AreaCx) {
    cx.actions.contribute_help(cerbo_ui::actions::HelpGroup::Navigation, "j Down", "Scroll down in the preview");
    cx.actions.contribute_help(cerbo_ui::actions::HelpGroup::Navigation, "k Up", "Scroll up in the preview");
}

pub struct Page {
    cx: AreaCx,
    zoom: relm4::Sender<zoom::Msg>,
    view: MarkdownView,
    selection: Rc<dyn SelectionSource>,
    /// The vault's objects as the renderer knows them, and whose they are.
    context: Option<(String, Rc<Context>)>,
    /// The newest question for them.
    asked: u64,
    /// The page whose text `AppState::text` holds.
    text_of: Option<String>,
    /// The page in the view.
    drawn: Option<String>,
    /// Objects the lists were read again for, until another page opens.
    looked_for: HashSet<String>,
    looking: bool,
    /// Which of the view's headings the outline lists.
    listed: Vec<usize>,
    heading: Option<usize>,
    heading_waits: bool,
    scroll: adw::TimedAnimation,
    _news: Subscription,
}

#[derive(Debug)]
pub enum Msg {
    State(Change),
    /// The daemon says that an object changed: its bytes may have come.
    ObjectChanged,
    Objects(u64, String, ServiceResult<Vec<VaultObject>>),
    View(ViewEvent),
    /// Bring this heading of the outline to the top.
    Heading(usize),
    /// Down is more than 0.
    Scroll(f64),
    ReadLists,
    TellHeading,
}

impl Component for Page {
    type Init = (AreaCx, relm4::Sender<zoom::Msg>);
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::Bin;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::Bin::builder().name("area-preview-preview").hexpand(true).vexpand(true).build()
    }

    fn init((cx, zoom): Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let input = sender.input_sender().clone();
        // Messages wait, so that nothing changes the view from within itself.
        let view = MarkdownView::new("page-preview", ViewKind::Page, move |event| input.emit(Msg::View(event)));
        root.set_child(Some(view.widget()));
        let scroller = view.scroller().expect("a page scrolls");
        let target = adw::PropertyAnimationTarget::new(&scroller.vadjustment(), "value");
        let scroll = adw::TimedAnimation::new(scroller, 0.0, 0.0, 150, target);
        scroll.set_easing(adw::Easing::EaseOutCubic);

        let input = sender.input_sender().clone();
        let news = cx.events.subscribe(move |news| match news {
            News::State(change) => input.emit(Msg::State(*change)),
            News::Service(AppEvent::FromDaemon(cerbo_core::rpc::Event::PageChanged { .. })) => {
                input.emit(Msg::ObjectChanged);
            }
            _ => {}
        });
        install_scroll_keys(&cx, view.widget(), sender.input_sender().clone());
        let selection = Rc::new(PageSelection { cx: cx.clone(), view: view.clone() });
        let model = Page {
            cx,
            zoom,
            view,
            selection,
            context: None,
            asked: 0,
            text_of: None,
            drawn: None,
            looked_for: HashSet::new(),
            looking: false,
            listed: Vec::new(),
            heading: None,
            heading_waits: false,
            scroll,
            _news: news,
        };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            Msg::State(Change::Vault) => {
                (self.context, self.text_of) = (None, None);
                self.read_objects(&sender);
            }
            Msg::State(Change::Lists) | Msg::ObjectChanged => self.read_objects(&sender),
            Msg::State(Change::Text) => {
                self.text_of = self.cx.state.read().page().map(str::to_owned);
                self.draw(root);
            }
            Msg::State(Change::Main) => {
                if self.text_of.as_deref() != self.cx.state.read().page() {
                    self.text_of = None;
                }
                self.draw(root);
            }
            Msg::State(Change::Mode) => self.draw(root),
            Msg::State(_) => {}
            Msg::Objects(number, vault, answer) => {
                if number != self.asked {
                    return;
                }
                match answer {
                    Ok(objects) => self.context = Some((vault.clone(), Rc::new(Context::new(&vault, &objects)))),
                    Err(e) => self.cx.failed("read the vault's objects", &e),
                }
                self.draw(root);
            }
            Msg::View(event) => self.heard(event, &sender),
            Msg::Heading(index) => {
                let headings = self.view.headings();
                if let Some(heading) = self.listed.get(index).and_then(|i| headings.get(*i)) {
                    self.scroll.reset();
                    self.view.scroll_to_heading(&heading.slug);
                    self.view.text_view().grab_focus();
                }
            }
            Msg::Scroll(by) => self.scroll_by(by),
            Msg::ReadLists => {
                self.looking = false;
                self.cx.send(AppMsg::ReloadLists);
            }
            Msg::TellHeading => {
                self.heading_waits = false;
                self.tell_heading();
            }
        }
    }
}

impl Page {
    fn read_objects(&mut self, sender: &ComponentSender<Self>) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        self.asked += 1;
        let (number, id, input) = (self.asked, vault.clone(), sender.input_sender().clone());
        self.cx.ask(move |s| s.vault_objects(&id), move |r| input.emit(Msg::Objects(number, vault, r)));
    }

    /// Bring the view up to date. Nothing is drawn while something else is
    /// shown, nor before the text and the vault's objects are there.
    fn draw(&mut self, root: &adw::Bin) {
        let s = self.cx.state.read();
        let Some(page) = s.page().map(str::to_owned) else {
            self.drawn = None;
            return self.view.open("");
        };
        if s.main_view() != MainView::Preview {
            // The page of before must not be seen when this one is shown.
            let other = self.drawn.as_ref() != Some(&page);
            drop(s);
            if other && self.drawn.take().is_some() {
                self.view.open("");
            }
            return;
        }
        let ready = self.text_of.as_ref() == Some(&page)
            && self.context.as_ref().is_some_and(|(vault, _)| Some(vault) == s.vault.as_ref());
        let temporary = s.shown.as_ref().is_some_and(|s| s.temporary);
        let text = s.text.clone();
        let prefixes = s.lists_loaded.then(|| s.prefixes.clone());
        let title = s.title(&page).unwrap_or_default().to_owned();
        let folder = s.vault().map(|v| PathBuf::from(&v.path));
        drop(s);

        let other = self.drawn.as_ref() != Some(&page);
        if other {
            self.scroll.reset();
            self.looked_for.clear();
            self.heading = None;
        }
        if !ready {
            if other && self.drawn.take().is_some() {
                self.view.open("");
            }
            return;
        }
        if temporary { root.add_css_class("temporary") } else { root.remove_css_class("temporary") }
        let Some((_, objects)) = &self.context else { return };
        let mut context = (**objects).clone();
        context.prefixes = prefixes;
        context.assets = folder.map(|f| f.join(title_slug(&title)).join("assets"));
        self.view.set_context(Rc::new(context));
        if other {
            self.view.open(&text);
        } else {
            self.view.set_text(&text);
        }
        self.drawn = Some(page);
        self.listed = listed_indexes(&self.view.headings());
        self.tell_heading();
    }

    fn heard(&mut self, event: ViewEvent, sender: &ComponentSender<Self>) {
        match event {
            ViewEvent::Link(target) => self.follow(target),
            ViewEvent::Task(task) => self.tick(task),
            ViewEvent::Edit(_) => self.cx.send(AppMsg::SetMode(Mode::Write)),
            ViewEvent::Enlarge(what) => self.enlarge(what),
            ViewEvent::UnknownObject(uuid) => {
                if self.looked_for.insert(uuid) && !std::mem::replace(&mut self.looking, true) {
                    let input = sender.input_sender().clone();
                    glib::timeout_add_local_once(TOGETHER, move || input.emit(Msg::ReadLists));
                }
            }
            ViewEvent::SelectionChanged => self.cx.selections.touched(&self.selection),
            ViewEvent::Heading(index) => {
                self.heading = index;
                if !std::mem::replace(&mut self.heading_waits, true) {
                    let input = sender.input_sender().clone();
                    glib::timeout_add_local_once(HEADING_EVERY, move || input.emit(Msg::TellHeading));
                }
            }
        }
    }

    fn follow(&self, target: LinkTarget) {
        match target {
            LinkTarget::Object { uuid, .. } => {
                self.cx.send(AppMsg::open(uuid));
            }
            LinkTarget::Foreign { .. } => self.cx.toast("Links to other vaults cannot be opened yet."),
            LinkTarget::Web(url) => self.cx.send(AppMsg::OpenHref(url)),
            LinkTarget::Heading(slug) => {
                self.scroll.reset();
                self.view.scroll_to_heading(&slug);
            }
            // Old and unknown addresses never lead anywhere.
            LinkTarget::Dead(_) => {}
        }
    }

    /// The editor owns the text and saves it; the box follows when the text
    /// comes back, so it never shows what was not written.
    fn tick(&self, task: Task) {
        let text = self.view.source();
        let (Some(uuid), Some((range, mark))) = (self.drawn.clone(), task.flip(&text)) else { return };
        self.cx.send(AppMsg::ReplaceText {
            uuid,
            start: range.start,
            end: range.end,
            expected: text[range].to_owned(),
            text: mark.to_owned(),
        });
    }

    fn enlarge(&self, what: Enlarge) {
        self.zoom.emit(match what {
            Enlarge::Image { source, alt } => zoom::Msg::Picture(source, alt),
            Enlarge::Diagram(source) => zoom::Msg::Diagram(source),
        });
    }

    fn scroll_by(&self, by: f64) {
        let Some(v) = self.view.scroller().map(|s| s.vadjustment()) else { return };
        self.view.let_go();
        // Presses in a row add up instead of starting over.
        let running = self.scroll.state() == adw::AnimationState::Playing;
        let from = if running { self.scroll.value_to() } else { v.value() };
        let to = (from + by).clamp(v.lower(), (v.upper() - v.page_size()).max(v.lower()));
        self.scroll.set_value_from(v.value());
        self.scroll.set_value_to(to);
        self.scroll.play();
    }

    fn tell_heading(&self) {
        if self.cx.state.read().main_view() != MainView::Preview || self.drawn.is_none() {
            return;
        }
        let now = self.heading.and_then(|h| self.listed.iter().rposition(|i| *i <= h));
        if self.cx.state.read().heading != now {
            self.cx.state.update(Change::Heading, |s| s.heading = now);
        }
    }
}

/// The view knows the headings in lists and quotes too; the outline does not.
fn listed_indexes(all: &[Heading]) -> Vec<usize> {
    let shown: HashSet<usize> = listed(all).map(|h| h.range.start).collect();
    (0..all.len()).filter(|i| shown.contains(&all[*i].range.start)).collect()
}

/// The folder a page of the old layout had, from its title.
fn title_slug(title: &str) -> String {
    let plain = glib::normalize(title.to_lowercase(), glib::NormalizeMode::All);
    let kept: String = plain
        .chars()
        .filter_map(|c| match c {
            'a'..='z' | '0'..='9' => Some(c),
            c if c == '-' || c.is_whitespace() => Some('-'),
            _ => None,
        })
        .collect();
    kept.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

/// J, K and the arrows scroll wherever the focus is, unless it is in
/// something that uses these keys itself: the tree, a list, a text field.
fn install_scroll_keys(cx: &AreaCx, page: &gtk::Widget, input: relm4::Sender<Msg>) {
    let handle = {
        let cx = cx.clone();
        Rc::new(move |key: gdk::Key, code: u32, state: gdk::ModifierType| {
            if state.contains(gdk::ModifierType::SUPER_MASK)
                || cx.dialogs.is_open()
                || cx.state.read().main_view() != MainView::Preview
                || typing(&cx.window)
            {
                return glib::Propagation::Proceed;
            }
            let Some(by) = way(&KeyPress::new(key, code, state)) else { return glib::Propagation::Proceed };
            input.emit(Msg::Scroll(by * STEP));
            glib::Propagation::Stop
        })
    };
    // In the page before its text sees the key, elsewhere after everybody else.
    for (widget, phase) in [
        (page.clone(), gtk::PropagationPhase::Capture),
        (cx.window.clone().upcast(), gtk::PropagationPhase::Bubble),
    ] {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(phase);
        let handle = handle.clone();
        keys.connect_key_pressed(move |_, key, code, state| handle(key, code, state));
        widget.add_controller(keys);
    }
}

fn way(press: &KeyPress) -> Option<f64> {
    match press.name.as_str() {
        _ if press.ctrl || press.alt || press.shift => None,
        "j" | "down" => Some(1.0),
        "k" | "up" => Some(-1.0),
        _ => None,
    }
}

fn typing(window: &adw::ApplicationWindow) -> bool {
    gtk::prelude::GtkWindowExt::focus(window)
        .is_some_and(|w| w.is::<gtk::Text>() || w.downcast_ref::<gtk::TextView>().is_some_and(|v| v.is_editable()))
}

/// What the agent quotes.
struct PageSelection {
    cx: AreaCx,
    view: MarkdownView,
}

impl SelectionSource for PageSelection {
    fn selection(&self) -> Option<TextSelection> {
        let s = self.cx.state.read();
        if s.main_view() != MainView::Preview || !self.view.has_selection() {
            return None;
        }
        let uuid = s.page()?.to_owned();
        let title = s.title(&uuid).unwrap_or_default().to_owned();
        drop(s);
        let text = self.view.selected_markdown();
        if text.trim().is_empty() {
            return None;
        }
        Some(TextSelection {
            text,
            source: TextSource::Object { uuid, title },
            area: self.view.selection_rect()?,
            anchor: self.view.text_view().clone().upcast(),
        })
    }

    fn clear_selection(&self) {
        let buffer = self.view.text_view().buffer();
        buffer.place_cursor(&buffer.iter_at_mark(&buffer.get_insert()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_a_page_comes_from_its_title() {
        for (title, slug) in [
            ("My First Page", "my-first-page"),
            ("Café  Zürich", "cafe-zurich"),
            ("a_b -- c!", "ab-c"),
            (" -137- ", "137"),
            ("Привет", ""),
        ] {
            assert_eq!(title_slug(title), slug);
        }
    }

    #[test]
    fn the_outline_leaves_out_what_is_in_lists_and_quotes() {
        let headings = cerbo_ui_markdown::parse("# A\n\n> # quoted\n\n## \n\n## B\n", true).headings;
        let shown: Vec<_> = listed_indexes(&headings).into_iter().map(|i| headings[i].text.clone()).collect();
        assert_eq!(shown, ["A", "B"]);
        assert_eq!(cerbo_ui_markdown::depths(listed(&headings)), [0, 1]);
    }

    #[test]
    fn plain_keys_scroll_on_any_layout() {
        let none = gdk::ModifierType::empty();
        let way = |key, code, state| way(&KeyPress::new(key, code, state));
        assert_eq!(way(gdk::Key::j, 44, none), Some(1.0));
        assert_eq!(way(gdk::Key::Cyrillic_o, 44, none), Some(1.0));
        assert_eq!(way(gdk::Key::Cyrillic_el, 45, none), Some(-1.0));
        assert_eq!(way(gdk::Key::Up, 111, none), Some(-1.0));
        assert_eq!(way(gdk::Key::J, 44, gdk::ModifierType::SHIFT_MASK), None);
        assert_eq!(way(gdk::Key::j, 44, gdk::ModifierType::CONTROL_MASK), None);
        assert_eq!(way(gdk::Key::x, 53, none), None);
    }
}
