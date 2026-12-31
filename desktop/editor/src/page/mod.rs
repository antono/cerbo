//! The open page in write mode, from reading its file to the last save.
//!
//! The text on screen and the file are compared by content all the time, so
//! no event has to be counted or guessed about: `saved` is what the file held
//! when it was read or written last, and what differs from it is unsaved.

mod attach;
mod conflict;
mod find;
mod picker;
mod save;
mod tools;

use crate::text::attach as naming;
use crate::text::edit::Edit;
use crate::text::format::title_range;
use crate::text::offer::{LinkIndex, Target};
use crate::view::{Doc, Editor, Event};
use adw::prelude::*;
use cerbo_core::cursor_positions::CursorPosition;
use cerbo_core::vault::VaultObject;
use cerbo_services::model::page_sync::{PageChange, on_page_changed};
use cerbo_services::{AppEvent, ServiceResult};
use cerbo_ui::widgets::Notice;
use cerbo_ui::{
    AppMsg, AreaCx, Change, MainView, Mode, News, SelectionSource, Subscription, TextSelection, TextSource, Toast,
};
use cerbo_ui_markdown::{Context, Enlarge, ImageSource, LinkTarget, listed};
use conflict::Choice;
use gtk::glib;
use naming::Item;
use relm4::tokio::sync::oneshot;
use relm4::{Component, ComponentParts, ComponentSender};
use save::{Job, Outcome};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SAVE_AFTER: Duration = Duration::from_millis(800);
const CARET_AFTER: Duration = Duration::from_secs(1);
/// The outline follows the reader at most this often.
const HEADING_EVERY: Duration = Duration::from_millis(120);
/// Pictures of unknown objects within this time ask for one reading.
const TOGETHER: Duration = Duration::from_millis(150);
/// Pages whose undo history is kept.
const KEPT: usize = 8;
/// Storing files takes longer than this: say so.
const LONG: Duration = Duration::from_secs(1);

type Key = (String, String);
type Leaver = oneshot::Sender<Result<(), String>>;

/// The page of `AppState::page`, once its file was read.
struct Open {
    key: Key,
    /// What the file holds, as far as is known.
    saved: Rc<str>,
    /// Made when it is first edited or shown in write mode.
    doc: Option<Rc<Doc>>,
    title: String,
    stored_caret: Option<CursorPosition>,
    /// Write mode showed it, and its caret is where the person put it.
    settled: bool,
    title_picked: bool,
    /// Attachments were added since the last save.
    attached: bool,
}

#[derive(Default)]
struct Saving {
    timer: Option<glib::SourceId>,
    caret_timer: Option<glib::SourceId>,
    running: bool,
    /// How many saves have ended.
    ended: u64,
    carets: usize,
    /// The file changed while a save ran.
    look_again: bool,
    /// Who waits for everything to be saved.
    leavers: Vec<Leaver>,
}

pub struct Page {
    cx: AreaCx,
    view: Editor,
    pickers: Rc<picker::Pickers>,
    find: Rc<find::Find>,
    selection: Rc<dyn SelectionSource>,
    open: Option<Open>,
    /// The page being read, and the number of that question.
    loading: Option<Key>,
    turn: u64,
    kept: Vec<(Key, Rc<Doc>)>,
    carets: HashMap<Key, CursorPosition>,
    saving: Saving,
    asking: bool,
    /// The question about an outside change was put off: nothing is saved by
    /// itself, and `undecided` offers to answer it.
    later: bool,
    undecided: adw::Banner,
    objects: Option<(String, Vec<VaultObject>)>,
    asked: u64,
    looked_for: HashSet<String>,
    looking: bool,
    heading_waits: bool,
    /// The heading jumped to counts as the one at the top until the person
    /// scrolls: with this offset.
    held: Option<(usize, f64)>,
    storing: usize,
    _news: Subscription,
}

pub enum Msg {
    App(AppMsg),
    State(Change),
    FileChanged(Key),
    Loaded(u64, Key, ServiceResult<(String, Option<CursorPosition>)>),
    Objects(u64, String, ServiceResult<Vec<VaultObject>>),
    View(Event),
    SaveNow,
    Saved(Job, ServiceResult<Outcome>),
    KeepCaret,
    CaretKept,
    /// What the file holds now; `force`: take it without asking. The number is
    /// how many saves had ended when it was read.
    Disk(Key, bool, u64, ServiceResult<String>),
    Conflict(Key, Choice),
    AskAgain,
    Compare(Key, ServiceResult<String>),
    /// The person chose the text of the file over the draft.
    Load(Key, ServiceResult<String>),
    Leave(Leaver),
    Settled(u64),
    ReadLists,
    TellHeading,
    Store(Vec<Item>, Option<usize>),
    Stored(Key, Rc<Doc>, [gtk::TextMark; 2], String, Vec<attach::Stored>),
}

impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("editor message")
    }
}

impl Component for Page {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> Self::Root {
        gtk::Box::builder()
            .name("area-editor-editor")
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .vexpand(true)
            .build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let input = sender.input_sender().clone();
        // Messages wait, so nothing changes the text from within itself.
        let view = Editor::new(move |event| input.emit(Msg::View(event)));
        let pickers = picker::Pickers::new(&view);
        let weak = Rc::downgrade(&pickers);
        view.on_key(move |key, state| weak.upgrade().is_some_and(|p| p.key(key, state)));
        let find = find::Find::new(&cx, &view);
        let undecided = adw::Banner::builder()
            .name("external-change-banner")
            .title("This page also changed on disk. Your draft is not saved.")
            .use_markup(false)
            .button_label("_Choose…")
            .build();
        let input = sender.input_sender().clone();
        undecided.connect_button_clicked(move |_| input.emit(Msg::AskAgain));
        root.append(&undecided);
        root.append(&tools::toolbar(&view));
        root.append(find.widget());
        root.append(view.widget());

        let input = sender.input_sender().clone();
        attach::accept_drops(&view, move |items, at| input.emit(Msg::Store(items, Some(at))));

        let input = sender.input_sender().clone();
        let news = cx.events.subscribe(move |news| match news {
            News::State(change) => input.emit(Msg::State(*change)),
            News::Service(AppEvent::ObjectFileChanged { vault, uuid }) => {
                input.emit(Msg::FileChanged((vault.clone(), uuid.clone())));
            }
            News::Service(AppEvent::FromDaemon(cerbo_core::rpc::Event::TemporaryChanged { vault, object, .. })) => {
                input.emit(Msg::FileChanged((vault.clone(), object.clone())));
            }
            _ => {}
        });
        let input = sender.input_sender().clone();
        cx.leave.add("save the page", move |_| {
            let (tx, rx) = oneshot::channel();
            input.emit(Msg::Leave(tx));
            async move { rx.await.unwrap_or(Ok(())) }
        });
        let selection = Rc::new(EditorSelection { cx: cx.clone(), view: view.clone() });
        view.set_editable(false);
        let mut model = Page {
            cx,
            view,
            pickers,
            find,
            selection,
            open: None,
            loading: None,
            turn: 0,
            kept: Vec::new(),
            carets: HashMap::new(),
            saving: Saving::default(),
            asking: false,
            later: false,
            undecided,
            objects: None,
            asked: 0,
            looked_for: HashSet::new(),
            looking: false,
            heading_waits: false,
            held: None,
            storing: 0,
            _news: news,
        };
        model.follow_state(&sender);
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::App(msg) => self.asked_for(msg, &sender),
            Msg::State(change) => self.state_changed(change, &sender),
            Msg::FileChanged(key) => {
                if self.is_open(&key) && !self.asking {
                    if self.saving.running {
                        self.saving.look_again = true;
                    } else {
                        self.stop_timer();
                        self.read_disk(false, &sender);
                    }
                }
            }
            Msg::Loaded(turn, key, answer) if turn == self.turn => self.loaded(key, answer, &sender),
            Msg::Loaded(..) => {}
            Msg::Objects(number, vault, answer) => {
                if number == self.asked {
                    match answer {
                        Ok(objects) => self.objects = Some((vault, objects)),
                        Err(e) => self.cx.failed("read the vault's objects", &e),
                    }
                    self.set_context();
                }
            }
            Msg::View(event) => self.heard(event, &sender),
            Msg::SaveNow => {
                self.saving.timer = None;
                self.save(false, &sender);
            }
            Msg::Saved(job, answer) => self.saved(job, answer, &sender),
            Msg::KeepCaret => {
                self.saving.caret_timer = None;
                self.keep_caret(&sender);
            }
            Msg::CaretKept => {
                self.saving.carets -= 1;
                self.settle();
            }
            // A save went by meanwhile: what was read may be older than it.
            Msg::Disk(key, force, ended, _) if ended != self.saving.ended && self.is_open(&key) => {
                self.read_disk(force, &sender)
            }
            Msg::Disk(key, force, _, answer) => self.disk_is(key, force, answer, &sender),
            Msg::Conflict(key, choice) => self.decided(key, choice, &sender),
            Msg::AskAgain => {
                if self.later && !self.asking && !self.saving.running {
                    self.ask_which(&sender);
                }
            }
            Msg::Compare(key, answer) => match answer {
                Ok(disk) if self.is_open(&key) => {
                    let input = sender.input_sender().clone();
                    conflict::compare(&self.cx, self.text(), disk, move |c| input.emit(Msg::Conflict(key.clone(), c)));
                }
                Ok(_) => self.asking = false,
                Err(e) => {
                    self.asking = false;
                    self.cx.failed("read the changed page", &e);
                    self.ask_which(&sender);
                }
            },
            Msg::Load(key, answer) => match answer {
                Ok(disk) if self.is_open(&key) => {
                    self.replace(disk.into());
                    self.settle();
                }
                Ok(_) => {}
                Err(e) => {
                    self.cx.failed("read the changed page", &e);
                    self.put_off(self.is_open(&key));
                }
            },
            Msg::Leave(leaver) => {
                self.stop_timer();
                self.keep_caret(&sender);
                if self.asking {
                    let _ = leaver.send(Err(String::new()));
                    return;
                }
                self.saving.leavers.push(leaver);
                if !self.saving.running {
                    self.save(false, &sender);
                }
                self.settle();
            }
            Msg::Settled(turn) => {
                if turn == self.turn
                    && let Some(open) = &mut self.open
                {
                    open.settled = true;
                    self.tell_heading();
                }
            }
            Msg::ReadLists => {
                self.looking = false;
                self.cx.send(AppMsg::ReloadLists);
            }
            Msg::TellHeading => {
                self.heading_waits = false;
                self.tell_heading();
            }
            Msg::Store(items, at) => self.store(items, at, &sender),
            Msg::Stored(key, doc, place, replaced, stored) => {
                self.link_stored(key, doc, place, &replaced, stored, &sender)
            }
        }
    }
}

impl Page {
    pub fn editor(&self) -> Editor {
        self.view.clone()
    }
}

// ── What is open ────────────────────────────────────────────────────────────

impl Page {
    fn is_open(&self, key: &Key) -> bool {
        self.open.as_ref().is_some_and(|o| o.key == *key)
    }

    /// The open page's text as the person sees it.
    fn text(&self) -> Rc<str> {
        match &self.open {
            Some(Open { doc: Some(doc), .. }) => doc.text(),
            Some(open) => open.saved.clone(),
            None => "".into(),
        }
    }

    fn unsaved(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.doc.as_ref().is_some_and(|d| d.exact && *d.text() != *o.saved))
    }

    fn state_changed(&mut self, change: Change, sender: &ComponentSender<Self>) {
        match change {
            Change::Vault => {
                self.objects = None;
                self.read_objects(sender);
                self.follow_state(sender);
            }
            Change::Lists => {
                self.view.times().lists += 1;
                self.read_objects(sender);
                if let Some(open) = &mut self.open
                    && let Some(title) = self.cx.state.read().title(&open.key.1)
                {
                    open.title = title.to_owned();
                }
            }
            Change::Main => self.follow_state(sender),
            Change::Mode => {
                if self.cx.state.read().mode == Mode::Preview {
                    self.pickers.close();
                    self.find.close();
                    self.keep_caret(sender);
                    // The caret is put back when the page is edited again.
                    if let Some(open) = &mut self.open {
                        open.settled = false;
                    }
                }
                self.enter(sender);
            }
            Change::Theme => self.view.recolour(),
            Change::Zoom => self.view.resize(),
            _ => {}
        }
    }

    /// Read the page that the app shows now, unless it is the open one.
    fn follow_state(&mut self, sender: &ComponentSender<Self>) {
        let wanted: Option<Key> = {
            let s = self.cx.state.read();
            s.vault.clone().zip(s.page().map(str::to_owned))
        };
        let now = self.loading.as_ref().or(self.open.as_ref().map(|o| &o.key));
        if wanted.as_ref() == now {
            return self.enter(sender);
        }
        self.pickers.close();
        self.find.close();
        self.put_away(sender);
        self.turn += 1;
        self.held = None;
        self.looked_for.clear();
        self.view.set_editable(false);
        self.loading = wanted.clone();
        let Some((vault, uuid)) = wanted else {
            self.publish("".into(), false);
            return;
        };
        let (turn, key, input) = (self.turn, (vault.clone(), uuid.clone()), sender.input_sender().clone());
        self.cx.ask(
            move |s| s.page_read(&vault, &uuid).map(|text| (text, s.cursor_load(&vault, &uuid).unwrap_or_default())),
            move |answer| input.emit(Msg::Loaded(turn, key, answer)),
        );
    }

    /// Another page takes the place of the open one. The leave hook has saved
    /// it, unless it went away without asking: then save what can be saved.
    fn put_away(&mut self, sender: &ComponentSender<Self>) {
        self.stop_timer();
        self.keep_caret(sender);
        if self.unsaved() && !self.saving.running {
            self.save(false, sender);
        }
        self.put_off(false);
        let Some(open) = self.open.take() else { return };
        let Some(doc) = open.doc.filter(|d| d.exact) else { return };
        self.kept.retain(|(key, _)| *key != open.key);
        self.kept.insert(0, (open.key, doc));
        self.kept.truncate(KEPT);
    }

    fn loaded(
        &mut self,
        key: Key,
        answer: ServiceResult<(String, Option<CursorPosition>)>,
        sender: &ComponentSender<Self>,
    ) {
        self.loading = None;
        let (text, caret) = match answer {
            Ok(read) => read,
            Err(e) => {
                self.cx.failed("read the page", &e);
                self.view.show(&self.view.make(""));
                self.view.set_editable(false);
                return self.publish("".into(), false);
            }
        };
        // Its undo history is worth keeping only for the same text.
        let doc = self.kept.iter().find(|(k, d)| *k == key && *d.text() == *text).map(|(_, d)| d.clone());
        self.kept.retain(|(k, _)| *k != key);
        let title = self.cx.state.read().title(&key.1).unwrap_or_default().to_owned();
        let stored_caret = self.carets.get(&key).copied().or(caret);
        let text: Rc<str> = text.into();
        if let Some(doc) = &doc {
            self.view.show(doc);
        }
        self.open = Some(Open {
            key,
            saved: text.clone(),
            doc,
            title,
            stored_caret,
            settled: false,
            title_picked: false,
            attached: false,
        });
        self.set_context();
        self.publish(text, false);
        self.enter(sender);
    }

    fn publish(&self, text: Rc<str>, unsaved: bool) {
        self.cx.state.update(Change::Text, |s| s.text = text);
        self.publish_unsaved(unsaved);
    }

    fn publish_unsaved(&self, unsaved: bool) {
        if self.cx.state.read().unsaved != unsaved {
            self.cx.state.update(Change::Unsaved, |s| s.unsaved = unsaved);
        }
    }

    /// The open page's buffer, made and shown if it was only read so far.
    fn doc(&mut self) -> Option<Rc<Doc>> {
        let open = self.open.as_mut()?;
        if let Some(doc) = &open.doc {
            return Some(doc.clone());
        }
        let doc = self.view.make(&open.saved);
        open.doc = Some(doc.clone());
        self.view.show(&doc);
        self.view.place(open.stored_caret.as_ref());
        if !doc.exact {
            self.cx.toast("This page holds signs that cannot be edited here. It is shown, but not changed.");
        }
        Some(doc)
    }

    /// Put the caret where it was, when write mode shows the page.
    fn enter(&mut self, sender: &ComponentSender<Self>) {
        let (writes, edit_title) = {
            let s = self.cx.state.read();
            (s.main_view() == MainView::Editor, s.shown.as_ref().is_some_and(|s| s.edit_title))
        };
        if !writes || self.open.as_ref().is_none_or(|o| o.settled) || self.loading.is_some() {
            return;
        }
        let Some(doc) = self.doc() else { return };
        self.view.set_editable(true);
        self.focus();
        let Some(open) = &mut self.open else { return };
        if edit_title
            && !std::mem::replace(&mut open.title_picked, true)
            && let Some(title) = title_range(&doc.text())
        {
            open.settled = true;
            self.view.select(title);
            return;
        }
        let (turn, input) = (self.turn, sender.input_sender().clone());
        let caret = open.stored_caret;
        self.view.restore(caret.as_ref(), move || input.emit(Msg::Settled(turn)));
    }

    /// Focus the text as soon as it is on screen and no dialog is over it.
    fn focus(&self) {
        let (text, cx, begun) = (self.view.text_view().clone(), self.cx.clone(), Instant::now());
        let ready = move |text: &gtk::TextView| text.is_mapped() && !cx.dialogs.is_open();
        if ready(&text) {
            text.grab_focus();
            return;
        }
        text.add_tick_callback(move |text, _| {
            if ready(text) {
                text.grab_focus();
                return glib::ControlFlow::Break;
            }
            if begun.elapsed() < Duration::from_secs(3) {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
    }

    /// Remember where the caret is, once the person had a hand in it.
    fn keep_caret(&mut self, sender: &ComponentSender<Self>) {
        if let Some(timer) = self.saving.caret_timer.take() {
            timer.remove();
        }
        let Some(open) = self.open.as_mut().filter(|o| o.settled && o.doc.is_some()) else { return };
        let caret = self.view.position();
        if open.stored_caret == Some(caret) {
            return;
        }
        open.stored_caret = Some(caret);
        self.carets.insert(open.key.clone(), caret);
        self.saving.carets += 1;
        let ((vault, uuid), input) = (open.key.clone(), sender.input_sender().clone());
        self.cx.write(
            move |s| s.cursor_save(&vault, &uuid, caret.line, caret.column, Some(caret.scroll_top)),
            move |answer| {
                if let Err(e) = answer {
                    eprintln!("Error: could not store the caret: {e}");
                }
                input.emit(Msg::CaretKept);
            },
        );
    }
}

// ── What the vault knows ────────────────────────────────────────────────────

impl Page {
    fn read_objects(&mut self, sender: &ComponentSender<Self>) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        self.asked += 1;
        let (number, id, input) = (self.asked, vault.clone(), sender.input_sender().clone());
        self.cx.ask(move |s| s.vault_objects(&id), move |r| input.emit(Msg::Objects(number, vault, r)));
    }

    fn set_context(&self) {
        let s = self.cx.state.read();
        let Some((_, objects)) = self.objects.as_ref().filter(|(v, _)| Some(v) == s.vault.as_ref()) else { return };
        let mut context = Context::new(s.vault.as_deref().unwrap_or_default(), objects);
        context.prefixes = s.lists_loaded.then(|| s.prefixes.clone());
        context.assets = self.open.as_ref().zip(s.vault()).map(|(open, vault)| {
            let folder = naming::title_slug(s.title(&open.key.1).unwrap_or_default());
            vault.path.join(folder).join("assets")
        });
        let known = s.lists_loaded.then(|| {
            let objects = s.objects.iter().chain(&s.temporary).map(|o| o.uuid.clone());
            Rc::new(objects.chain(s.views.iter().map(|v| v.uuid.clone())).collect::<HashSet<_>>())
        });
        let targets = s.objects.iter().chain(&s.temporary).map(|o| Target {
            uuid: o.uuid.clone(),
            title: o.title.clone(),
            kind: o.object_type.label().to_owned(),
            path: o.virtual_path.clone().unwrap_or_default(),
        });
        self.pickers.set_links(LinkIndex::new(targets));
        self.pickers.set_prefixes(s.prefixes.clone());
        drop(s);
        self.view.set_context(Rc::new(context), known);
    }
}

// ── What the person does ────────────────────────────────────────────────────

impl Page {
    fn heard(&mut self, event: Event, sender: &ComponentSender<Self>) {
        match event {
            Event::Text { typed } => {
                if self.open.as_ref().is_none_or(|o| o.doc.is_none()) {
                    return;
                }
                self.pickers.text_changed(typed);
                self.find.text_changed();
                self.text_changed(sender);
            }
            Event::Caret => {
                self.pickers.caret_moved();
                self.cx.selections.touched(&self.selection);
            }
            Event::Link(target) => self.follow(target, sender),
            Event::Enlarge(what) => self.enlarge(what),
            Event::UnknownObject(uuid) => {
                if self.looked_for.insert(uuid) && !std::mem::replace(&mut self.looking, true) {
                    let input = sender.input_sender().clone();
                    glib::timeout_add_local_once(TOGETHER, move || input.emit(Msg::ReadLists));
                }
            }
            Event::Paste => self.paste(sender),
            Event::Leave => self.cx.send(AppMsg::SetMode(Mode::Preview)),
            Event::Focus(has) => {
                if !has {
                    self.pickers.focus_left();
                }
            }
            Event::Scrolled => {
                if !std::mem::replace(&mut self.heading_waits, true) {
                    let input = sender.input_sender().clone();
                    glib::timeout_add_local_once(HEADING_EVERY, move || input.emit(Msg::TellHeading));
                }
            }
        }
    }

    fn text_changed(&mut self, sender: &ComponentSender<Self>) {
        let unsaved = self.unsaved();
        self.publish(self.text(), unsaved);
        self.stop_timer();
        let input = sender.input_sender().clone();
        if self.later && !unsaved {
            // The draft is gone, so there is nothing left to choose.
            self.put_off(false);
            self.read_disk(false, sender);
        }
        if unsaved && !self.asking && !self.later {
            self.saving.timer = Some(glib::timeout_add_local_once(SAVE_AFTER, move || input.emit(Msg::SaveNow)));
        }
        if let Some(timer) = self.saving.caret_timer.take() {
            timer.remove();
        }
        let input = sender.input_sender().clone();
        self.saving.caret_timer = Some(glib::timeout_add_local_once(CARET_AFTER, move || input.emit(Msg::KeepCaret)));
    }

    fn asked_for(&mut self, msg: AppMsg, sender: &ComponentSender<Self>) {
        match msg {
            AppMsg::FocusEditor => {
                self.view.show_caret();
                self.focus();
            }
            AppMsg::EditorHeading { index } => {
                let outline = cerbo_ui_markdown::outline(&self.text());
                if let Some(at) = outline.get(index).map(|h| h.range.start) {
                    self.jump(index, at);
                }
            }
            AppMsg::ReloadPage { uuid } => {
                if self.open.as_ref().is_some_and(|o| o.key.1 == uuid) {
                    self.stop_timer();
                    self.read_disk(true, sender);
                }
            }
            AppMsg::ReplaceText { uuid, start, end, expected, text } => {
                if self.open.as_ref().is_none_or(|o| o.key.1 != uuid)
                    || self.text().get(start..end) != Some(expected.as_str())
                {
                    return;
                }
                let Some(doc) = self.doc().filter(|d| d.exact) else { return };
                let shift = |at: usize| match at {
                    at if at <= start => at,
                    at if at >= end => at + text.len() - (end - start),
                    _ => start + text.len(),
                };
                let sel = doc.selection();
                let select = shift(sel.start)..shift(sel.end);
                self.view.apply(&Edit { changes: vec![(start..end, text.clone())], select });
                self.text_changed(sender);
                self.stop_timer();
                self.save(false, sender);
            }
            AppMsg::AttachFiles { files } => self.store(files.into_iter().map(Item::File).collect(), None, sender),
            AppMsg::InsertAttachment { uuid, title } => {
                let Some(doc) = self.doc().filter(|d| d.exact) else { return };
                let at = doc.selection();
                let link = naming::reference(&title, &uuid);
                let caret = at.start + link.len();
                self.view.apply(&Edit::one(at, link, caret));
            }
            _ => {}
        }
    }

    fn jump(&mut self, index: usize, at: usize) {
        if self.doc().is_none() {
            return;
        }
        self.view.jump(at);
        self.view.text_view().grab_focus();
        self.held = Some((index, f64::NAN));
        self.cx.state.update(Change::Heading, |s| s.heading = Some(index));
    }

    fn follow(&mut self, target: LinkTarget, sender: &ComponentSender<Self>) {
        match target {
            LinkTarget::Object { uuid, .. } => {
                let known = {
                    let s = self.cx.state.read();
                    s.object(&uuid).is_some() || s.views.iter().any(|v| v.uuid == uuid)
                };
                if known {
                    self.stop_timer();
                    self.save(false, sender);
                    self.cx.send(AppMsg::open(uuid));
                }
            }
            LinkTarget::Foreign { .. } => self.cx.toast("Links to other vaults cannot be opened yet."),
            LinkTarget::Web(url) => self.cx.send(AppMsg::OpenHref(url)),
            LinkTarget::Heading(slug) => {
                let text = self.text();
                let parsed = cerbo_ui_markdown::parse(&text, true);
                let Some(at) = parsed.headings.iter().find(|h| h.slug == slug).map(|h| h.range.start) else { return };
                if let Some(index) = listed(&parsed.headings).position(|h| h.range.start == at) {
                    self.jump(index, at);
                } else {
                    self.view.jump(at);
                }
            }
            LinkTarget::Dead(_) => {}
        }
    }

    fn enlarge(&self, what: Enlarge) {
        if let Enlarge::Image { source: ImageSource::File(file), alt } = what {
            self.cx.send(AppMsg::ZoomPicture { file, title: alt });
        }
    }

    /// Say which heading is at the top.
    fn tell_heading(&mut self) {
        if self.cx.state.read().main_view() != MainView::Editor || self.view.is_restoring() {
            return;
        }
        let Some(doc) = self.open.as_ref().and_then(|o| o.doc.clone()) else { return };
        let offset = self.view.position().scroll_top;
        if let Some((index, at)) = self.held {
            if at.is_nan() {
                // The person may have scrolled on before this first look.
                let start = listed(&doc.live().headings).nth(index).map(|h| h.range.start);
                if start.is_some_and(|start| start >= self.view.top()) {
                    self.held = Some((index, offset));
                    return;
                }
            }
            if (at - offset).abs() < 2.0 {
                return;
            }
            self.held = None;
        }
        let top = self.view.top();
        let now = listed(&doc.live().headings).take_while(|h| h.range.start <= top).count().checked_sub(1);
        if self.cx.state.read().heading != now {
            self.cx.state.update(Change::Heading, |s| s.heading = now);
        }
    }
}

// ── Saving ──────────────────────────────────────────────────────────────────

impl Page {
    fn stop_timer(&mut self) {
        if let Some(timer) = self.saving.timer.take() {
            timer.remove();
        }
    }

    /// Write the text, unless the file holds it already. One save at a time:
    /// what is typed meanwhile goes with the next one. `force` replaces what
    /// another program wrote.
    fn save(&mut self, force: bool, sender: &ComponentSender<Self>) {
        if self.saving.running || self.asking || !(self.unsaved() || force) {
            return;
        }
        let Some(open) = &self.open else { return };
        let Some(doc) = open.doc.as_ref().filter(|d| d.exact) else { return };
        let title = save::heading(&doc.text(), &doc.live().headings).filter(|t| *t != open.title);
        let job = Job {
            vault: open.key.0.clone(),
            uuid: open.key.1.clone(),
            text: doc.text().to_string(),
            base: (!force).then(|| open.saved.to_string()),
            title,
        };
        self.saving.running = true;
        let input = sender.input_sender().clone();
        let work = job.clone();
        self.cx.write(move |s| save::run(s, &work), move |answer| input.emit(Msg::Saved(job, answer)));
    }

    fn saved(&mut self, job: Job, answer: ServiceResult<Outcome>, sender: &ComponentSender<Self>) {
        self.saving.running = false;
        self.saving.ended += 1;
        let look_again = std::mem::take(&mut self.saving.look_again);
        let key = (job.vault, job.uuid);
        if !self.is_open(&key) {
            // It was closed before its text could be written.
            match answer {
                Ok(Outcome::Stored { .. }) => {}
                Ok(Outcome::Changed { .. }) => self.not_saved("another program changed it"),
                Err(e) if self.cx.state.read().object(&key.1).is_some() => self.not_saved(&e.message),
                Err(_) => {}
            }
            if self.unsaved() {
                self.save(false, sender);
            }
            return self.settle();
        }
        match answer {
            Ok(Outcome::Stored { text, renamed, trouble }) => {
                if let Some(why) = trouble {
                    self.cx.toast(format!("The page is saved, but could not be renamed: {why}"));
                }
                let text: Rc<str> = text.into();
                let as_sent = *self.text() == *job.text;
                if let Some(open) = &mut self.open {
                    open.saved = text.clone();
                    if let Some(title) = job.title.filter(|_| renamed) {
                        open.title = title;
                    }
                    if std::mem::take(&mut open.attached) {
                        self.cx.send(AppMsg::RefreshAttachments);
                    }
                    // Links into the own vault were made local.
                    if as_sent
                        && *text != *job.text
                        && let Some(doc) = &open.doc
                    {
                        self.view.replace_outside(doc, &text);
                        self.view.refresh();
                    }
                }
                self.put_off(false);
                if renamed {
                    self.cx.send(AppMsg::ReloadLists);
                }
                self.publish_unsaved(self.unsaved());
                if look_again {
                    self.read_disk(false, sender);
                } else if !self.saving.leavers.is_empty() || self.saving.timer.is_none() {
                    // What changed meanwhile asked for a save that could not
                    // begin: nobody else would ask again.
                    self.save(false, sender);
                }
                self.settle();
            }
            Ok(Outcome::Changed { disk }) => self.compare_with(disk, sender),
            Err(e) => {
                let gone = self.cx.state.read().object(&key.1).is_none();
                if gone {
                    // Deleted: nothing is written back, and nobody has to wait.
                    self.leave_all(Ok(()));
                } else if self.saving.leavers.is_empty() {
                    self.not_saved(&e.message);
                } else {
                    self.leave_all(Err(e.message));
                }
            }
        }
    }

    fn not_saved(&self, why: &str) {
        self.cx.toast(Toast::new(format!("Could not save the page: {why}")).stays());
    }

    fn leave_all(&mut self, answer: Result<(), String>) {
        for leaver in self.saving.leavers.drain(..) {
            let _ = leaver.send(answer.clone());
        }
    }

    /// Let those go who wait for the page to be saved, when it is.
    fn settle(&mut self) {
        if !self.saving.running && self.saving.carets == 0 && !self.unsaved() {
            self.leave_all(Ok(()));
        }
    }
}

// ── Changes from outside ────────────────────────────────────────────────────

impl Page {
    fn read_disk(&self, force: bool, sender: &ComponentSender<Self>) {
        let Some(key) = self.open.as_ref().map(|o| o.key.clone()) else { return };
        let ((vault, uuid), input) = (key.clone(), sender.input_sender().clone());
        let ended = self.saving.ended;
        self.cx
            .ask(move |s| s.page_read(&vault, &uuid), move |answer| input.emit(Msg::Disk(key, force, ended, answer)));
    }

    fn disk_is(&mut self, key: Key, force: bool, answer: ServiceResult<String>, sender: &ComponentSender<Self>) {
        if !self.is_open(&key) || self.asking {
            return;
        }
        if self.saving.running {
            // The save compares with the file itself.
            self.saving.look_again = true;
            return;
        }
        let Ok(disk) = answer else {
            // Deleted or being replaced: a later event says so.
            self.text_changed(sender);
            return;
        };
        if force {
            self.put_off(false);
            self.take(disk)
        } else if self.later && self.unsaved() && *self.text() != *disk && !self.was_saved(&disk) {
            // The person knows, and the banner still offers the question.
        } else {
            self.compare_with(disk, sender)
        }
        self.settle();
    }

    /// Whether the file held this text when it was read or written last.
    fn was_saved(&self, disk: &str) -> bool {
        self.open.as_ref().is_some_and(|o| *o.saved == *disk)
    }

    fn put_off(&mut self, later: bool) {
        self.later = later;
        self.undecided.set_revealed(later);
    }

    /// Take the text of the file for good; Undo does not bring the old one back.
    fn replace(&mut self, disk: Rc<str>) {
        let Some(open) = &mut self.open else { return };
        open.saved = disk.clone();
        if let Some(doc) = &open.doc {
            self.view.replace_outside(doc, &disk);
            self.view.refresh();
        }
        self.put_off(false);
        self.publish(disk, false);
    }

    /// Take the text of the file because the person asked for it. Edits that
    /// were not saved come back with Undo.
    fn take(&mut self, disk: String) {
        let unsaved = self.unsaved();
        let Some(Open { doc: Some(doc), saved, .. }) = self.open.as_mut().filter(|_| unsaved) else {
            return self.replace(disk.into());
        };
        *saved = disk.into();
        if let Some((range, new)) = crate::text::edit::middle(&doc.text(), saved) {
            let caret = range.start;
            self.view.apply(&Edit::one(range, new, caret));
        }
        self.publish(self.text(), false);
    }

    fn compare_with(&mut self, disk: String, sender: &ComponentSender<Self>) {
        let same_as_before = self.was_saved(&disk);
        let Some(open) = &self.open else { return };
        let uuid = open.key.1.clone();
        let text = self.text();
        match on_page_changed(Some(&uuid), &uuid, &text, &disk, self.unsaved()) {
            PageChange::Ignore => {
                if let Some(open) = &mut self.open {
                    open.saved = disk.into();
                }
                self.put_off(false);
                self.publish_unsaved(false);
                self.settle();
            }
            // No news: go on with the save that waited.
            PageChange::Ask if same_as_before => {
                self.put_off(false);
                self.text_changed(sender);
                if !self.saving.leavers.is_empty() {
                    self.stop_timer();
                    self.save(false, sender);
                }
            }
            PageChange::Ask => {
                self.leave_all(Err(String::new()));
                self.ask_which(sender);
            }
            PageChange::Reload => self.replace(disk.into()),
        }
    }

    fn ask_which(&mut self, sender: &ComponentSender<Self>) {
        let Some(key) = self.open.as_ref().map(|o| o.key.clone()) else { return };
        self.stop_timer();
        self.pickers.close();
        self.asking = true;
        let input = sender.input_sender().clone();
        conflict::ask(&self.cx, move |choice| input.emit(Msg::Conflict(key.clone(), choice)));
    }

    fn decided(&mut self, key: Key, choice: Choice, sender: &ComponentSender<Self>) {
        if choice == Choice::Diff && self.is_open(&key) {
            let ((vault, uuid), input) = (key.clone(), sender.input_sender().clone());
            let done = move |answer| input.emit(Msg::Compare(key, answer));
            return self.cx.ask(move |s| s.page_read(&vault, &uuid), done);
        }
        self.asking = false;
        if !self.is_open(&key) {
            return;
        }
        match choice {
            Choice::Later => self.put_off(true),
            Choice::Overwrite => {
                self.put_off(false);
                self.save(true, sender);
            }
            _ => {
                let ((vault, uuid), input) = (key.clone(), sender.input_sender().clone());
                self.cx.ask(move |s| s.page_read(&vault, &uuid), move |answer| input.emit(Msg::Load(key, answer)));
            }
        }
        self.focus();
    }
}

// ── Files ───────────────────────────────────────────────────────────────────

impl Page {
    fn paste(&self, sender: &ComponentSender<Self>) {
        let (view, input) = (self.view.clone(), sender.input_sender().clone());
        let clipboard = self.view.text_view().clipboard();
        let cx = self.cx.clone();
        glib::spawn_future_local(async move {
            match cerbo_ui::clipboard::pasted(&clipboard).await {
                Ok(cerbo_ui::clipboard::Pasted::Files(files)) => {
                    input.emit(Msg::Store(files.into_iter().map(Item::File).collect(), None));
                }
                Ok(cerbo_ui::clipboard::Pasted::Picture(bytes)) => {
                    let Ok(now) = glib::DateTime::now_local() else { return };
                    let name = naming::fragment_name("image/png", "pasted", &now);
                    input.emit(Msg::Store(vec![Item::Bytes { name, bytes }], None));
                }
                Ok(cerbo_ui::clipboard::Pasted::Nothing) => view.paste_text(),
                Err(e) => cx.toast(format!("Could not paste: {e}")),
            }
        });
    }

    /// Store files, then link them at `at` or in place of the selection.
    fn store(&mut self, items: Vec<Item>, at: Option<usize>, sender: &ComponentSender<Self>) {
        let Some(doc) = self.doc().filter(|d| d.exact && !items.is_empty()) else { return };
        let Some(key) = self.open.as_ref().map(|o| o.key.clone()) else { return };
        let range = at.map_or_else(|| doc.selection(), |at| at..at);
        let replaced = doc.text()[range.clone()].to_owned();
        let mark = |at| doc.buffer.create_mark(None, &doc.iter_at(at), true);
        let place = [mark(range.start), mark(range.end)];
        self.storing += 1;
        let (cx, input) = (self.cx.clone(), sender.input_sender().clone());
        let notice = {
            let (cx, name) = (cx.clone(), items[0].name());
            let more = if items.len() > 1 { format!(" and {} more", items.len() - 1) } else { String::new() };
            glib::timeout_add_local_once(LONG, move || {
                cx.notices.show(Notice::new("editor-storing", "Storing Files").line(format!("{name}{more}")).busy());
            })
        };
        relm4::spawn_local(async move {
            let stored = attach::store(&cx, &key.0, &key.1, items).await;
            if glib::MainContext::default().find_source_by_id(&notice).is_some() {
                notice.remove();
            }
            input.emit(Msg::Stored(key, doc, place, replaced, stored));
        });
    }

    fn link_stored(
        &mut self,
        key: Key,
        doc: Rc<Doc>,
        [from, to]: [gtk::TextMark; 2],
        replaced: &str,
        stored: Vec<attach::Stored>,
        sender: &ComponentSender<Self>,
    ) {
        self.storing -= 1;
        if self.storing == 0 {
            self.cx.notices.remove("editor-storing");
        }
        let mut links = Vec::new();
        for (name, answer) in stored {
            match answer {
                Ok(uuid) => links.push(naming::reference(&name, &uuid)),
                Err(e) => self.cx.toast(Toast::new(format!("Could not attach {name}: {e}")).stays()),
            }
        }
        let (a, b) = (doc.byte_of(&doc.buffer.iter_at_mark(&from)), doc.byte_of(&doc.buffer.iter_at_mark(&to)));
        doc.buffer.delete_mark(&from);
        doc.buffer.delete_mark(&to);
        if links.is_empty() {
            return;
        }
        self.cx.send(AppMsg::ReloadLists);
        let still =
            self.open.as_ref().is_some_and(|o| o.key == key && o.doc.as_ref().is_some_and(|d| Rc::ptr_eq(d, &doc)));
        if !still {
            return self.cx.toast(naming::too_late(links.len()));
        }
        // What was selected is replaced only if nobody touched it meanwhile.
        let range = if doc.text().get(a..b) == Some(replaced) { a..b } else { doc.caret()..doc.caret() };
        let text = links.join("\n");
        let caret = range.start + text.len();
        self.view.apply(&Edit::one(range, text, caret));
        if let Some(open) = &mut self.open {
            open.attached = true;
        }
        self.text_changed(sender);
    }
}

/// What the agent quotes.
struct EditorSelection {
    cx: AreaCx,
    view: Editor,
}

impl SelectionSource for EditorSelection {
    fn selection(&self) -> Option<TextSelection> {
        let s = self.cx.state.read();
        if s.main_view() != MainView::Editor {
            return None;
        }
        let uuid = s.page()?.to_owned();
        let title = s.title(&uuid).unwrap_or_default().to_owned();
        drop(s);
        let doc = self.view.doc();
        let range = doc.selection();
        let text = doc.text()[range.clone()].to_owned();
        if text.trim().is_empty() {
            return None;
        }
        Some(TextSelection {
            text,
            source: TextSource::Object { uuid, title },
            area: self.view.rect_of(range.start).union(&self.view.rect_of(range.end)),
            anchor: self.view.text_view().clone().upcast(),
        })
    }

    fn clear_selection(&self) {
        let doc = self.view.doc();
        doc.buffer.place_cursor(&doc.caret_iter());
    }
}

/// For the test probes.
pub struct Probe(pub Editor);

impl Probe {
    pub fn answer(&self, args: &serde_json::Value) -> serde_json::Value {
        let doc = self.0.doc();
        let at = args.get("at").and_then(serde_json::Value::as_u64).map(|n| n as usize);
        let rect = self.0.rect_of(at.unwrap_or_else(|| doc.caret()));
        let mut times = self.0.times();
        let answer = serde_json::json!({
            "caret": doc.caret(),
            "selection": [doc.selection().start, doc.selection().end],
            "shown": self.0.shown_text(),
            "looks": self.0.looks_at(at.unwrap_or_else(|| doc.caret())),
            "rect": [rect.x(), rect.y(), rect.width(), rect.height()],
            "scroll": self.0.position().scroll_top,
            "restoring": self.0.is_restoring(),
            "pastes_files": cerbo_ui::clipboard::may_hold(&self.0.text_view().clipboard()),
            "keys_us": times.keys,
            "refresh_us": times.refresh,
            "lists": times.lists,
        });
        if args.get("reset").is_some() {
            times.keys.clear();
            times.refresh.clear();
        }
        answer
    }
}
