//! Where a message is written: the field, what goes with it as chips above it,
//! and the messages that wait for the agent.

use super::feed::{Links, translate};
use super::field::Field;
use super::message::{markup, message_label};
use super::{clear, column, line, row, say, text};
use crate::logic::attachments::{self, Attachment, Read, size_text};
use crate::logic::compose::{self, Mention, Trigger};
use crate::logic::queue::{self, Draft, Waiting};
use crate::logic::sentence;
use crate::store::Data;
use cerbo_core::rpc::PageRef;
use cerbo_services::Services;
use cerbo_ui::clipboard::{Pasted, pasted};
use cerbo_ui::icons;
use cerbo_ui::pick::{Pick, What};
use cerbo_ui::widgets::{Choice, ChoiceList, icon_button};
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// Of the list of pages, where the field is not narrower.
const LIST_WIDTH: i32 = 280;

struct Inner {
    root: gtk::Box,
    links: Links,
    field: Field,
    queue: gtk::Box,
    chips: adw::WrapBox,
    files_row: adw::WrapBox,
    problem: gtk::Label,
    cancel: gtk::Button,
    send: gtk::Button,
    popover: gtk::Popover,
    list: ChoiceList,

    context: RefCell<Vec<PageRef>>,
    files: RefCell<Vec<Attachment>>,
    waiting: RefCell<Vec<Waiting>>,
    trigger: RefCell<Option<Trigger>>,
    /// Esc closed the list of this `@`; it stays closed until something is typed.
    closed: Cell<Option<usize>>,
    sending: Cell<bool>,
    /// The agent works, or is not there yet.
    working: Cell<bool>,
    creating: Cell<bool>,
}

#[derive(Clone)]
pub struct Composer(Rc<Inner>);

/// A chip: what it is, and a button that takes it away.
fn chip(name: &str, remove: &str, tooltip: &str, on_remove: impl Fn() + 'static) -> (gtk::Box, gtk::Box) {
    let chip = row(name, 6);
    chip.add_css_class("agent-chip");
    let content = row("agent-chip-content", 6);
    chip.append(&content);
    let button = icon_button(remove, icons::CLOSE, tooltip);
    button.add_css_class("circular");
    button.add_css_class("agent-small");
    button.set_valign(gtk::Align::Center);
    button.connect_clicked(move |_| on_remove());
    chip.append(&button);
    (chip, content)
}

fn short_line(name: &str, content: &str, full: &str, classes: &[&str]) -> gtk::Label {
    let label = line(name, content, classes);
    label.set_max_width_chars(28);
    label.set_tooltip_text(Some(&compose::short(full, 1370)));
    label
}

fn thumb_of(file: &Attachment) -> Option<gtk::Picture> {
    let thumb = file.thumb()?;
    let bytes = glib::Bytes::from(&thumb.pixels);
    let (width, height) = (thumb.width as i32, thumb.height as i32);
    let texture = gdk::MemoryTexture::new(width, height, gdk::MemoryFormat::R8g8b8a8, &bytes, thumb.width as usize * 4);
    let picture = gtk::Picture::builder()
        .name("agent-attachment-thumb")
        .paintable(&texture)
        .content_fit(gtk::ContentFit::Cover)
        .width_request(32)
        .height_request(32)
        .overflow(gtk::Overflow::Hidden)
        .build();
    picture.add_css_class("agent-thumb");
    Some(picture)
}

impl Composer {
    pub fn new(links: &Links) -> Self {
        let root = column("agent-composer", 6);
        root.add_css_class("agent-composer");
        let queue = column("agent-queued", 6);
        queue.update_property(&[gtk::accessible::Property::Label("Messages waiting for the agent")]);
        let wrap = |name: &str, label: &str| {
            let wrap = adw::WrapBox::builder().name(name).child_spacing(6).line_spacing(6).visible(false).build();
            wrap.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(label)]);
            wrap
        };
        let chips = wrap("agent-context", "Context");
        let files_row = wrap("agent-attachments", "Attachments");
        let problem = text("agent-attachment-problem", "", &["error", "caption"]);
        problem.set_accessible_role(gtk::AccessibleRole::Status);
        problem.set_visible(false);

        let list = ChoiceList::new("agent-mentions");
        let popover = gtk::Popover::builder()
            .name("agent-mentions-popover")
            .autohide(false)
            .has_arrow(false)
            .can_focus(false)
            .position(gtk::PositionType::Top)
            .halign(gtk::Align::Start)
            .width_request(LIST_WIDTH)
            .child(list.widget())
            .build();
        popover.add_css_class("menu");

        let frame = row("agent-field", 0);
        frame.add_css_class("agent-field");
        popover.set_parent(&frame);

        let me = Rc::new_cyclic(|weak: &std::rc::Weak<Inner>| {
            let paste = weak.clone();
            let field = Field::new(move |clipboard| {
                if let Some(me) = paste.upgrade() {
                    me.paste(clipboard);
                }
            });
            let attach = icon_button("agent-attach", icons::ATTACHMENT, "Attach Files");
            let on = weak.clone();
            attach.connect_clicked(move |_| {
                if let Some(me) = on.upgrade() {
                    me.pick();
                }
            });
            let cancel = icon_button("agent-cancel", icons::STOP, "Cancel the Agent’s Turn");
            let on = weak.clone();
            cancel.connect_clicked(move |_| {
                if let Some(me) = on.upgrade() {
                    me.stop();
                }
            });
            let send = icon_button("agent-send", icons::SEND, "Send (Enter)");
            send.remove_css_class("flat");
            send.add_css_class("suggested-action");
            let on = weak.clone();
            send.connect_clicked(move |_| {
                if let Some(me) = on.upgrade() {
                    me.send();
                }
            });
            frame.append(field.widget());
            let buttons = row("agent-field-buttons", 6);
            buttons.set_valign(gtk::Align::End);
            for button in [&attach, &cancel, &send] {
                button.set_margin_bottom(3);
                buttons.append(button);
            }
            buttons.set_margin_end(3);
            frame.append(&buttons);
            Inner {
                root,
                links: links.clone(),
                field,
                queue,
                chips,
                files_row,
                problem,
                cancel,
                send,
                popover,
                list,
                context: RefCell::default(),
                files: RefCell::default(),
                waiting: RefCell::default(),
                trigger: RefCell::default(),
                closed: Cell::new(None),
                sending: Cell::new(false),
                working: Cell::new(false),
                creating: Cell::new(false),
            }
        });
        for part in [me.queue.upcast_ref::<gtk::Widget>(), me.chips.upcast_ref(), me.files_row.upcast_ref()] {
            me.root.append(part);
        }
        me.root.append(&me.problem);
        me.root.append(&frame);
        me.connect(&frame);
        me.update_buttons();
        Self(me)
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    pub fn focus(&self) {
        self.0.field.focus();
    }

    /// Add an object or a quote to the message, once, and go on with typing.
    pub fn add(&self, r: PageRef) {
        compose::add(&mut self.0.context.borrow_mut(), r);
        self.0.draw_context();
        self.focus();
    }

    /// Another vault: what was typed stays, what names its objects goes.
    pub fn leave_vault(&self) {
        self.0.context.borrow_mut().clear();
        self.0.field.forget_pages();
        self.0.draw_context();
    }

    /// Files that were dropped.
    pub fn attach(&self, paths: Vec<PathBuf>) {
        self.0.read(move |s, held| attachments::read(s, held, &paths));
    }

    pub fn insert(&self, text: &str) {
        self.0.field.insert(text);
        self.focus();
    }

    pub fn refresh(&self, d: &Data) {
        let me = &self.0;
        me.working.set(d.working());
        me.creating.set(d.creating.is_some());
        if *me.waiting.borrow() != d.waiting() {
            me.waiting.replace(d.waiting().to_vec());
            me.draw_queue();
        }
        me.update_buttons();
    }
}

impl Inner {
    fn connect(self: &Rc<Self>, frame: &gtk::Box) {
        let me = Rc::downgrade(self);
        self.field.buffer().connect_changed(move |_| {
            if let Some(me) = me.upgrade() {
                me.closed.set(None);
                me.update_buttons();
                me.update_trigger();
            }
        });
        let me = Rc::downgrade(self);
        self.field.buffer().connect_cursor_position_notify(move |_| {
            if let Some(me) = me.upgrade() {
                me.update_trigger();
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = Rc::downgrade(self);
        keys.connect_key_pressed(move |keys, key, _, state| {
            let stop = me.upgrade().is_some_and(|me| me.key(keys, key, state));
            if stop { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        self.field.view().add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        let me = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(me) = me.upgrade() {
                me.close_list();
            }
        });
        self.field.view().add_controller(focus.clone());
        for (signal, on) in [("enter", true), ("leave", false)] {
            let frame = frame.clone();
            focus.connect_local(signal, false, move |_| {
                if on {
                    frame.add_css_class("focused")
                } else {
                    frame.remove_css_class("focused")
                }
                None
            });
        }
        let me = Rc::downgrade(self);
        self.list.on_pick(move |choice| {
            let Some(me) = me.upgrade() else { return };
            let trigger = me.trigger.take();
            me.popover.popdown();
            if let Some(trigger) = trigger {
                me.field.choose(&trigger, Mention { title: choice.label.clone(), uuid: choice.id.clone() });
                me.field.focus();
            }
        });
    }

    /// `true`: the key did its work here.
    fn key(self: &Rc<Self>, keys: &gtk::EventControllerKey, key: gdk::Key, state: gdk::ModifierType) -> bool {
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter);
        if enter {
            // It may end a word the input method is still composing.
            let composing = keys.current_event().is_some_and(|e| self.field.view().im_context_filter_keypress(&e));
            if composing {
                return true;
            }
        }
        if self.trigger.borrow().is_some() {
            match key {
                gdk::Key::Escape => {
                    self.closed.set(self.trigger.borrow().as_ref().map(|t| t.start));
                    self.close_list();
                    return true;
                }
                gdk::Key::Tab if self.list.marked().is_some() => {
                    self.list.pick(self.list.marked().unwrap_or(0));
                    return true;
                }
                _ if self.list.key(key, state) => return true,
                _ => {}
            }
        }
        if enter && !state.contains(gdk::ModifierType::SHIFT_MASK) {
            self.send();
            return true;
        }
        false
    }

    // ── The list of pages ──────────────────────────────────────────────────

    fn close_list(&self) {
        self.trigger.replace(None);
        self.popover.popdown();
    }

    fn update_trigger(&self) {
        let trigger = self.field.trigger().filter(|t| self.closed.get() != Some(t.start));
        let Some(trigger) = trigger.filter(|_| self.field.view().has_focus()) else { return self.close_list() };
        if self.trigger.borrow().as_ref() == Some(&trigger) {
            return;
        }
        let choices: Vec<Choice> = {
            let s = self.links.cx.state.read();
            let choice = |o: &cerbo_core::object::ObjectEntry| Choice {
                id: o.uuid.clone(),
                label: o.title.clone(),
                detail: o.virtual_path.clone().filter(|p| !p.is_empty()),
                icon: None,
            };
            compose::mentions(&s.objects, &trigger.query).into_iter().map(choice).collect()
        };
        if choices.is_empty() {
            return self.close_list();
        }
        let place = self.field.place(trigger.start);
        self.list.set_choices(choices);
        self.trigger.replace(Some(trigger));
        let Some(frame) = self.popover.parent() else { return };
        // At the `@`, but not past the end of the field: that is the edge of a
        // narrow window.
        let width = LIST_WIDTH.min(frame.width());
        self.popover.set_width_request(width);
        if let Some((x, y)) = translate(self.field.view(), &frame, place.x(), place.y()) {
            let x = x.min(frame.width() - width).max(0);
            self.popover.set_pointing_to(Some(&gdk::Rectangle::new(x, y, place.width(), place.height())));
        }
        self.popover.popup();
        self.popover.present();
    }

    // ── Sending ────────────────────────────────────────────────────────────

    fn draft(&self) -> Draft {
        Draft { text: self.field.text(), context: self.context.borrow().clone(), files: self.files.borrow().clone() }
    }

    fn send(self: &Rc<Self>) {
        let draft = self.draft();
        if draft.is_empty() || self.sending.get() || self.creating.get() {
            return;
        }
        self.sending.set(true);
        self.close_list();
        self.update_buttons();
        let me = self.clone();
        relm4::spawn_local(async move {
            let sent = me.links.store.submit(draft.clone()).await;
            me.sending.set(false);
            if sent {
                me.take_away(&draft);
            }
            me.update_buttons();
        });
    }

    /// Only what was sent: what came since stays.
    fn take_away(self: &Rc<Self>, sent: &Draft) {
        let now = self.field.text();
        if now == sent.text {
            self.field.set_text("");
        } else if let Some(rest) = now.strip_prefix(&sent.text) {
            self.field.set_text(rest.trim_start());
        }
        self.context.borrow_mut().retain(|r| !sent.context.contains(r));
        self.files.borrow_mut().retain(|f| !sent.files.contains(f));
        say(&self.problem, None);
        self.draw_context();
        self.draw_files();
    }

    fn stop(self: &Rc<Self>) {
        let held = self.links.store.cancel();
        if held.is_empty() {
            return;
        }
        let all = queue::restore(held, self.draft());
        self.field.set_text(&all.text);
        self.context.replace(all.context);
        self.files.replace(all.files);
        self.draw_context();
        self.draw_files();
        self.field.focus();
    }

    fn update_buttons(&self) {
        let (working, creating) = (self.working.get(), self.creating.get());
        self.cancel.set_visible(working);
        let tooltip = match (creating, working) {
            (true, _) => "The agent is initializing",
            (_, true) => "Send when the agent is done (Enter)",
            _ => "Send (Enter)",
        };
        self.send.set_tooltip_text(Some(tooltip));
        self.send.update_property(&[gtk::accessible::Property::Label(tooltip)]);
        // Cheaper than reading the pills: this runs at every key.
        let buffer = self.field.buffer();
        let typed = !buffer.slice(&buffer.start_iter(), &buffer.end_iter(), true).trim().is_empty();
        let something = typed || !self.context.borrow().is_empty() || !self.files.borrow().is_empty();
        self.send.set_sensitive(something && !creating && !self.sending.get());
    }

    // ── Files ──────────────────────────────────────────────────────────────

    fn pick(self: &Rc<Self>) {
        let me = self.clone();
        relm4::spawn_local(async move {
            let paths = me.links.cx.pick(Pick::new(What::Files, "Attach Files")).await;
            me.read(move |s, held| attachments::read(s, held, &paths));
        });
    }

    fn paste(self: &Rc<Self>, clipboard: &gdk::Clipboard) {
        let (me, clipboard) = (self.clone(), clipboard.clone());
        relm4::spawn_local(async move {
            match pasted(&clipboard).await {
                Ok(Pasted::Files(paths)) => me.read(move |s, held| attachments::read(s, held, &paths)),
                Ok(Pasted::Picture(png)) => me.read(move |_, held| attachments::read_picture(held, &png)),
                Ok(Pasted::Nothing) => me.field.paste_text(&clipboard),
                Err(e) => say(&me.problem, Some(&sentence(e.message()))),
            }
        });
    }

    /// Read files in the background and attach those that fit.
    fn read(self: &Rc<Self>, work: impl FnOnce(&Services, &[u64]) -> Read + Send + 'static) {
        let held: Vec<u64> = self.files.borrow().iter().map(Attachment::size).collect();
        let me = self.clone();
        self.links.cx.ask_always(
            move |s| work(s, &held),
            move |(files, problem)| {
                me.files.borrow_mut().extend(files);
                say(&me.problem, problem.as_deref());
                me.draw_files();
                me.field.focus();
            },
        );
    }

    // ── Drawing ────────────────────────────────────────────────────────────

    fn draw_context(self: &Rc<Self>) {
        self.chips.remove_all();
        for r in &*self.context.borrow() {
            let source = compose::source(r);
            let tooltip = match r.quote {
                None => format!("Remove {} From the Context", r.title),
                Some(_) => format!("Remove the Quote From {source}"),
            };
            let (me, gone) = (Rc::downgrade(self), r.clone());
            let (chip, content) = chip("agent-context-chip", "agent-context-remove", &tooltip, move || {
                let Some(me) = me.upgrade() else { return };
                me.context.borrow_mut().retain(|r| !compose::same(r, &gone));
                me.draw_context();
                me.field.focus();
            });
            match &r.quote {
                None => {
                    chip.add_css_class("object");
                    content.append(&gtk::Image::from_icon_name(icons::NOTE));
                    content.append(&short_line("agent-context-label", &r.title, &r.title, &["caption"]));
                }
                Some(quote) => {
                    chip.add_css_class("quote");
                    content.append(&gtk::Image::from_icon_name(icons::QUOTE));
                    let words = column("agent-context-words", 0);
                    let start = format!("“{}”", compose::short(quote, 40));
                    words.append(&short_line("agent-context-label", &start, quote, &["caption"]));
                    words.append(&short_line("agent-context-source", source, source, &["caption", "dimmed"]));
                    if let Some(comment) = &r.comment {
                        let start = compose::short(comment, 30);
                        words.append(&short_line("agent-context-comment", &start, comment, &["caption-heading"]));
                    }
                    content.append(&words);
                }
            }
            self.chips.append(&chip);
        }
        self.chips.set_visible(!self.context.borrow().is_empty());
        self.update_buttons();
    }

    fn draw_files(self: &Rc<Self>) {
        self.files_row.remove_all();
        for file in &*self.files.borrow() {
            let (me, id) = (Rc::downgrade(self), file.id());
            let tooltip = format!("Remove {}", file.name());
            let (chip, content) = chip("agent-attachment-chip", "agent-attachment-remove", &tooltip, move || {
                let Some(me) = me.upgrade() else { return };
                me.files.borrow_mut().retain(|f| f.id() != id);
                say(&me.problem, None);
                me.draw_files();
                me.field.focus();
            });
            match thumb_of(file) {
                Some(thumb) => content.append(&thumb),
                None => content.append(&gtk::Image::from_icon_name(icons::NOTE)),
            }
            content.append(&short_line("agent-attachment-name", file.name(), file.name(), &["caption"]));
            content.append(&line("agent-attachment-size", &size_text(file.size()), &["caption", "dimmed"]));
            self.files_row.append(&chip);
        }
        self.files_row.set_visible(!self.files.borrow().is_empty());
        self.update_buttons();
    }

    fn draw_queue(self: &Rc<Self>) {
        clear(&self.queue);
        for waiting in &*self.waiting.borrow() {
            let item = row("agent-queued-item", 6);
            item.add_css_class("agent-chip");
            item.append(&gtk::Image::from_icon_name(icons::VALUE_DURATION));
            let label = message_label("agent-queued-text", &self.links);
            let words = waiting.draft.label();
            if waiting.draft.text.trim().is_empty() {
                label.set_label(&words);
            } else {
                label.set_markup(&markup(waiting.draft.text.trim()));
            }
            label.set_selectable(false);
            label.set_lines(2);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_hexpand(true);
            label.set_tooltip_text(Some(&compose::short(&words, 1370)));
            item.append(&label);
            let button = icon_button("agent-queued-remove", icons::CLOSE, "Do Not Send");
            button.add_css_class("circular");
            button.add_css_class("agent-small");
            button.set_valign(gtk::Align::Center);
            let (store, id) = (self.links.store.clone(), waiting.id);
            button.connect_clicked(move |_| store.drop_waiting(id));
            item.append(&button);
            self.queue.append(&item);
        }
        self.queue.set_visible(!self.waiting.borrow().is_empty());
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.popover.unparent();
    }
}
