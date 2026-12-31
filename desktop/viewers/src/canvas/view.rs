//! The canvas in the main area: reading, saving, the toolbar.

use super::board::{Board, BoardEvent, Env};
use super::dialogs;
use super::model::{Selection, blank_card, board_ops, is_stale};
use super::text::text_card_height;
use crate::ToggleClass;
use crate::header::Header;
use adw::prelude::*;
use cerbo_core::canvas::{CanvasObject, Node, NodeType};
use cerbo_core::canvas_edit::CanvasOp;
use cerbo_services::ServiceError;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AreaCx, Change, LeaveReason, MainView, Mode, News, Subscription, Viewer, WidthClass, icons};
use cerbo_ui_markdown::Context;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// After the last change.
const SAVE_AFTER: Duration = Duration::from_millis(500);
/// How often a canvas nobody works on is read again.
const LOOK_AFTER: Duration = Duration::from_secs(2);

const STALE: &str =
    "The canvas was changed elsewhere, so your last change was not saved. It shows the saved canvas again.";

pub struct CanvasView {
    me: Weak<Self>,
    cx: AreaCx,
    root: gtk::Box,
    header: Header,
    message: adw::Banner,
    stack: gtk::Stack,
    failure: adw::StatusPage,
    board: Board,
    empty: adw::StatusPage,
    tools: Tools,
    /// The vault and the canvas on screen.
    open: RefCell<Option<(String, String)>>,
    /// As it was last read or saved.
    base: RefCell<Option<CanvasObject>>,
    timer: RefCell<Option<glib::SourceId>>,
    saving: Cell<bool>,
    /// A save was refused and the saved canvas is being read again.
    rereading: Cell<bool>,
    /// The version and the operations of the last good save: sent again they
    /// would change nothing.
    sent: RefCell<Option<(String, Vec<CanvasOp>)>>,
    /// Why the last save failed.
    failed: RefCell<Option<String>>,
    /// The changes that could be neither saved nor taken back, once the person
    /// was told on the way out: the next try leaves without them.
    told: RefCell<Vec<CanvasOp>>,
    news: RefCell<Option<Subscription>>,
}

struct Tools {
    root: gtk::Box,
    labels: Vec<gtk::Label>,
    edit: gtk::Button,
    delete: gtk::Button,
    undo: gtk::Button,
    redo: gtk::Button,
}

fn labelled(name: &str, icon: &str, text: &str, tooltip: &str) -> (gtk::Button, gtk::Label) {
    let button = icon_button(name, icon, tooltip);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&gtk::Image::from_icon_name(icon));
    let label = gtk::Label::new(Some(text));
    content.append(&label);
    button.set_child(Some(&content));
    (button, label)
}

fn separator() -> gtk::Separator {
    let line = gtk::Separator::new(gtk::Orientation::Vertical);
    line.add_css_class("spacer");
    line
}

impl CanvasView {
    pub fn new(cx: &AreaCx) -> Rc<Self> {
        let view = Rc::new_cyclic(|me: &Weak<Self>| {
            let heard = me.clone();
            let board = Board::new(move |event| {
                if let Some(me) = heard.upgrade() {
                    me.heard(event);
                }
            });
            let header = Header::new(cx, icons::CANVAS);
            let tools = Self::tools(me);
            header.tools().append(&tools.root);

            let message =
                adw::Banner::builder().name("canvas-message").button_label("_Close").use_markup(false).build();
            message.connect_button_clicked(|banner| banner.set_revealed(false));

            // Not in the way of the board under it.
            let empty = adw::StatusPage::builder()
                .name("canvas-empty")
                .icon_name(icons::CANVAS)
                .title("Empty Canvas")
                .can_target(false)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .build();
            empty.add_css_class("compact");
            let over = gtk::Overlay::builder().child(&board).build();
            over.add_overlay(&empty);
            over.add_overlay(&Self::zoom_buttons(&board));
            let failure = adw::StatusPage::builder().name("canvas-failure").icon_name(icons::ERROR).build();
            failure.set_title("Could Not Open the Canvas");
            let stack = gtk::Stack::new();
            stack.add_named(&adw::Spinner::new(), Some("loading"));
            stack.add_named(&over, Some("board"));
            stack.add_named(&failure, Some("failure"));

            let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
            root.set_widget_name("canvas-viewer");
            root.append(header.widget());
            root.append(&message);
            root.append(&stack);
            Self {
                me: me.clone(),
                cx: cx.clone(),
                root,
                header,
                message,
                stack,
                failure,
                board,
                empty,
                tools,
                open: RefCell::default(),
                base: RefCell::default(),
                timer: RefCell::default(),
                saving: Cell::new(false),
                rereading: Cell::new(false),
                sent: RefCell::default(),
                failed: RefCell::default(),
                told: RefCell::default(),
                news: RefCell::default(),
            }
        });
        view.listen();
        view
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    fn tools(me: &Weak<Self>) -> Tools {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.set_widget_name("canvas-toolbar");
        let on = |button: &gtk::Button, run: fn(&Self)| {
            let me = me.clone();
            button.connect_clicked(move |_| me.upgrade().iter().for_each(|me| run(me)));
            root.append(button);
        };
        let (text, text_label) = labelled("canvas-add-text", icons::VALUE_TEXT, "Text", "Add a Text Card");
        on(&text, Self::add_text);
        let (object, object_label) = labelled("canvas-add-object", icons::NOTE, "Object", "Add an Object of the Vault");
        on(&object, Self::add_object);
        let (link, link_label) = labelled("canvas-add-link", icons::LINK, "Link", "Add a Link to a Web Page");
        on(&link, Self::add_link);
        root.append(&separator());
        let edit = icon_button("canvas-edit", icons::EDIT, "Edit the Text or Label (F2)");
        on(&edit, |me| me.board.edit_selected());
        let delete = icon_button("canvas-delete", icons::DELETE, "Delete the Selected Cards and Edges (Delete)");
        on(&delete, |me| me.board.delete_selected());
        root.append(&separator());
        let undo = icon_button("canvas-undo", icons::RESTORE, "Undo (Ctrl+Z)");
        on(&undo, |me| me.board.undo());
        let redo = icon_button("canvas-redo", icons::REDO, "Redo (Ctrl+Shift+Z)");
        on(&redo, |me| me.board.redo());
        Tools { root, labels: vec![text_label, object_label, link_label], edit, delete, undo, redo }
    }

    fn zoom_buttons(board: &Board) -> gtk::Box {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.set_widget_name("canvas-zoom");
        root.add_css_class("osd");
        root.add_css_class("canvas-zoom");
        root.set_halign(gtk::Align::End);
        root.set_valign(gtk::Align::End);
        root.set_margin_end(12);
        root.set_margin_bottom(12);
        let on = |button: gtk::Button, run: fn(&Board)| {
            let board = board.downgrade();
            button.connect_clicked(move |_| board.upgrade().iter().for_each(run));
            root.append(&button);
        };
        on(icon_button("canvas-zoom-out", icons::ZOOM_OUT, "Zoom Out"), |b| b.zoom_by(1.0 / 1.2));
        on(icon_button("canvas-zoom-in", icons::ZOOM_IN, "Zoom In"), |b| b.zoom_by(1.2));
        on(icon_button("canvas-fit", icons::ZOOM_FIT, "Fit the Board into View"), Board::fit);
        root
    }

    fn listen(self: &Rc<Self>) {
        let me = self.me.clone();
        let news = self.cx.events.subscribe(move |news| {
            let Some(me) = me.upgrade() else { return };
            match news {
                News::State(Change::Main | Change::Vault) => me.follow(),
                News::State(Change::Mode) => me.show_mode(),
                News::State(Change::Layout) => me.show_width(),
                News::State(Change::Lists) => me.read_lists(),
                News::State(Change::Theme) => me.board.queue_draw(),
                _ => {}
            }
        });
        self.news.replace(Some(news));
        self.show_mode();
        self.show_width();
        let me = self.me.clone();
        self.cx.leave.add("save the canvas", move |reason| {
            let me = me.upgrade();
            async move {
                match me {
                    Some(me) => me.flush(reason).await,
                    None => Ok(()),
                }
            }
        });
        let me = self.me.clone();
        glib::timeout_add_local(LOOK_AFTER, move || {
            let Some(me) = me.upgrade() else { return glib::ControlFlow::Break };
            me.look_again();
            glib::ControlFlow::Continue
        });
    }

    // ── What is open ───────────────────────────────────────────────────────

    /// Read the canvas that was opened, or forget the one that was closed.
    fn follow(&self) {
        let (vault, shown) = {
            let state = self.cx.state.read();
            (state.vault.clone(), state.shown.clone().filter(|s| s.viewer == Some(Viewer::Canvas)))
        };
        let now = vault.zip(shown.as_ref().map(|s| s.uuid.clone()));
        if *self.open.borrow() == now {
            return;
        }
        self.stop_timer();
        self.message.set_revealed(false);
        self.base.replace(None);
        self.sent.replace(None);
        self.failed.replace(None);
        self.told.replace(Vec::new());
        self.rereading.set(false);
        if self.open.replace(now.clone()).is_some() {
            // What was left behind is no change of the next object.
            self.set_unsaved(false);
        }
        let (Some((vault, uuid)), Some(shown)) = (now, shown) else { return };
        let title = self.cx.state.read().title(&uuid).unwrap_or_default().to_owned();
        self.header.show(&vault, &uuid, &title, shown.edit_title);
        self.stack.set_visible_child_name("loading");
        self.tools.root.set_sensitive(false);
        let me = self.me.clone();
        let asked = (vault.clone(), uuid.clone());
        self.cx.ask(
            move |s| Ok::<_, ServiceError>((s.canvas_read(&vault, &uuid)?, s.vault_objects(&vault)?)),
            move |answer| {
                let Some(me) = me.upgrade().filter(|me| me.is_open(&asked)) else { return };
                match answer {
                    Ok((canvas, objects)) => {
                        let env = me.env(&asked.0, Context::new(&asked.0, &objects));
                        me.board.open(canvas.canvas.clone(), env);
                        me.base.replace(Some(canvas));
                        me.stack.set_visible_child_name("board");
                        me.tools.root.set_sensitive(true);
                        me.show_hint();
                    }
                    Err(e) => {
                        me.failure.set_description(Some(&glib::markup_escape_text(&e.to_string())));
                        me.stack.set_visible_child_name("failure");
                    }
                }
            },
        );
    }

    fn is_open(&self, asked: &(String, String)) -> bool {
        self.open.borrow().as_ref() == Some(asked)
    }

    fn env(&self, vault: &str, mut context: Context) -> Rc<Env> {
        context.prefixes = Some(self.cx.state.read().prefixes.clone());
        Rc::new(Env { cx: self.cx.clone(), vault: vault.into(), context: Rc::new(context) })
    }

    /// Titles and texts on the cards may be old now.
    fn read_lists(&self) {
        let Some(asked) = self.open.borrow().clone().filter(|_| self.base.borrow().is_some()) else { return };
        let (me, vault) = (self.me.clone(), asked.0.clone());
        self.cx.ask(
            move |s| s.vault_objects(&vault),
            move |objects| {
                if let (Some(me), Ok(objects)) = (me.upgrade().filter(|me| me.is_open(&asked)), objects) {
                    me.board.refresh(me.env(&asked.0, Context::new(&asked.0, &objects)));
                }
            },
        );
    }

    fn show_mode(&self) {
        let write = self.cx.state.read().mode == Mode::Write;
        self.root.class_if("write", write);
        self.root.class_if("preview", !write);
        self.tools.root.set_visible(write);
        self.board.set_editable(write);
        if !write {
            for dialog in ["canvas-text-dialog", "canvas-link-dialog", "canvas-label-dialog", "canvas-object-dialog"] {
                self.cx.dialogs.close(dialog);
            }
        }
        self.show_hint();
        self.show_selection();
    }

    fn show_width(&self) {
        let narrow = self.cx.state.read().width == WidthClass::Narrow;
        self.tools.labels.iter().for_each(|label| label.set_visible(!narrow));
    }

    fn show_hint(&self) {
        let write = self.board.is_editable();
        self.empty.set_visible(self.board.is_empty());
        self.empty.set_description(write.then_some("Add a text, an object or a link card from the toolbar."));
    }

    fn show_selection(&self) {
        let selection = self.board.selection();
        let canvas = self.board.canvas();
        let text =
            selection.only_card().and_then(|id| canvas.node(id)).is_some_and(|node| node.node_type == NodeType::Text);
        self.tools.edit.set_sensitive(text || selection.only_edge().is_some());
        self.tools.delete.set_sensitive(!selection.is_empty());
        self.tools.undo.set_sensitive(self.board.can_undo());
        self.tools.redo.set_sensitive(self.board.can_redo());
    }

    // ── Changes ────────────────────────────────────────────────────────────

    fn heard(&self, event: BoardEvent) {
        match event {
            BoardEvent::Changed => {
                self.show_hint();
                self.show_selection();
                self.save_soon();
            }
            BoardEvent::Selected => self.show_selection(),
            BoardEvent::Dragging => {}
            BoardEvent::EditText(id) => self.edit_text(id),
            BoardEvent::EditLabel(id) => self.edit_label(id),
        }
    }

    /// Put a card into the middle of what is seen, on top, selected.
    fn add(&self, node_type: NodeType, size: (f64, f64), fill: impl FnOnce(&mut Node)) {
        let mut card = blank_card(node_type, size, self.board.middle());
        fill(&mut card);
        let selected = Selection::card(&card.id);
        self.board.change(|canvas| canvas.nodes.push(card));
        self.board.select(selected);
        self.board.grab_focus();
    }

    fn add_text(&self) {
        let me = self.me.clone();
        dialogs::ask_text(&self.cx, None, move |text| {
            let Some(me) = me.upgrade() else { return };
            me.add(NodeType::Text, (250.0, text_card_height(&text)), |card| card.text = Some(text));
        });
    }

    fn add_link(&self) {
        let me = self.me.clone();
        dialogs::ask_link(&self.cx, move |url| {
            let Some(me) = me.upgrade() else { return };
            me.add(NodeType::Link, (320.0, 100.0), |card| card.url = Some(url));
        });
    }

    fn add_object(&self) {
        let Some((_, canvas)) = self.open.borrow().clone() else { return };
        let me = self.me.clone();
        dialogs::ask_object(&self.cx, &canvas, move |uuid| {
            let Some(me) = me.upgrade() else { return };
            me.add(NodeType::File, (320.0, 200.0), |card| card.file = Some(format!("cerbo:///{uuid}")));
        });
    }

    fn edit_text(&self, id: String) {
        let text = self.board.canvas().node(&id).and_then(|n| n.text.clone()).unwrap_or_default();
        let board = self.board.downgrade();
        dialogs::ask_text(&self.cx, Some(&text), move |text| {
            let Some(board) = board.upgrade() else { return };
            board.change(|canvas| {
                canvas.nodes.iter_mut().filter(|n| n.id == id).for_each(|n| n.text = Some(text.clone()));
            });
        });
    }

    fn edit_label(&self, id: String) {
        let label = self.board.canvas().edge(&id).and_then(|e| e.label.clone()).unwrap_or_default();
        let board = self.board.downgrade();
        dialogs::ask_label(&self.cx, &label, move |label| {
            let Some(board) = board.upgrade() else { return };
            let label = Some(label).filter(|l| !l.is_empty());
            board.change(|canvas| {
                canvas.edges.iter_mut().filter(|e| e.id == id).for_each(|e| e.label = label.clone());
            });
        });
    }

    // ── Saving ─────────────────────────────────────────────────────────────

    fn stop_timer(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }

    fn save_soon(&self) {
        self.stop_timer();
        self.set_unsaved(true);
        let me = self.me.clone();
        let timer = glib::timeout_add_local_once(SAVE_AFTER, move || {
            let Some(me) = me.upgrade() else { return };
            me.timer.replace(None);
            if me.is_saving() || me.board.is_dragging() { me.save_soon() } else { me.save() }
        });
        self.timer.replace(Some(timer));
    }

    /// A save is on its way, or its refusal is being cleaned up.
    fn is_saving(&self) -> bool {
        self.saving.get() || self.rereading.get()
    }

    fn set_unsaved(&self, unsaved: bool) {
        if self.cx.state.read().unsaved != unsaved {
            self.cx.state.update(Change::Unsaved, |s| s.unsaved = unsaved);
        }
    }

    /// What the saved canvas does not have yet.
    fn waiting(&self) -> Vec<CanvasOp> {
        self.base.borrow().as_ref().map(|base| board_ops(&base.canvas, &self.board.canvas())).unwrap_or_default()
    }

    fn save(&self) {
        let Some((vault, uuid)) = self.open.borrow().clone() else { return };
        let ops = self.waiting();
        let Some(version) = self.base.borrow().as_ref().map(|b| b.version.clone()) else { return };
        let sending = (version.clone(), ops.clone());
        if ops.is_empty() || self.sent.borrow().as_ref() == Some(&sending) {
            return self.set_unsaved(false);
        }
        self.saving.set(true);
        let (me, asked) = (self.me.clone(), (vault.clone(), uuid.clone()));
        self.cx.write(
            move |s| s.canvas_edit(&vault, &uuid, ops, Some(&version)),
            move |result| {
                let Some(me) = me.upgrade() else { return };
                me.saving.set(false);
                match result {
                    // Another canvas is open: nothing here is about this one.
                    Ok(_) if !me.is_open(&asked) => {}
                    Err(e) if !me.is_open(&asked) => me.cx.failed("save the canvas", &e),
                    Ok(saved) => {
                        me.sent.replace(Some(sending));
                        me.failed.replace(None);
                        me.told.replace(Vec::new());
                        me.base.replace(Some(saved.canvas));
                        me.message.set_revealed(false);
                        if me.timer.borrow().is_none() {
                            me.set_unsaved(false);
                        }
                    }
                    Err(e) => me.refused(&e.to_string()),
                }
            },
        );
    }

    /// Say why it was not saved and show what is.
    fn refused(&self, error: &str) {
        self.sent.replace(None);
        self.stop_timer();
        let text = if is_stale(error) { STALE.to_owned() } else { format!("Not saved: {error}") };
        self.message.set_title(&text);
        self.message.set_revealed(true);
        self.failed.replace(Some(text));
        let Some(asked) = self.open.borrow().clone() else { return };
        self.rereading.set(true);
        let (me, (vault, uuid)) = (self.me.clone(), asked.clone());
        self.cx.ask(
            move |s| s.canvas_read(&vault, &uuid),
            move |answer| {
                let Some(me) = me.upgrade().filter(|me| me.is_open(&asked)) else { return };
                me.rereading.set(false);
                match answer {
                    Ok(canvas) => me.replace(canvas),
                    // The change stays on the board; the next one saves both.
                    Err(e) => {
                        let text = format!("Not saved: {e}");
                        me.message.set_title(&text);
                        me.failed.replace(Some(text));
                    }
                }
                me.set_unsaved(!me.waiting().is_empty());
            },
        );
    }

    fn replace(&self, canvas: CanvasObject) {
        // The same change made again after somebody undid it is a new one.
        self.sent.replace(None);
        self.board.replace(canvas.canvas.clone());
        self.base.replace(Some(canvas));
        self.show_hint();
    }

    async fn saves_end(&self) {
        while self.is_saving() {
            glib::timeout_future(Duration::from_millis(10)).await;
        }
    }

    /// Save what waits before the canvas goes away. An error keeps it open.
    async fn flush(&self, reason: LeaveReason) -> Result<(), String> {
        if !self.is_saving() {
            // An older refusal was shown when it came.
            self.failed.replace(None);
        }
        for _ in 0..3 {
            self.saves_end().await;
            if self.failed.borrow().is_some() || self.waiting().is_empty() {
                break;
            }
            self.stop_timer();
            self.save();
        }
        self.saves_end().await;
        self.stop_timer();
        self.failed.take().map_or(Ok(()), |why| self.not_saved(why, reason))
    }

    /// Whether the canvas stays open after a refused save. A canvas that can
    /// no longer be read or written must not hold the person for good.
    fn not_saved(&self, why: String, reason: LeaveReason) -> Result<(), String> {
        let lost = self.waiting();
        // The saved canvas is on screen again, or the end asks each time.
        if lost.is_empty() || reason == LeaveReason::Quit {
            return Err(why);
        }
        if *self.told.borrow() == lost {
            return Ok(());
        }
        self.told.replace(lost);
        Err(format!("{}. Try once more to leave without the last changes.", why.trim_end_matches('.')))
    }

    /// Show what somebody else changed, unless the person is at work.
    fn look_again(&self) {
        let idle = || {
            self.timer.borrow().is_none()
                && !self.is_saving()
                && !self.board.is_dragging()
                && !self.cx.dialogs.is_open()
                && self.cx.state.read().main_view() == MainView::Canvas
        };
        let seen = self.cx.window.is_visible() && !self.cx.window.is_suspended();
        let Some(asked) = self.open.borrow().clone().filter(|_| seen && idle()) else { return };
        let Some(version) = self.base.borrow().as_ref().map(|b| b.version.clone()) else { return };
        let (me, (vault, uuid)) = (self.me.clone(), asked.clone());
        self.cx.ask(
            move |s| s.canvas_read(&vault, &uuid),
            move |answer| {
                let Some(me) = me.upgrade().filter(|me| me.is_open(&asked)) else { return };
                let Ok(canvas) = answer else { return };
                let same =
                    me.base.borrow().as_ref().is_none_or(|b| b.version != version || b.version == canvas.version);
                let busy =
                    me.timer.borrow().is_some() || me.is_saving() || me.board.is_dragging() || me.cx.dialogs.is_open();
                if !same && !busy && me.waiting().is_empty() {
                    me.replace(canvas);
                }
            },
        );
    }
}
