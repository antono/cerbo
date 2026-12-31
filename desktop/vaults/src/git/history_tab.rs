//! The History tab: the commits that changed the open object.

use super::Git;
use super::history::{OF_OBJECT, changes, rename, short, when, who};
use super::versions::{commit_details, commit_row};
use adw::prelude::*;
use cerbo_core::object::ObjectType;
use cerbo_services::ServiceError;
use cerbo_services::daemon::{LogEntry, ObjectChange};
use cerbo_ui::widgets::keep_with;
use cerbo_ui::{AppMsg, Change, GitState, LeaveReason, News, Panel, Question, icons};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The object, and what the git status says: another commit, a sync.
#[derive(PartialEq, Clone)]
struct Key {
    vault: String,
    uuid: String,
    head: Option<String>,
    branch: Option<String>,
    counts: (Option<usize>, Option<usize>),
}

struct View {
    git: Git,
    uncommitted: adw::ActionRow,
    pending: gtk::ListBox,
    note: gtk::Label,
    list: gtk::ListBox,
    limit: gtk::Label,
    read: RefCell<Option<Key>>,
    rows: RefCell<Vec<(String, adw::ExpanderRow)>>,
    /// A preview or a restore runs.
    busy: Cell<bool>,
}

pub(super) fn build(git: &Git) -> gtk::Widget {
    let boxed = |name: &str| {
        gtk::ListBox::builder().name(name).selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build()
    };
    let label = |name: &str| {
        gtk::Label::builder()
            .name(name)
            .css_classes(["dim-label"])
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .visible(false)
            .build()
    };
    let me = Rc::new(View {
        git: git.clone(),
        uncommitted: adw::ActionRow::builder().name("history-uncommitted").use_markup(false).build(),
        pending: boxed("history-pending"),
        note: label("history-note"),
        list: boxed("history-list"),
        limit: label("history-limit"),
        read: RefCell::default(),
        rows: RefCell::default(),
        busy: Cell::new(false),
    });
    me.limit.set_label(&format!("Showing the latest {OF_OBJECT} commits."));
    let mark = gtk::Image::from_icon_name(icons::EDIT);
    me.uncommitted.add_prefix(&mark);
    me.pending.append(&me.uncommitted);
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    for set in [
        gtk::Box::set_margin_top,
        gtk::Box::set_margin_bottom,
        gtk::Box::set_margin_start,
        gtk::Box::set_margin_end,
    ] {
        set(&content, 12);
    }
    for part in [
        me.pending.upcast_ref::<gtk::Widget>(),
        me.note.upcast_ref(),
        me.list.upcast_ref(),
        me.limit.upcast_ref(),
    ] {
        content.append(part);
    }
    let root = gtk::ScrolledWindow::builder()
        .name("history-panel")
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    let news = git.cx().events.subscribe(move |news| {
        use Change::{Git, Layout, Lists, Main, Vault};
        if matches!(news, News::State(Vault | Main | Git | Layout | Lists)) {
            me.update();
        }
    });
    keep_with(&root, news);
    root.upcast()
}

impl View {
    /// Bring the tab up to date while it is shown.
    fn update(self: &Rc<Self>) {
        let state = self.git.cx().state.read();
        if !state.right_shown || state.panel() != Some(Panel::History) {
            return;
        }
        let (Some(vault), Some(uuid)) = (state.vault.clone(), state.open_uuid().map(str::to_owned)) else { return };
        let git = state.git.clone();
        drop(state);
        let status = match git {
            GitState::Known(status) => status,
            GitState::Unknown => return self.clear("Loading…"),
            GitState::None => return self.clear("This vault is not in git, so it keeps no history."),
            GitState::Failed(why) => return self.clear(&why),
        };
        let mine = status.objects.iter().find(|o| o.uuid.eq_ignore_ascii_case(&uuid));
        self.pending.set_visible(mine.is_some());
        if let Some(mine) = mine {
            self.uncommitted.set_title("Uncommitted");
            self.uncommitted.set_subtitle(&changes(mine));
        }
        let key =
            Key { vault, uuid, head: status.head, branch: status.branch, counts: (status.ahead, status.behind) };
        let before = self.read.replace(Some(key.clone()));
        if before.as_ref() == Some(&key) {
            return;
        }
        if before.is_none_or(|b| (b.vault, b.uuid) != (key.vault.clone(), key.uuid.clone())) {
            self.empty();
            self.say("Loading…");
        }
        let (me, vault, uuid) = (self.clone(), key.vault.clone(), key.uuid.clone());
        self.git.cx().ask(
            move |s| s.git_log(&vault, Some(&uuid), Some(OF_OBJECT)),
            move |answer| {
                if me.read.borrow().as_ref() != Some(&key) {
                    return;
                }
                match answer {
                    Ok(entries) => me.show(&key.uuid, entries),
                    Err(e) => me.clear(&e.message),
                }
            },
        );
    }

    fn say(&self, text: &str) {
        self.note.set_label(text);
        self.note.set_visible(!text.is_empty());
    }

    fn empty(&self) {
        self.rows.take();
        self.list.remove_all();
        self.list.set_visible(false);
        self.limit.set_visible(false);
    }

    /// Only a text; read again with the next news.
    fn clear(&self, text: &str) {
        self.read.replace(None);
        self.pending.set_visible(false);
        self.empty();
        self.say(text);
    }

    fn type_of(&self, uuid: &str) -> Option<ObjectType> {
        self.git.cx().state.read().object(uuid).map(|o| o.object_type)
    }

    fn show(self: &Rc<Self>, uuid: &str, entries: Vec<LogEntry>) {
        let open: Vec<String> =
            self.rows.borrow().iter().filter(|(_, row)| row.is_expanded()).map(|(id, _)| id.clone()).collect();
        self.empty();
        let kind = self.type_of(uuid);
        if entries.is_empty() {
            let what = kind.map_or_else(|| "object".into(), |t| t.label().to_lowercase());
            return self.say(&format!("No commits have changed this {what} yet."));
        }
        self.say("");
        self.list.set_visible(true);
        self.limit.set_visible(entries.len() >= OF_OBJECT);
        let now = chrono::Utc::now();
        for entry in entries {
            let mut about = format!("{} · {}", who(&entry, uuid), when(entry.time, now));
            if !entry.changes.is_empty() {
                about += &format!(" · {}", entry.changes.join(", "));
            }
            if let Some(titles) = rename(&entry, uuid) {
                about += &format!("\n{titles}");
            }
            let row = commit_row("history-entry", &entry, &about);
            row.set_subtitle_lines(3);
            let restore = gtk::Button::builder().name("history-restore").label("Restore").build();
            restore.set_tooltip_text(Some("Bring this version back as a new commit"));
            let me = Rc::downgrade(self);
            let (object, commit) = (uuid.to_owned(), entry.commit.clone());
            restore.connect_clicked(move |_| {
                let (Some(me), object, commit) = (me.upgrade(), object.clone(), commit.clone()) else { return };
                relm4::spawn_local(async move { me.restore(object, commit).await });
            });
            // A file is no text to compare.
            let details = if kind.is_none_or(|t| t.diffable()) {
                let preview = gtk::Button::builder().name("history-preview").label("Preview").build();
                preview.set_tooltip_text(Some("Show what this commit changed"));
                let (me, object, entry) = (Rc::downgrade(self), uuid.to_owned(), entry.clone());
                let shown = entry.clone();
                preview.connect_clicked(move |_| {
                    if let Some(me) = me.upgrade() {
                        me.preview(&object, shown.clone());
                    }
                });
                commit_details("history-body", &entry, &[&preview, &restore])
            } else {
                commit_details("history-body", &entry, &[&restore])
            };
            row.add_row(&details);
            row.set_expanded(open.contains(&entry.commit));
            self.list.append(&row);
            self.rows.borrow_mut().push((entry.commit, row));
        }
    }

    fn preview(self: &Rc<Self>, uuid: &str, entry: LogEntry) {
        if self.busy.replace(true) {
            return;
        }
        let title = self.git.cx().state.read().title(uuid).unwrap_or_default().to_owned();
        let (me, uuid) = (self.clone(), uuid.to_owned());
        relm4::spawn_local(async move {
            let shown = me.git.show_change(&uuid, title, Some(&entry)).await;
            me.busy.set(false);
            match shown {
                Ok(()) => me.git.cx().send(AppMsg::CloseDrawers),
                Err(e) => me.git.cx().failed("show the changes", &e),
            }
        });
    }

    async fn restore(&self, uuid: String, commit: String) {
        if self.busy.replace(true) {
            return;
        }
        let result = self.restore_now(&uuid, &commit).await;
        self.busy.set(false);
        if let Err(e) = result {
            self.git.cx().failed("restore the version", &e);
        }
    }

    async fn restore_now(&self, uuid: &str, commit: &str) -> Result<(), ServiceError> {
        let cx = self.git.cx();
        let Some(vault) = self.git.vault() else { return Ok(()) };
        cx.leave.run(LeaveReason::OpenOther).await?;
        self.git.refreshed().await;
        let status = self.git.status();
        let mine: Option<ObjectChange> =
            status.and_then(|s| s.objects.into_iter().find(|o| o.uuid.eq_ignore_ascii_case(uuid)));
        if mine.is_some() {
            let what = self.type_of(uuid).map_or_else(|| "object".into(), |t| t.label().to_lowercase());
            let question = Question::new("history-restore", "Restore This Version?", "Replace and Restore")
                .destructive()
                .body(format!(
                    "The {what} has uncommitted changes. Restoring {} replaces them with the {what} as that commit \
                     left it, and commits it as a new commit. Committed history stays.",
                    short(commit)
                ));
            if !cx.dialogs.ask(question).await {
                return Ok(());
            }
        }
        if !self.git.is_open(&vault) {
            return Ok(());
        }
        let (id, object, version) = (vault.clone(), uuid.to_owned(), commit.to_owned());
        cx.wait(move |s| s.git_restore(&id, &object, &version)).await?;
        if self.git.is_open(&vault) {
            self.git.files_changed(&vault);
            cx.send(AppMsg::open(uuid));
            if cx.state.read().page() == Some(uuid) {
                cx.send(AppMsg::ReloadPage { uuid: uuid.into() });
            }
            self.git.refreshed().await;
            cx.toast(format!("Restored from {}", short(commit)));
        }
        Ok(())
    }
}
