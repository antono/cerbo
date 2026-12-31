//! The Commit & Sync dialog: what a commit will be called, a description that
//! an agent may draft, and one button that does what there is to do.

use super::message::{Draft, changed_note, clean_body};
use super::status::{Mode, change_count, mode, status_line};
use super::{Git, identity};
use crate::forms::focus_lost;
use adw::prelude::*;
use cerbo_core::rpc::{AgentKind, CODE_CONFLICT, CODE_TIMED_OUT};
use cerbo_services::daemon::{ConnectionState, DraftRequest};
use cerbo_ui::widgets::keep_with;
use cerbo_ui::{AppMsg, Change, GitState, LeaveReason, News};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const NAME: &str = "commit-dialog";
/// How long the agent has for its draft.
const PATIENCE: Duration = Duration::from_secs(30);

pub(super) fn toggle(git: &Git) {
    let cx = git.cx();
    if cx.dialogs.close(NAME) || !cx.dialogs.close_all() {
        return;
    }
    let problem = match &cx.state.read().git {
        GitState::Known(_) => None,
        GitState::Failed(why) => Some(format!("Git does not answer: {why}")),
        GitState::None | GitState::Unknown => Some("This vault is not in git.".to_owned()),
    };
    match (problem, git.vault()) {
        (None, Some(vault)) => Commit::open(git, vault),
        (Some(problem), _) => cx.toast(problem),
        (None, None) => {}
    }
}

struct Commit {
    git: Git,
    vault: String,
    dialog: adw::Dialog,
    title: adw::WindowTitle,
    primary: gtk::Button,
    spinner: adw::Spinner,
    pages: gtk::Stack,
    nothing: adw::StatusPage,
    vault_info: gtk::Button,
    why: gtk::Label,
    changed: gtk::Label,
    error: gtk::Label,
    subject: gtk::Label,
    body: gtk::TextView,
    placeholder: gtk::Label,
    note: gtk::Label,
    late: gtk::Box,
    only: adw::PreferencesGroup,
    request: RefCell<Option<DraftRequest>>,
    draft: RefCell<Draft>,
    /// A draft that came after the person began to write.
    late_text: RefCell<Option<String>>,
    /// The person typed; a draft does not replace that.
    edited: Cell<bool>,
    /// The text is being set by us.
    filling: Cell<bool>,
    loading: Cell<bool>,
    committing: Cell<bool>,
    narrow: Cell<bool>,
}

/// A paragraph that is hidden until it has something to say.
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

impl Commit {
    fn open(git: &Git, vault: String) {
        let cancel = gtk::Button::builder().name("commit-cancel").label("_Cancel").use_underline(true).build();
        let primary = gtk::Button::builder().name("commit-sync").css_classes(["suggested-action"]).build();
        let spinner = adw::Spinner::builder().visible(false).build();
        let title = adw::WindowTitle::builder().name("commit-status").build();
        let header = adw::HeaderBar::builder()
            .show_start_title_buttons(false)
            .show_end_title_buttons(false)
            .title_widget(&title)
            .build();
        header.pack_start(&cancel);
        header.pack_end(&primary);
        header.pack_end(&spinner);

        let vault_info = gtk::Button::builder()
            .name("commit-vault-info")
            .label("Open Vault _Info")
            .use_underline(true)
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .build();
        let nothing = adw::StatusPage::builder()
            .name("commit-nothing")
            .icon_name(cerbo_ui::icons::COMMIT)
            .title("Nothing to Commit")
            .css_classes(["compact"])
            .child(&vault_info)
            .build();

        let why = paragraph("commit-sync-why", "dimmed");
        why.set_label(
            "Sync moves commits, not loose edits: these changes are committed first, then Cerbo pulls new commits \
             from the remote and pushes yours.",
        );
        let changed = paragraph("commit-changed", "warning");
        let error = paragraph("commit-error", "error");
        error.set_selectable(true);
        for label in [&changed, &error] {
            label.set_accessible_role(gtk::AccessibleRole::Alert);
        }
        let notices = gtk::Box::new(gtk::Orientation::Vertical, 12);
        for label in [&changed, &error, &why] {
            notices.append(label);
        }
        let subject = paragraph("commit-subject", "body");
        subject.set_visible(true);
        subject.set_selectable(true);
        let body = gtk::TextView::builder()
            .name("commit-body")
            .accepts_tab(false)
            .wrap_mode(gtk::WrapMode::WordChar)
            .css_classes(["inline"])
            .top_margin(12)
            .bottom_margin(12)
            .left_margin(12)
            .right_margin(12)
            .build();
        body.update_property(&[gtk::accessible::Property::Label("Description")]);
        let placeholder = paragraph("commit-placeholder", "dimmed");
        placeholder.set_valign(gtk::Align::Start);
        placeholder.set_can_target(false);
        for set in [gtk::Label::set_margin_top, gtk::Label::set_margin_start, gtk::Label::set_margin_end] {
            set(&placeholder, 12);
        }
        let field = gtk::Overlay::builder()
            .child(&gtk::ScrolledWindow::builder().child(&body).min_content_height(110).build())
            .css_classes(["card"])
            .overflow(gtk::Overflow::Hidden)
            .build();
        field.add_overlay(&placeholder);
        let note = paragraph("commit-draft-note", "dimmed");
        let use_draft = gtk::Button::builder().name("commit-use-draft").label("_Use the Draft").use_underline(true);
        let use_draft = use_draft.halign(gtk::Align::Start).build();
        let late = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).visible(false).build();
        let came_late = paragraph("commit-late", "dimmed");
        say(&came_late, "The agent’s draft came after you started writing.");
        late.append(&came_late);
        late.append(&use_draft);
        let description = gtk::Box::new(gtk::Orientation::Vertical, 6);
        description.append(&field);
        description.append(&note);
        description.append(&late);

        let page = adw::PreferencesPage::new();
        let group = |title: &str, child: &gtk::Widget| {
            let group = adw::PreferencesGroup::builder().title(title).build();
            group.add(child);
            page.add(&group);
            group
        };
        let told = group("", notices.upcast_ref());
        let said = [changed.clone(), error.clone(), why.clone()];
        let show_told = move || told.set_visible(said.iter().any(|label| label.get_visible()));
        show_told();
        for label in [&changed, &error, &why] {
            let show_told = show_told.clone();
            label.connect_visible_notify(move |_| show_told());
        }
        group("Subject", subject.upcast_ref());
        group("Description", description.upcast_ref());
        let only = adw::PreferencesGroup::new();
        let commit_only = adw::ButtonRow::builder().name("commit-confirm").title("Commit _Only").use_underline(true);
        let commit_only = commit_only.build();
        only.add(&commit_only);
        page.add(&only);

        let pages = gtk::Stack::new();
        pages.add_named(&adw::Spinner::builder().height_request(32).build(), Some("loading"));
        pages.add_named(&nothing, Some("nothing"));
        pages.add_named(&page, Some("changes"));
        let view = adw::ToolbarView::builder().content(&pages).build();
        view.add_top_bar(&header);
        let dialog = adw::Dialog::builder()
            .title("Commit")
            .content_width(520)
            .content_height(520)
            .width_request(300)
            .height_request(200)
            .child(&view)
            .build();
        let me = Rc::new(Self {
            git: git.clone(),
            vault,
            dialog,
            title,
            primary,
            spinner,
            pages,
            nothing,
            vault_info,
            why,
            changed,
            error,
            subject,
            body,
            placeholder,
            note,
            late,
            only,
            request: RefCell::default(),
            draft: RefCell::new(Draft::Drafting),
            late_text: RefCell::default(),
            edited: Cell::new(false),
            filling: Cell::new(false),
            loading: Cell::new(true),
            committing: Cell::new(false),
            narrow: Cell::new(false),
        });
        me.connect(&cancel, &commit_only, &use_draft);
        me.render();
        git.cx().dialogs.present(NAME, &me.dialog);
        let loading = me.clone();
        relm4::spawn_local(async move { loading.load().await });
    }

    fn connect(self: &Rc<Self>, cancel: &gtk::Button, only: &adw::ButtonRow, use_draft: &gtk::Button) {
        let dialog = self.dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        });
        let on = |run: fn(&Rc<Self>)| {
            let weak = Rc::downgrade(self);
            move || {
                if let Some(me) = weak.upgrade() {
                    run(&me);
                }
            }
        };
        let act = on(Self::act);
        self.primary.connect_clicked(move |_| act());
        let act = on(|me| me.clone().start_commit(false));
        only.connect_activated(move |_| act());
        let act = on(Self::use_draft);
        use_draft.connect_clicked(move |_| act());
        let act = on(|me| {
            let cx = me.git.cx();
            if cx.dialogs.close_all() {
                cx.send(AppMsg::VaultInfo { vault: None });
            }
        });
        self.vault_info.connect_clicked(move |_| act());
        let typed = on(|me| {
            if !me.filling.get() {
                me.edited.set(true);
            }
            me.render();
        });
        self.body.buffer().connect_changed(move |_| typed());

        let keys = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let act = on(Self::act);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter);
            if enter && modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                act();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.dialog.add_controller(keys);

        // A long label leaves no room for the title.
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            480.0,
            adw::LengthUnit::Sp,
        ));
        for (narrows, apply) in [(true, true), (false, false)] {
            let weak = Rc::downgrade(self);
            let run = move |_: &adw::Breakpoint| {
                if let Some(me) = weak.upgrade() {
                    me.narrow.set(narrows);
                    me.render();
                }
            };
            if apply {
                narrow.connect_apply(run)
            } else {
                narrow.connect_unapply(run)
            };
        }
        self.dialog.add_breakpoint(narrow);

        let render = on(|me| me.render());
        let news = self.git.cx().events.subscribe(move |news| {
            if matches!(news, News::State(Change::Git)) {
                render();
            }
        });
        keep_with(&self.dialog, news);
        // The dialog owns this from here to its end.
        let owned = RefCell::new(Some(self.clone()));
        self.dialog.connect_closed(move |_| drop(owned.take()));
    }

    fn mode(&self) -> Mode {
        if self.loading.get() {
            return Mode::Nothing;
        }
        let remote = self.git.status().is_some_and(|s| s.has_remote);
        mode(remote, self.request.borrow().is_some())
    }

    fn text(&self) -> String {
        let buffer = self.body.buffer();
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).into()
    }

    fn render(&self) {
        let mode = self.mode();
        let busy = self.committing.get();
        let syncing = self.git.is_syncing();
        self.title.set_title(match mode {
            // The button says the rest.
            Mode::CommitSync if self.narrow.get() => "Commit",
            Mode::CommitSync => "Commit & Sync",
            Mode::Sync => "Sync",
            Mode::Commit | Mode::Nothing => "Commit",
        });
        let line = self.git.status().map(|s| status_line(&s, chrono::Utc::now()));
        self.title.set_subtitle(line.as_deref().unwrap_or_default());
        let bare = self.text().trim().is_empty();
        let (name, label) = match mode {
            Mode::CommitSync => ("commit-sync", "Commit & Sync"),
            Mode::Sync => ("commit-sync", "Sync"),
            Mode::Commit if bare => ("commit-confirm", "Commit Without Description"),
            Mode::Commit | Mode::Nothing => ("commit-confirm", "Commit"),
        };
        self.primary.set_widget_name(name);
        let short = self.narrow.get() && mode == Mode::Commit;
        self.primary.set_label(if short { "Commit" } else { label });
        self.primary.set_tooltip_text(Some(&format!("{label} (Ctrl+Enter)")));
        self.primary.set_visible(mode != Mode::Nothing);
        self.primary.set_sensitive(!busy && !(syncing && mode != Mode::Commit));
        self.spinner.set_visible(busy);
        self.only.set_visible(mode == Mode::CommitSync);
        self.only.set_sensitive(!busy);
        self.why.set_visible(mode == Mode::CommitSync);
        self.body.set_sensitive(!busy);

        self.vault_info.set_visible(mode == Mode::Nothing);
        self.nothing.set_description(Some(match mode {
            Mode::Sync => "Sync pulls new commits from the remote and pushes yours.",
            _ => "To sync with another device, add a remote in Vault Info.",
        }));
        let failed = self.error.is_visible();
        self.pages.set_visible_child_name(match (self.loading.get(), self.request.borrow().is_some()) {
            (true, _) => "loading",
            (false, false) if !failed && !self.changed.is_visible() => "nothing",
            _ => "changes",
        });
        if let Some(request) = &*self.request.borrow() {
            self.subject.set_label(&request.subject);
        }
        let draft = self.draft.borrow();
        self.placeholder.set_visible(self.text().is_empty());
        self.placeholder.set_label(match *draft {
            Draft::Drafting => "Waiting for the agent’s draft… or write your own",
            _ => "What changed and why (optional)",
        });
        say(&self.note, &draft.note());
        self.late.set_visible(self.late_text.borrow().is_some());
    }

    fn fill(&self, text: &str) {
        self.filling.set(true);
        self.body.buffer().set_text(text);
        self.filling.set(false);
        self.edited.set(false);
        self.render();
    }

    fn use_draft(self: &Rc<Self>) {
        if let Some(text) = self.late_text.take() {
            self.fill(&text);
        }
    }

    fn fail(&self, text: &str) {
        say(&self.error, text);
        self.render();
    }

    async fn load(self: &Rc<Self>) {
        let cx = self.git.cx();
        // What is typed but not saved yet belongs to the commit.
        let saved = cx.leave.run(LeaveReason::OpenOther).await;
        let vault = self.vault.clone();
        let answer = cx.wait(move |s| s.git_draft_request(&vault)).await;
        self.loading.set(false);
        match (saved, answer) {
            (_, Err(e)) => self.fail(&e.to_string()),
            (Err(e), Ok(request)) => {
                self.request.replace(request);
                self.fail(&e);
            }
            (Ok(()), Ok(request)) => {
                self.request.replace(request);
            }
        }
        self.render();
        self.git.refresh();
        let Some(prompt) = self.request.borrow().as_ref().map(|r| r.prompt.clone()) else { return };
        self.body.grab_focus();
        let Some(agent) = self.agent().await else {
            self.draft.replace(Draft::NoAgent);
            return self.render();
        };
        let vault = self.vault.clone();
        let asked = Box::pin(cx.wait(move |s| s.git_draft_body(&vault, agent, &prompt)));
        let (draft, text) = match glib::future_with_timeout(PATIENCE, asked).await {
            Err(_) => (Draft::TimedOut, None),
            Ok(Err(e)) if e.is(CODE_TIMED_OUT) => (Draft::TimedOut, None),
            Ok(Err(e)) => (Draft::Failed(e.message), None),
            Ok(Ok(body)) => (Draft::Drafted, Some(clean_body(&body))),
        };
        self.draft.replace(draft);
        match text {
            Some(text) if self.edited.get() && !self.text().trim().is_empty() => {
                self.late_text.replace(Some(text));
                self.render();
            }
            Some(text) => self.fill(&text),
            None => self.render(),
        }
    }

    /// Who drafts. Right after the start the daemon is connected, but it is
    /// not known yet which agents there are.
    async fn agent(&self) -> Option<AgentKind> {
        let cx = self.git.cx();
        let connected = || cx.services.daemon_status().state == ConnectionState::Connected;
        for _ in 0..50 {
            if !connected() || !cx.state.read().agents.is_empty() {
                break;
            }
            glib::timeout_future(Duration::from_millis(100)).await;
        }
        let agent = cx.state.read().chosen_agent;
        agent.filter(|_| connected())
    }

    /// What the button at the top and Ctrl+Enter do.
    fn act(self: &Rc<Self>) {
        match self.mode() {
            Mode::CommitSync => self.clone().start_commit(true),
            Mode::Commit => self.clone().start_commit(false),
            Mode::Sync if !self.git.is_syncing() => {
                self.dialog.close();
                self.git.sync(self.vault.clone());
            }
            Mode::Sync | Mode::Nothing => {}
        }
    }

    fn start_commit(self: Rc<Self>, then_sync: bool) {
        if self.committing.replace(true) {
            return;
        }
        say(&self.error, "");
        say(&self.changed, "");
        self.render();
        relm4::spawn_local(async move {
            self.commit(then_sync).await;
            self.committing.set(false);
            self.render();
            if focus_lost(self.git.cx(), NAME) && !(self.body.is_mapped() && self.body.grab_focus()) {
                self.vault_info.grab_focus();
            }
        });
    }

    async fn commit(&self, then_sync: bool) {
        let cx = self.git.cx();
        let Some(expected) = self.request.borrow().as_ref().map(|r| r.fingerprint.clone()) else { return };
        if !identity::ensure(cx, "commit", "Commit").await {
            return;
        }
        if let Err(e) = cx.leave.run(LeaveReason::OpenOther).await {
            return self.fail(&e);
        }
        let (vault, body) = (self.vault.clone(), clean_body(&self.text()));
        match cx.wait(move |s| s.git_commit(&vault, Some(&body), Some(&expected))).await {
            Ok(_) => {
                self.git.refreshed().await;
                self.dialog.close();
                if then_sync {
                    // What the sync does shows in its notice.
                    self.git.sync(self.vault.clone());
                } else {
                    cx.toast("Changes committed");
                }
            }
            Err(e) if e.is(CODE_CONFLICT) => self.load_again().await,
            Err(e) => self.fail(&e.to_string()),
        }
    }

    /// The vault changed under the dialog: show what there is now, instead of
    /// committing it under a message for something else.
    async fn load_again(&self) {
        let vault = self.vault.clone();
        match self.git.cx().wait(move |s| s.git_draft_request(&vault)).await {
            Ok(after) => {
                let before = self.request.replace(after);
                if let Some(before) = before {
                    say(&self.changed, &changed_note(&before, self.request.borrow().as_ref()));
                }
            }
            Err(e) => self.fail(&e.to_string()),
        }
        self.git.refresh();
        self.render();
    }
}

impl Git {
    /// Sync needs the changes committed first; the dialog says so and does
    /// both.
    pub(super) fn commit_and_sync(&self, vault: &str) {
        self.dismiss_notice(vault);
        if self.cx().dialogs.close_all() {
            toggle(self);
        }
    }

    /// Whether `vault` is open and has changes to commit.
    pub(super) fn has_changes(&self, vault: &str) -> bool {
        self.is_open(vault) && self.status().is_some_and(|s| change_count(&s) > 0)
    }
}
