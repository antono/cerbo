//! The vault history: what is not committed yet, then every commit.

use super::Git;
use super::history::{
    PAGE, can_diff, can_discard, can_preview, changes, discard_plan, kind_label, kind_type, may_have_more, next_limit,
    when, who,
};
use super::versions::{commit_details, commit_row, title};
use adw::prelude::*;
use cerbo_services::ServiceError;
use cerbo_services::daemon::{CommitDetails, FileChange, LogEntry, ObjectChange};
use cerbo_ui::widgets::{icon_button, keep_with};
use cerbo_ui::{AppMsg, Change, LeaveReason, MainView, News, Question, icons};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the commits were read for: vault, HEAD, branch and how many.
type Key = (String, Option<String>, Option<String>, usize);

struct View {
    git: Git,
    scroll: gtk::ScrolledWindow,
    changes: gtk::ListBox,
    clean: gtk::Label,
    commits: gtk::ListBox,
    note: gtk::Label,
    more: gtk::Button,
    limit: Cell<usize>,
    read: RefCell<Option<Key>>,
    /// The changes that are listed.
    listed: RefCell<Option<(Vec<ObjectChange>, Vec<FileChange>)>>,
    rows: RefCell<Vec<Commit>>,
    /// The buttons that open an object, by its uuid.
    links: RefCell<Vec<(String, glib::WeakRef<gtk::Button>)>>,
    /// A diff or a discard runs.
    busy: Cell<bool>,
}

struct Commit {
    entry: LogEntry,
    row: adw::ExpanderRow,
}

fn section(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).css_classes(["title-4"]).xalign(0.0).build()
}

fn note(name: &str, text: &str) -> gtk::Label {
    gtk::Label::builder()
        .name(name)
        .label(text)
        .css_classes(["dim-label"])
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

fn boxed(name: &str) -> gtk::ListBox {
    gtk::ListBox::builder().name(name).selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build()
}

pub(super) fn build(git: &Git) -> (gtk::Widget, gtk::Button) {
    let cx = git.cx();
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    let clamp = adw::Clamp::builder().maximum_size(720).child(&content).build();
    for set in [
        adw::Clamp::set_margin_top,
        adw::Clamp::set_margin_bottom,
        adw::Clamp::set_margin_start,
        adw::Clamp::set_margin_end,
    ] {
        set(&clamp, 18);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .name("vault-history")
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&clamp)
        .build();
    let close = icon_button("vault-history-close", icons::CLOSE, "Close Vault History");
    let sender = cx.clone();
    close.connect_clicked(move |_| sender.send(AppMsg::CloseOverlay));
    let commits_section = section("Commits");
    commits_section.set_margin_top(12);
    let me = Rc::new(View {
        git: git.clone(),
        scroll: scroll.clone(),
        changes: boxed("vault-history-uncommitted"),
        clean: note("vault-history-clean", "No uncommitted changes."),
        commits: boxed("vault-history-commits"),
        note: note("vault-history-note", ""),
        more: gtk::Button::builder()
            .name("vault-history-more")
            .label("Show _More")
            .use_underline(true)
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .visible(false)
            .build(),
        limit: Cell::new(PAGE),
        read: RefCell::default(),
        listed: RefCell::default(),
        rows: RefCell::default(),
        links: RefCell::default(),
        busy: Cell::new(false),
    });
    for part in [
        section("Uncommitted Changes").upcast_ref::<gtk::Widget>(),
        me.clean.upcast_ref(),
        me.changes.upcast_ref(),
        commits_section.upcast_ref(),
        me.note.upcast_ref(),
        me.commits.upcast_ref(),
        me.more.upcast_ref(),
    ] {
        content.append(part);
    }
    let weak = Rc::downgrade(&me);
    me.more.connect_clicked(move |_| {
        if let Some(me) = weak.upgrade() {
            me.limit.set(next_limit(me.limit.get()));
            me.update();
        }
    });
    let news = cx.events.subscribe(move |news| {
        if let News::State(Change::Vault) = news {
            me.forget();
        }
        if matches!(news, News::State(Change::Vault | Change::Main | Change::Git | Change::Lists)) {
            me.update();
        }
    });
    keep_with(&scroll, news);
    (scroll.upcast(), close)
}

impl View {
    fn forget(&self) {
        self.limit.set(PAGE);
        self.read.replace(None);
        self.listed.replace(None);
        self.rows.take();
        self.commits.remove_all();
        self.changes.remove_all();
        self.scroll.vadjustment().set_value(0.0);
    }

    /// Bring the view up to date while it is shown.
    fn update(self: &Rc<Self>) {
        if self.git.cx().state.read().main_view() != MainView::History {
            return;
        }
        let (Some(vault), Some(status)) = (self.git.vault(), self.git.status()) else {
            self.changes.set_visible(false);
            self.clean.set_visible(false);
            self.commits.set_visible(false);
            self.note.set_visible(true);
            return self.note.set_label("This vault is not in git, so it keeps no history.");
        };
        let now = (status.objects, status.files);
        if self.listed.borrow().as_ref() != Some(&now) {
            self.list_changes(&now.0, &now.1);
            self.listed.replace(Some(now));
        }
        self.update_links();
        let key = (vault.clone(), status.head, status.branch, self.limit.get());
        if self.read.borrow().as_ref() == Some(&key) {
            return;
        }
        self.read.replace(Some(key.clone()));
        self.more.set_sensitive(false);
        if self.rows.borrow().is_empty() {
            self.note.set_visible(true);
            self.note.set_label("Loading…");
        }
        let (me, limit) = (self.clone(), key.3);
        self.git.cx().ask(
            move |s| s.git_log(&vault, None, Some(limit)),
            move |answer| {
                if me.read.borrow().as_ref() != Some(&key) {
                    return;
                }
                me.more.set_sensitive(true);
                match answer {
                    Ok(entries) => me.list_commits(entries, limit),
                    Err(e) => {
                        // Asked again with the next news.
                        me.read.replace(None);
                        me.note.set_visible(true);
                        me.note.set_label(&e.message);
                    }
                }
            },
        );
    }

    // ── What is not committed ──────────────────────────────────────────────

    fn list_changes(self: &Rc<Self>, objects: &[ObjectChange], files: &[FileChange]) {
        self.changes.remove_all();
        let clean = objects.is_empty() && files.is_empty();
        self.clean.set_visible(clean);
        self.changes.set_visible(!clean);
        for object in objects {
            let row = object_row("vault-history-object", object);
            if can_diff(object) {
                let button = icon_button("vault-history-diff", icons::COMPARE, "View Changes");
                button.set_valign(gtk::Align::Center);
                let (me, object) = (Rc::downgrade(self), object.clone());
                button.connect_clicked(move |_| {
                    if let Some(me) = me.upgrade() {
                        me.show_change(&object, None);
                    }
                });
                row.add_suffix(&button);
            }
            if can_discard(object) {
                let button = icon_button("vault-history-discard", icons::RESTORE, "Discard Changes…");
                button.set_valign(gtk::Align::Center);
                let (me, object) = (Rc::downgrade(self), object.clone());
                button.connect_clicked(move |_| {
                    let (Some(me), object) = (me.upgrade(), object.clone()) else { return };
                    relm4::spawn_local(async move { me.discard(object).await });
                });
                row.add_suffix(&button);
            }
            self.changes.append(&row);
        }
        for file in files {
            self.changes.append(&file_row("vault-history-file", file));
        }
    }

    fn show_change(self: &Rc<Self>, object: &ObjectChange, commit: Option<LogEntry>) {
        if self.busy.replace(true) {
            return;
        }
        let (me, object) = (self.clone(), object.clone());
        relm4::spawn_local(async move {
            let shown = me.git.show_change(&object.uuid, title(&object), commit.as_ref()).await;
            me.busy.set(false);
            if let Err(e) = shown {
                me.git.cx().failed("show the changes", &e);
            }
        });
    }

    async fn discard(&self, object: ObjectChange) {
        let cx = self.git.cx();
        let name = if object.title.is_empty() { "This Object".into() } else { format!("“{}”", object.title) };
        let (text, button) = discard_plan(&object);
        let question = Question::new("vault-history-discard", format!("Discard Changes to {name}?"), button);
        let Some(vault) = self.git.vault() else { return };
        if !cx.dialogs.ask(question.body(text).destructive()).await || self.busy.replace(true) {
            return;
        }
        let result = self.discard_now(&vault, &object).await;
        self.busy.set(false);
        if let Err(e) = result {
            cx.failed("discard the changes", &e);
        }
    }

    async fn discard_now(&self, vault: &str, object: &ObjectChange) -> Result<(), ServiceError> {
        let cx = self.git.cx();
        // A save that comes later would bring the change back.
        cx.leave.run(LeaveReason::OpenOther).await?;
        let (id, uuid) = (vault.to_owned(), object.uuid.clone());
        let done = cx.wait(move |s| s.git_discard(&id, &uuid)).await?;
        if self.git.is_open(vault) {
            self.git.files_changed(vault);
            let open = cx.state.read().page() == Some(object.uuid.as_str());
            if open && done != "trashed" {
                cx.send(AppMsg::ReloadPage { uuid: object.uuid.clone() });
            }
            self.git.refreshed().await;
        }
        Ok(())
    }

    // ── Commits ────────────────────────────────────────────────────────────

    fn list_commits(self: &Rc<Self>, entries: Vec<LogEntry>, limit: usize) {
        let now = chrono::Utc::now();
        self.note.set_visible(entries.is_empty());
        self.note.set_label("No commits yet.");
        self.commits.set_visible(!entries.is_empty());
        self.more.set_visible(may_have_more(entries.len(), limit));
        // A commit never changes, so its row stays as it is, open or not.
        let mut old = self.rows.take();
        let mut rows = Vec::with_capacity(entries.len());
        for (at, entry) in entries.into_iter().enumerate() {
            let about = format!("{} · {}", who(&entry, ""), when(entry.time, now));
            let known = old.iter().position(|c| c.entry.commit == entry.commit).map(|i| old.remove(i));
            let commit = known.unwrap_or_else(|| self.commit(entry));
            commit.row.set_subtitle(&about);
            if commit.row.index() != at as i32 {
                if commit.row.parent().is_some() {
                    self.commits.remove(&commit.row);
                }
                self.commits.insert(&commit.row, at as i32);
            }
            rows.push(commit);
        }
        old.iter().for_each(|gone| self.commits.remove(&gone.row));
        self.rows.replace(rows);
        self.update_links();
    }

    fn commit(self: &Rc<Self>, entry: LogEntry) -> Commit {
        let row = commit_row("vault-history-commit", &entry, "");
        let loaded = Cell::new(false);
        let (weak, opened) = (Rc::downgrade(self), entry.clone());
        row.connect_expanded_notify(move |row| {
            let Some(me) = weak.upgrade().filter(|_| row.is_expanded()) else { return };
            for other in me.rows.borrow().iter().filter(|c| c.entry.commit != opened.commit) {
                other.row.set_expanded(false);
            }
            if !loaded.replace(true) {
                me.fill(row, &opened);
            }
        });
        Commit { entry, row }
    }

    /// The rows of an open commit.
    fn fill(self: &Rc<Self>, row: &adw::ExpanderRow, entry: &LogEntry) {
        let Some(vault) = self.git.vault() else { return };
        row.add_row(&commit_details("vault-history-commit-body", entry, &[]));
        let waiting = adw::ActionRow::builder().title("Loading…").css_classes(["dim-label"]).build();
        row.add_row(&waiting);
        let (weak, row, entry, id) = (Rc::downgrade(self), row.clone(), entry.clone(), entry.commit.clone());
        self.git.cx().ask(
            move |s| s.git_show(&vault, &id),
            move |answer| {
                let Some(me) = weak.upgrade() else { return };
                match answer {
                    Ok(CommitDetails { objects, files, .. }) => {
                        row.remove(&waiting);
                        if objects.is_empty() && files.is_empty() {
                            row.add_row(
                                &adw::ActionRow::builder()
                                    .name("vault-history-commit-empty")
                                    .title("This commit changed no vault objects.")
                                    .css_classes(["dim-label"])
                                    .build(),
                            );
                        }
                        for object in &objects {
                            row.add_row(&me.changed_object(object, &entry));
                        }
                        for file in &files {
                            row.add_row(&file_row("vault-history-commit-file", file));
                        }
                        me.update_links();
                    }
                    Err(e) => waiting.set_title(&glib::markup_escape_text(&e.message)),
                }
            },
        );
    }

    fn changed_object(self: &Rc<Self>, object: &ObjectChange, entry: &LogEntry) -> adw::ActionRow {
        let row = object_row("vault-history-commit-object", object);
        if can_preview(object) {
            let button = icon_button("vault-history-preview", icons::COMPARE, "View Changes");
            button.set_valign(gtk::Align::Center);
            let (me, object, entry) = (Rc::downgrade(self), object.clone(), entry.clone());
            button.connect_clicked(move |_| {
                if let Some(me) = me.upgrade() {
                    me.show_change(&object, Some(entry.clone()));
                }
            });
            row.add_suffix(&button);
        }
        let open = icon_button("object-row-open", icons::EXPAND, "Open");
        open.set_valign(gtk::Align::Center);
        let (cx, uuid) = (self.git.cx().clone(), object.uuid.clone());
        open.connect_clicked(move |_| cx.send(AppMsg::open(uuid.clone())));
        row.add_suffix(&open);
        row.set_activatable_widget(Some(&open));
        self.links.borrow_mut().push((object.uuid.clone(), open.downgrade()));
        row
    }

    /// An object can be opened only while the vault has it.
    fn update_links(&self) {
        let state = self.git.cx().state.read();
        self.links.borrow_mut().retain(|(uuid, open)| {
            let Some(open) = open.upgrade() else { return false };
            open.set_visible(state.object(uuid).is_some());
            true
        });
    }
}

fn object_row(name: &str, object: &ObjectChange) -> adw::ActionRow {
    let icon = kind_type(&object.kind).map_or(icons::NOTE, |t| icons::of_object(t, Some(&object.title)));
    let title = if object.title.is_empty() { "(untitled)" } else { &object.title };
    let row = adw::ActionRow::builder()
        .name(name)
        .use_markup(false)
        .title(title)
        .title_lines(2)
        .subtitle(format!("{} · {}", kind_label(&object.kind), changes(object)))
        .build();
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    row
}

fn file_row(name: &str, file: &FileChange) -> adw::ActionRow {
    let change = if file.change.is_empty() { "changed" } else { &file.change };
    let row = adw::ActionRow::builder()
        .name(name)
        .use_markup(false)
        .title(&file.path)
        .title_lines(2)
        .subtitle(format!("File · {change}"))
        .build();
    row.add_prefix(&gtk::Image::from_icon_name(icons::NOTE));
    row
}
