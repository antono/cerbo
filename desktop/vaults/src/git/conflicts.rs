//! The conflicts of a sync that stopped: resolve each, let the agent do it, or
//! give the sync up.

use super::sync::Outcome;
use super::words::{agent_prompt, conflict_kind, conflicts_intro, sides};
use super::{Git, conflict_diff};
use crate::forms::focus_lost;
use adw::prelude::*;
use cerbo_core::rpc::PageRef;
use cerbo_services::ServiceResult;
use cerbo_services::daemon::{Conflict, ConflictList, ConnectionState, Resolution, SyncReport};
use cerbo_ui::widgets::keep_with;
use cerbo_ui::{AppMsg, Change, News, Panel, Question, icons};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

const NAME: &str = "conflicts-dialog";
/// How often the list is read again: an agent may resolve some.
const AGAIN: Duration = Duration::from_secs(3);

/// The open dialog, if there is one.
#[derive(Default)]
pub(super) struct Conflicts(RefCell<Weak<View>>);

struct Row {
    conflict: Conflict,
    widget: gtk::Widget,
}

struct View {
    git: Git,
    vault: String,
    dialog: adw::Dialog,
    pages: gtk::Stack,
    status: adw::StatusPage,
    finish: gtk::Button,
    intro: gtk::Label,
    asked: gtk::Label,
    error: gtk::Label,
    list: gtk::Box,
    bar: adw::WrapBox,
    abort: gtk::Button,
    agent: gtk::Button,
    rows: RefCell<Vec<Row>>,
    /// `None` until it was read; then `None` when no sync is stopped.
    known: RefCell<Option<Option<ConflictList>>>,
    /// A resolution, an abort or the end of the sync runs.
    working: Cell<bool>,
}

impl Git {
    pub(super) fn show_conflicts(&self, vault: String) {
        if !self.cx().dialogs.close_all() {
            return;
        }
        let view = View::open(self, vault);
        self.0.conflicts.0.replace(Rc::downgrade(&view));
    }

    /// Something else changed the conflicts of `vault`.
    pub(super) fn reload_conflicts(&self, vault: &str) {
        let view = self.0.conflicts.0.borrow().upgrade();
        if let Some(view) = view.filter(|v| v.vault == vault && !v.working.get()) {
            relm4::spawn_local(async move { view.load().await });
        }
    }
}

fn paragraph(name: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .name(name)
        .css_classes([class])
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .visible(false)
        .build()
}

fn say(label: &gtk::Label, text: &str) {
    label.set_label(text);
    label.set_visible(!text.is_empty());
}

impl View {
    fn open(git: &Git, vault: String) -> Rc<Self> {
        let intro = paragraph("conflicts-intro", "body");
        let asked = paragraph("conflicts-asked", "accent");
        let error = paragraph("conflicts-error", "error");
        error.set_selectable(true);
        error.set_accessible_role(gtk::AccessibleRole::Alert);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
        for part in [error.upcast_ref::<gtk::Widget>(), intro.upcast_ref(), asked.upcast_ref(), list.upcast_ref()] {
            content.append(part);
        }
        let clamp = adw::Clamp::builder().maximum_size(800).child(&content).build();
        for set in [
            adw::Clamp::set_margin_top,
            adw::Clamp::set_margin_bottom,
            adw::Clamp::set_margin_start,
            adw::Clamp::set_margin_end,
        ] {
            set(&clamp, 12);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .name("conflicts-scroll")
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp)
            .build();
        let finish = gtk::Button::builder()
            .name("conflicts-finish")
            .label("_Finish Sync")
            .use_underline(true)
            .halign(gtk::Align::Center)
            .css_classes(["pill", "suggested-action"])
            .build();
        let status = adw::StatusPage::builder().name("conflicts-status").css_classes(["compact"]).build();
        status.set_child(Some(&finish));
        let pages = gtk::Stack::new();
        pages.add_named(&adw::Spinner::builder().height_request(32).build(), Some("loading"));
        pages.add_named(&status, Some("status"));
        pages.add_named(&scroll, Some("list"));

        let abort = gtk::Button::builder().name("conflicts-abort").label("A_bort Sync…").use_underline(true).build();
        let label = adw::ButtonContent::builder().icon_name(icons::AGENT).label("_Merge With Agent…");
        let agent = gtk::Button::builder()
            .name("conflicts-merge-agent")
            .child(&label.use_underline(true).build())
            .tooltip_text("Ask the agent to resolve every conflict")
            .build();
        let bar = adw::WrapBox::builder()
            .child_spacing(6)
            .line_spacing(6)
            .align(0.5)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        bar.append(&abort);
        bar.append(&agent);
        let view = adw::ToolbarView::builder().content(&pages).bottom_bar_style(adw::ToolbarStyle::Raised).build();
        view.add_top_bar(&adw::HeaderBar::new());
        view.add_bottom_bar(&bar);
        let dialog =
            adw::Dialog::builder().title("Sync Conflicts").content_width(760).content_height(640).child(&view).build();
        let me = Rc::new(Self {
            git: git.clone(),
            vault,
            dialog,
            pages,
            status,
            finish,
            intro,
            asked,
            error,
            list,
            bar,
            abort,
            agent,
            rows: RefCell::default(),
            known: RefCell::default(),
            working: Cell::new(false),
        });
        me.connect();
        me.render();
        git.cx().dialogs.present(NAME, &me.dialog);
        let loading = me.clone();
        relm4::spawn_local(async move { loading.load().await });
        me
    }

    fn connect(self: &Rc<Self>) {
        let start = |button: &gtk::Button, work: fn(Rc<Self>)| {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(me) = weak.upgrade() {
                    work(me);
                }
            });
        };
        start(&self.finish, |me| {
            relm4::spawn_local(async move { me.working(me.go_on()).await });
        });
        start(&self.abort, |me| {
            relm4::spawn_local(async move { me.ask_abort().await });
        });
        start(&self.agent, |me| me.ask_comment());
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local(AGAIN, move || {
            let Some(me) = weak.upgrade() else { return glib::ControlFlow::Break };
            if !me.working.get() && !me.git.is_syncing() {
                relm4::spawn_local(async move { me.load().await });
            }
            glib::ControlFlow::Continue
        });
        let weak = Rc::downgrade(self);
        let news = self.git.cx().events.subscribe(move |news| {
            if matches!(news, News::State(Change::Agent | Change::Vault))
                && let Some(me) = weak.upgrade()
            {
                me.render();
            }
        });
        keep_with(&self.dialog, news);
        // The dialog owns this, and the timer, from here to its end.
        let owned = RefCell::new(Some((self.clone(), timer)));
        self.dialog.connect_closed(move |_| {
            if let Some((_, timer)) = owned.take() {
                timer.remove();
            }
        });
    }

    async fn load(self: &Rc<Self>) {
        let vault = self.vault.clone();
        match self.git.cx().wait(move |s| s.git_conflicts(&vault)).await {
            Ok(list) => {
                if list.is_none() {
                    self.git.no_longer_stopped(&self.vault);
                }
                if let Some(list) = &list {
                    self.git.conflicts_left(&self.vault, list.conflicts.len());
                }
                self.known.replace(Some(list));
            }
            Err(e) => {
                self.known.borrow_mut().get_or_insert(None);
                say(&self.error, &e.message);
            }
        }
        self.list_conflicts();
        self.render();
    }

    /// A conflict that stays keeps its widget, and so what was decided in it.
    fn list_conflicts(self: &Rc<Self>) {
        let known = self.known.borrow();
        let open: &[Conflict] = known.iter().flatten().next().map_or(&[], |l| &l.conflicts);
        let mut old = self.rows.take();
        let mut rows = Vec::new();
        let mut before: Option<gtk::Widget> = None;
        for conflict in open {
            let row = match old.iter().position(|r| r.conflict == *conflict) {
                Some(at) => {
                    let row = old.remove(at);
                    self.list.reorder_child_after(&row.widget, before.as_ref());
                    row
                }
                None => {
                    let widget = self.row(conflict);
                    self.list.insert_child_after(&widget, before.as_ref());
                    Row { conflict: conflict.clone(), widget }
                }
            };
            before = Some(row.widget.clone());
            rows.push(row);
        }
        old.iter().for_each(|gone| self.list.remove(&gone.widget));
        self.rows.replace(rows);
    }

    fn row(self: &Rc<Self>, conflict: &Conflict) -> gtk::Widget {
        let title = gtk::Label::builder()
            .name("conflict-title")
            .label(&conflict.title)
            .css_classes(["title-4"])
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build();
        let kind = paragraph("conflict-kind", "dimmed");
        say(&kind, &conflict_kind(conflict));
        let (mine, theirs) = sides(conflict);
        let buttons = adw::WrapBox::builder().child_spacing(6).line_spacing(6).build();
        for (name, label, resolution) in
            [("conflict-ours", mine, Resolution::Local), ("conflict-theirs", theirs, Resolution::Remote)]
        {
            let button = gtk::Button::builder().name(name).label(label).build();
            let resolve = self.resolver(conflict);
            button.connect_clicked(move |_| resolve(resolution.clone()));
            buttons.append(&button);
        }
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        content.append(&title);
        content.append(&kind);
        content.append(&buttons);
        let resolve = self.resolver(conflict);
        if let Some(diff) = conflict_diff::build(conflict, move |text| resolve(Resolution::Text(text))) {
            content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            content.append(&diff);
        }
        let card = gtk::Box::builder()
            .name("conflict")
            .css_classes(["card"])
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        card.update_property(&[gtk::accessible::Property::Label(&conflict.title)]);
        content.set_hexpand(true);
        card.append(&content);
        card.upcast()
    }

    /// What resolves this conflict.
    fn resolver(self: &Rc<Self>, conflict: &Conflict) -> impl Fn(Resolution) + 'static {
        let (weak, object, kind) = (Rc::downgrade(self), conflict.object.clone(), conflict.kind);
        move |resolution| {
            let Some(me) = weak.upgrade() else { return };
            let object = object.clone();
            relm4::spawn_local(async move {
                let resolving = async {
                    let vault = me.vault.clone();
                    let answer =
                        me.git.cx().wait(move |s| s.git_resolve(&vault, &object, resolution, Some(kind))).await;
                    me.git.files_changed(&me.vault);
                    match answer {
                        Ok(report) if report.remaining.is_empty() => me.go_on().await,
                        other => {
                            me.load().await;
                            other.map(drop)
                        }
                    }
                };
                me.working(resolving).await;
            });
        }
    }

    /// Run one step at a time, and say why it failed.
    async fn working(self: &Rc<Self>, step: impl Future<Output = ServiceResult<()>>) {
        if self.working.replace(true) {
            return;
        }
        say(&self.error, "");
        self.render();
        let answer = step.await;
        self.working.set(false);
        if let Err(e) = answer {
            self.load().await;
            say(&self.error, &e.message);
        }
        self.render();
        if focus_lost(self.git.cx(), NAME) {
            let next: &gtk::Widget =
                if self.list.is_mapped() { self.list.upcast_ref() } else { self.pages.upcast_ref() };
            if !next.child_focus(gtk::DirectionType::TabForward) {
                self.abort.grab_focus();
            }
        }
        self.git.refresh();
    }

    /// Everything is resolved: the sync makes the merge commit and pushes.
    async fn go_on(self: &Rc<Self>) -> ServiceResult<()> {
        self.known.borrow_mut().iter_mut().flatten().for_each(|l| l.conflicts.clear());
        self.list_conflicts();
        self.render();
        let Some(answer) = self.git.call_sync(&self.vault).await else {
            return Err("Another sync is running. Finish this one after it.".into());
        };
        match answer {
            Ok(report @ SyncReport::Merged { .. }) => {
                self.dialog.close();
                self.git.synced(&self.vault, report);
                Ok(())
            }
            Ok(SyncReport::Conflicts { conflicts, .. }) => {
                self.git.set_outcome(&self.vault, Some(Outcome::Conflicts(conflicts.len())));
                self.load().await;
                Ok(())
            }
            Err(e) => {
                self.git.set_outcome(&self.vault, Some(Outcome::Failed(e.message.clone())));
                Err(e)
            }
        }
    }

    async fn ask_abort(self: &Rc<Self>) {
        let question = Question::new("conflicts-abort", "Abort Sync?", "_Abort Sync").destructive().body(
            "The vault goes back to how it was before this sync. What you resolved here is lost; the commits on the \
             remote stay there.",
        );
        if !self.git.cx().dialogs.ask(question).await {
            return;
        }
        let aborting = async {
            let vault = self.vault.clone();
            self.git.cx().wait(move |s| s.git_abort(&vault)).await?;
            let done = "Sync aborted: the vault is as it was before.".to_owned();
            self.git.set_outcome(&self.vault, Some(Outcome::Done(vec![done])));
            self.git.files_changed(&self.vault);
            self.dialog.close();
            Ok(())
        };
        self.working(aborting).await;
    }

    fn open_conflicts(&self) -> Vec<Conflict> {
        self.rows.borrow().iter().map(|r| r.conflict.clone()).collect()
    }

    fn agent_ready(&self) -> bool {
        let state = self.git.cx().state.read();
        state.vault.as_ref() == Some(&self.vault)
            && state.daemon.state == ConnectionState::Connected
            && state.chosen_agent.is_some()
    }

    fn render(&self) {
        let known = self.known.borrow();
        let working = self.working.get();
        let list = known.as_ref().and_then(Option::as_ref);
        let interrupted = list.is_some_and(|l| l.interrupted);
        let open = list.map_or(0, |l| l.conflicts.len());
        let page = match (&*known, open) {
            (None, _) => "loading",
            (Some(Some(_)), 1..) if !interrupted => "list",
            _ => "status",
        };
        self.pages.set_visible_child_name(page);
        let (icon, title, text) = match list {
            None => (icons::SYNC, "No Conflicts", "No sync is stopped on conflicts.".to_owned()),
            Some(_) if interrupted => (
                icons::WARNING,
                "Sync Stopped Half-Way",
                "A step of this sync stopped half-way. Abort the sync to put the vault back as it was before it."
                    .into(),
            ),
            Some(_) if working => (icons::MERGE, "Finishing the Sync", "Making the merge commit and pushing…".into()),
            Some(_) => (icons::SUCCESS, "Every Conflict Is Resolved", String::new()),
        };
        // The status page has no place for the error of the list.
        let error = if page == "status" { self.error.label().to_string() } else { String::new() };
        let text = [text, error].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
        self.status.set_icon_name(Some(icon));
        self.status.set_title(title);
        self.status.set_description(Some(&glib::markup_escape_text(&text)));
        self.finish.set_visible(list.is_some() && !interrupted && open == 0);
        self.finish.set_sensitive(!working);
        if let Some(list) = list {
            say(&self.intro, &conflicts_intro(list.remote_commits, &list.branch));
        }
        self.list.set_sensitive(!working);
        self.bar.set_visible(list.is_some());
        self.bar.set_sensitive(!working);
        self.agent.set_visible(page == "list" && self.agent_ready());
    }

    /// The agent gets every open conflict, and what the person wants of it.
    fn ask_comment(self: &Rc<Self>) {
        let count = self.open_conflicts().len();
        let what = if count == 1 { "this conflict".into() } else { format!("these {count} conflicts") };
        let cancel = gtk::Button::builder().name("conflicts-agent-cancel").label("_Cancel").use_underline(true);
        let cancel = cancel.build();
        let send = gtk::Button::builder()
            .name("conflicts-agent-send")
            .label("_Send")
            .use_underline(true)
            .tooltip_text("Send to Agent (Ctrl+Enter)")
            .css_classes(["suggested-action"])
            .build();
        let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
        header.pack_start(&cancel);
        header.pack_end(&send);
        let input = gtk::TextView::builder()
            .name("conflicts-agent-comment-text")
            .accepts_tab(false)
            .wrap_mode(gtk::WrapMode::WordChar)
            .css_classes(["inline"])
            .top_margin(12)
            .bottom_margin(12)
            .left_margin(12)
            .right_margin(12)
            .build();
        input.update_property(&[gtk::accessible::Property::Label("Comment for the agent")]);
        let field = gtk::ScrolledWindow::builder()
            .child(&input)
            .min_content_height(96)
            .css_classes(["card"])
            .vexpand(true)
            .build();
        let hint = format!(
            "How should the agent merge {what}? This is optional. For example: keep my wording, but take the remote’s \
             new sections."
        );
        let label = paragraph("conflicts-agent-hint", "body");
        say(&label, &hint);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        content.append(&label);
        content.append(&field);
        let view = adw::ToolbarView::builder().content(&content).build();
        view.add_top_bar(&header);
        let dialog =
            adw::Dialog::builder().title("Merge With Agent").content_width(460).child(&view).focus_widget(&input);
        let dialog = dialog.build();
        let weak = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.close();
            }
        });
        let (me, weak, buffer) = (Rc::downgrade(self), dialog.downgrade(), input.buffer());
        let ask = Rc::new(move || {
            let (Some(me), Some(dialog)) = (me.upgrade(), weak.upgrade()) else { return };
            dialog.close();
            me.ask_agent(&buffer.text(&buffer.start_iter(), &buffer.end_iter(), false));
        });
        let press = ask.clone();
        send.connect_clicked(move |_| press());
        let keys = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter);
            if enter && modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                ask();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
        self.git.cx().dialogs.present("conflicts-agent-dialog", &dialog);
    }

    fn ask_agent(&self, comment: &str) {
        let conflicts = self.open_conflicts();
        if conflicts.is_empty() {
            return;
        }
        // A file outside the objects has a path in place of a uuid.
        let is_uuid = |id: &str| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        let context = conflicts
            .iter()
            .filter(|c| is_uuid(&c.object))
            .map(|c| PageRef { path: c.object.clone(), title: c.title.clone(), ..Default::default() })
            .collect();
        let cx = self.git.cx();
        cx.send(AppMsg::ShowPanel(Panel::Agent));
        cx.send(AppMsg::SendToAgent { text: agent_prompt(&conflicts, comment), context });
        say(&self.asked, "Asked the agent to merge. Each conflict it resolves leaves this list.");
    }
}
