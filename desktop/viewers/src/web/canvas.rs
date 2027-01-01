//! The canvas in the main area: the web desktop's own editor
//! (`src/lib/viewers/canvas`) in a [`WebPage`].

use super::{Host, Reply, WebPage};
use crate::header::Header;
use adw::prelude::*;
use cerbo_core::canvas_edit::CanvasOp;
use cerbo_core::object::ObjectType;
use cerbo_core::rpc::Event;
use cerbo_core::vault::VaultObject;
use cerbo_services::{AppEvent, ServiceResult};
use cerbo_ui::{AppMsg, AreaCx, Change, LeaveReason, Mode, News, Subscription, Viewer, WidthClass, icons};
use gtk::glib;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use webkit6::prelude::WebViewExt;

pub struct CanvasView {
    me: Weak<Self>,
    cx: AreaCx,
    root: gtk::Box,
    header: Header,
    stack: gtk::Stack,
    failure: adw::StatusPage,
    /// Made when the first canvas opens: WebKit is not free.
    page: RefCell<Option<Rc<WebPage>>>,
    /// The vault and the canvas on screen.
    open: RefCell<Option<(String, String)>>,
    /// The open vault's objects with their files.
    objects: RefCell<Vec<VaultObject>>,
    /// Why the last change was not saved.
    failed: RefCell<Option<String>>,
    /// The changes that were refused last.
    refused: RefCell<String>,
    /// What the person was told about on the way out: the next try leaves it.
    told: RefCell<Option<String>>,
    /// Grows when the text of an object may have changed.
    revision: Cell<u64>,
    news: RefCell<Option<Subscription>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edit {
    uuid: String,
    ops: Vec<CanvasOp>,
    base_version: Option<String>,
}

impl CanvasView {
    pub fn new(cx: &AreaCx) -> Rc<Self> {
        let view = Rc::new_cyclic(|me: &Weak<Self>| {
            let header = Header::new(cx, icons::CANVAS);
            let failure = adw::StatusPage::builder().name("canvas-failure").icon_name(icons::ERROR).build();
            failure.set_title("Could Not Open the Canvas");
            let again = gtk::Button::builder().name("canvas-again").label("_Try Again").use_underline(true).build();
            again.add_css_class("pill");
            again.set_halign(gtk::Align::Center);
            let owner = me.clone();
            again.connect_clicked(move |_| owner.upgrade().iter().for_each(|me| me.try_again()));
            failure.set_child(Some(&again));
            let stack = gtk::Stack::new();
            stack.add_named(&failure, Some("failure"));
            let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
            root.set_widget_name("canvas-viewer");
            root.append(header.widget());
            root.append(&stack);
            Self {
                me: me.clone(),
                cx: cx.clone(),
                root,
                header,
                stack,
                failure,
                page: RefCell::default(),
                open: RefCell::default(),
                objects: RefCell::default(),
                failed: RefCell::default(),
                refused: RefCell::default(),
                told: RefCell::default(),
                revision: Cell::new(0),
                news: RefCell::default(),
            }
        });
        view.listen();
        view
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// The page, for tests.
    pub fn page(&self) -> Option<Rc<WebPage>> {
        self.page.borrow().clone()
    }

    fn listen(self: &Rc<Self>) {
        let me = self.me.clone();
        let news = self.cx.events.subscribe(move |news| {
            let Some(me) = me.upgrade() else { return };
            match news {
                News::State(Change::Main | Change::Vault) => me.follow(),
                News::State(Change::Lists) => me.read_objects(),
                News::State(Change::Mode) => {
                    me.tell();
                    me.take_keys();
                }
                News::State(Change::Layout | Change::Theme) => me.tell(),
                News::Service(AppEvent::ObjectFileChanged { uuid, .. }) => me.text_changed(uuid),
                News::Service(AppEvent::FromDaemon(Event::PageChanged { page, .. })) => me.text_changed(page),
                _ => {}
            }
        });
        self.news.replace(Some(news));
        let style = adw::StyleManager::default();
        for name in ["accent-color", "dark"] {
            let me = self.me.clone();
            style.connect_notify_local(Some(name), move |_, _| me.upgrade().iter().for_each(|me| me.tell()));
        }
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
    }

    /// Someone who starts to edit the canvas presses keys on it (Delete, Shift
    /// for a selection box), which a page gets only with the focus.
    fn take_keys(&self) {
        let writing = self.cx.state.read().mode == Mode::Write && self.open.borrow().is_some();
        if let (Some(page), true) = (self.page(), writing) {
            page.widget().grab_focus();
        }
    }

    /// Show the canvas that was opened, or forget the one that was closed.
    fn follow(&self) {
        let (vault, shown) = {
            let state = self.cx.state.read();
            (state.vault.clone(), state.shown.clone().filter(|s| s.viewer == Some(Viewer::Canvas)))
        };
        let now = vault.zip(shown.as_ref().map(|s| s.uuid.clone()));
        if *self.open.borrow() == now {
            return;
        }
        let other_vault = self.open.borrow().as_ref().map(|o| &o.0) != now.as_ref().map(|n| &n.0);
        self.open.replace(now.clone());
        self.failed.replace(None);
        self.told.replace(None);
        self.set_unsaved(false);
        if let (Some((vault, uuid)), Some(shown)) = (now, shown) {
            let title = self.cx.state.read().title(&uuid).unwrap_or_default().to_owned();
            self.header.show(&vault, &uuid, &title, shown.edit_title);
            if other_vault {
                self.objects.replace(Vec::new());
                self.read_objects();
            }
            self.start();
        }
        self.tell();
    }

    fn start(&self) {
        if self.page().is_some() {
            // It stopped before: another canvas is a reason to try again.
            if self.stack.visible_child_name().as_deref() == Some("failure") {
                self.try_again();
            }
            return;
        }
        let me: Weak<dyn Host> = self.me.clone();
        match WebPage::new("canvas", me) {
            Ok(page) => {
                self.stack.add_named(page.widget(), Some("page"));
                self.stack.set_visible_child_name("page");
                self.page.replace(Some(Rc::new(page)));
            }
            Err(e) => self.failed(&e),
        }
    }

    fn try_again(&self) {
        match self.page() {
            Some(page) => {
                page.reload();
                self.stack.set_visible_child_name("page");
            }
            None => self.start(),
        }
        self.tell();
    }

    /// The cards show the start of other objects' texts.
    fn text_changed(&self, uuid: &str) {
        if self.open.borrow().as_ref().is_some_and(|o| o.1 != uuid) {
            self.revision.set(self.revision.get() + 1);
            self.tell();
        }
    }

    /// Titles and files of the vault, for the cards and the picker.
    fn read_objects(&self) {
        let Some(asked) = self.open.borrow().clone() else { return };
        let (me, vault) = (self.me.clone(), asked.0.clone());
        self.cx.ask(
            move |s| s.vault_objects(&vault),
            move |objects| {
                let Some(me) = me.upgrade() else { return };
                let Ok(objects) = objects else { return };
                if me.open.borrow().as_ref().is_some_and(|o| o.0 == asked.0) {
                    me.objects.replace(objects);
                    me.revision.set(me.revision.get() + 1);
                    me.tell();
                }
            },
        );
    }

    /// Tell the page everything it has to know.
    fn tell(&self) {
        let Some(page) = self.page() else { return };
        page.allow_pictures(self.objects.borrow().iter().filter_map(|o| o.file.clone()));
        let style = adw::StyleManager::default();
        page.widget().set_background_color(&if style.is_dark() {
            gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0)
        } else {
            gtk::gdk::RGBA::WHITE
        });
        page.show(&self.state(&style));
    }

    fn state(&self, style: &adw::StyleManager) -> Value {
        let (open, state) = (self.open.borrow(), self.cx.state.read());
        let objects: Vec<_> = self
            .objects
            .borrow()
            .iter()
            .map(|o| {
                let entry = state.object(&o.uuid);
                json!({
                    "uuid": o.uuid, "title": o.title, "objectType": o.object_type, "file": o.file,
                    "notDownloaded": o.not_downloaded, "hasPage": entry.is_some_and(|e| e.has_page),
                    "virtualPath": entry.and_then(|e| e.virtual_path.as_deref()),
                })
            })
            .collect();
        let accent = style.accent_color();
        json!({
            "object": open.as_ref().map(|(_, uuid)| json!({
                "uuid": uuid, "title": state.title(uuid).unwrap_or_default(), "objectType": "Canvas",
            })),
            "vault": open.as_ref().map(|o| &o.0),
            "mode": if state.mode == Mode::Write { "write" } else { "preview" },
            "narrow": state.width == WidthClass::Narrow,
            "dark": style.is_dark(),
            "accent": accent.to_rgba().to_string(),
            "accentText": accent.to_standalone_rgba(style.is_dark()).to_string(),
            "prefixes": state.prefixes,
            "types": ObjectType::table(),
            "revision": self.revision.get(),
            "objects": objects,
        })
    }

    fn set_unsaved(&self, unsaved: bool) {
        if self.cx.state.read().unsaved != unsaved {
            self.cx.state.update(Change::Unsaved, |s| s.unsaved = unsaved);
        }
    }

    /// Whether the canvas that is open is this one.
    fn is_open(&self, asked: &(String, String)) -> bool {
        self.open.borrow().as_ref() == Some(asked)
    }

    fn edit(&self, vault: String, edit: Edit, reply: Reply) {
        let (me, asked) = (self.me.clone(), (vault.clone(), edit.uuid.clone()));
        let ops = serde_json::to_string(&edit.ops).unwrap_or_default();
        self.cx.write(
            move |s| s.canvas_edit(&vault, &edit.uuid, edit.ops, edit.base_version.as_deref()),
            move |result| {
                if let Some(me) = me.upgrade() {
                    match &result {
                        Err(e) if !me.is_open(&asked) => me.cx.failed("save the canvas", e),
                        _ if !me.is_open(&asked) => {}
                        Ok(_) => {
                            me.failed.replace(None);
                            me.told.replace(None);
                        }
                        Err(e) => {
                            me.failed.replace(Some(e.to_string()));
                            me.refused.replace(ops);
                        }
                    }
                }
                reply.send(as_json(result));
            },
        );
    }

    /// Save what waits before the canvas goes away. An error keeps it open,
    /// but not for good: the second try leaves.
    async fn flush(&self, reason: LeaveReason) -> Result<(), String> {
        let (Some(page), true) = (self.page(), self.open.borrow().is_some()) else { return Ok(()) };
        self.failed.replace(None);
        let answer = page.flush().await;
        let (what, why) = match (self.failed.take(), answer) {
            (Some(why), _) => (self.refused.borrow().clone(), why),
            (None, Err(why)) => (why.clone(), why),
            (None, Ok(())) => return Ok(()),
        };
        // The page shows the saved canvas again: there is nothing left to lose.
        if !self.cx.state.read().unsaved {
            return Err(why);
        }
        if self.told.replace(Some(what.clone())) == Some(what) && reason != LeaveReason::Quit {
            return Ok(());
        }
        Err(format!("{}. Try once more to leave without the last changes.", why.trim_end_matches('.')))
    }
}

fn as_json<T: serde::Serialize>(result: ServiceResult<T>) -> Result<Value, String> {
    result.map_err(|e| e.to_string()).and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

impl Host for CanvasView {
    fn asked(&self, name: &str, args: Value, reply: Reply) {
        let Some((vault, _)) = self.open.borrow().clone() else { return reply.send(Err("Nothing is open".into())) };
        let text = |key: &str| args[key].as_str().unwrap_or_default().to_owned();
        let cx = &self.cx;
        match name {
            "canvas_read" => {
                let uuid = text("uuid");
                cx.ask_always(move |s| s.canvas_read(&vault, &uuid), move |r| reply.send(as_json(r)));
            }
            "page_read" => {
                let uuid = text("uuid");
                cx.ask_always(move |s| s.page_read(&vault, &uuid), move |r| reply.send(as_json(r)));
            }
            "canvas_edit" => match serde_json::from_value::<Edit>(args) {
                // What was to be saved was saved before the canvas was left.
                Ok(edit) if !self.is_open(&(vault.clone(), edit.uuid.clone())) => {
                    reply.send(Err("This canvas is not open".into()));
                }
                Ok(edit) => self.edit(vault, edit, reply),
                Err(e) => reply.send(Err(e.to_string())),
            },
            "unsaved" => {
                if self.is_open(&(vault, text("uuid"))) {
                    self.set_unsaved(args["unsaved"] == true);
                }
                reply.send(Ok(Value::Null));
            }
            "open_url" => {
                let url = text("url");
                let web = ["https://", "http://", "mailto:", "tel:", "tg:"].iter().any(|s| url.starts_with(s));
                if web {
                    cx.send(AppMsg::OpenHref(url));
                }
                reply.send(if web { Ok(Value::Null) } else { Err("Not a web address".into()) });
            }
            "open_object" => {
                let uuid = text("uuid");
                match args["vault"].as_str().filter(|v| *v != vault) {
                    Some(other) => cx.send(AppMsg::OpenHref(format!("cerbo://{other}/{uuid}"))),
                    None => cx.send(AppMsg::open(uuid)),
                }
                reply.send(Ok(Value::Null));
            }
            other => reply.send(Err(format!("Unknown request: {other}"))),
        }
    }

    fn failed(&self, why: &str) {
        self.failure.set_description(Some(&glib::markup_escape_text(why)));
        self.stack.set_visible_child_name("failure");
    }
}
