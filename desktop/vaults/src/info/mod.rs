//! Vault Info: what a vault holds, how much room it takes, and its git.

mod logic;
mod setup;

use crate::forms;
use crate::names::{count, folder_of};
use crate::vaults::Vaults;
use adw::prelude::*;
use cerbo_core::vault_stats::{CommitBrief, GitSummary, VaultStats};
use cerbo_services::ServiceResult;
use cerbo_ui::widgets::{Check, Form, SizeBar, icon_button};
use cerbo_ui::{AppMsg, Change, GitState, News, icons};
use gtk::glib;
use logic::{Setup, ahead_text, date_text, origin, size_parts, size_text, type_rows};
use relm4::tokio::sync::oneshot;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const NAME: &str = "vault-info-dialog";

struct Info {
    vaults: Vaults,
    vault: String,
    page: adw::PreferencesPage,
    stack: gtk::Stack,
    failure: adw::StatusPage,
    groups: RefCell<Vec<adw::PreferencesGroup>>,
    /// Counts the readings; an old answer must not replace a newer one.
    reading: Cell<u64>,
}

/// Show it until it is closed.
pub async fn show(vaults: &Vaults, vault: String) {
    let cx = vaults.cx();
    let counting = adw::StatusPage::builder().name("vault-info-counting").title("Counting…").build();
    counting.set_paintable(Some(&adw::SpinnerPaintable::new(Some(&counting))));
    counting.add_css_class("compact");
    let failure = adw::StatusPage::builder().name("vault-info-error").title("Vault Cannot Be Read").build();
    failure.set_icon_name(Some(icons::WARNING));
    failure.add_css_class("compact");
    let page = adw::PreferencesPage::new();
    page.set_widget_name("vault-info-scroll-area");
    let stack = gtk::Stack::builder().vhomogeneous(false).build();
    stack.add_named(&counting, Some("counting"));
    stack.add_named(&page, Some("facts"));
    stack.add_named(&failure, Some("failure"));
    let view = adw::ToolbarView::builder().content(&stack).build();
    view.add_top_bar(&adw::HeaderBar::new());
    let dialog = adw::Dialog::builder().title("Vault Info").content_width(520).content_height(640).child(&view).build();

    let me = Rc::new(Info {
        vaults: vaults.clone(),
        vault,
        page,
        stack,
        failure,
        groups: RefCell::default(),
        reading: Cell::new(0),
    });
    me.read();
    let weak = Rc::downgrade(&me);
    let git = RefCell::new(format!("{:?}", cx.state.read().git));
    let _news = cx.events.subscribe(move |news| {
        let Some(me) = weak.upgrade() else { return };
        match news {
            News::State(Change::Vault | Change::Vaults) => me.read(),
            // The status is read every few seconds; the folder is only
            // counted again when something is new.
            News::State(Change::Git) => {
                let now = format!("{:?}", me.vaults.cx().state.read().git);
                if git.replace(now.clone()) != now {
                    me.read();
                }
            }
            _ => {}
        }
    });
    let (tx, rx) = oneshot::channel::<()>();
    let tx = RefCell::new(Some(tx));
    dialog.connect_closed(move |_| drop(tx.take()));
    cx.dialogs.present(NAME, &dialog);
    let _ = rx.await;
}

impl Info {
    fn read(self: &Rc<Self>) {
        self.reading.set(self.reading.get() + 1);
        let (me, reading, vault) = (self.clone(), self.reading.get(), self.vault.clone());
        relm4::spawn_local(async move {
            let stats = me.vaults.cx().wait(move |s| s.vault_info(&vault)).await;
            if me.reading.get() == reading {
                me.fill(stats);
            }
        });
    }

    fn fill(self: &Rc<Self>, stats: ServiceResult<VaultStats>) {
        let stats = match stats {
            Ok(stats) => stats,
            Err(e) => {
                self.failure.set_description(Some(&glib::markup_escape_text(&e.to_string())));
                return self.stack.set_visible_child_name("failure");
            }
        };
        // The person may be somewhere in it: keep the place.
        let focus = self.page.root().and_then(|r| r.focus()).map(|f| f.widget_name());
        for group in self.groups.take() {
            self.page.remove(&group);
        }
        let groups = [self.names(&stats), self.sizes(&stats), self.objects(&stats), self.git(&stats), self.remove()];
        for group in groups {
            self.page.add(&group);
            self.groups.borrow_mut().push(group);
        }
        self.stack.set_visible_child_name("facts");
        let kept =
            focus.is_some_and(|name| name.starts_with("vault-info-") && focus_named(self.page.upcast_ref(), &name));
        if !kept && self.vaults.cx().dialogs.front().as_deref() == Some(NAME) {
            // Without the focus the dialog would not hear Esc.
            focus_named(self.page.upcast_ref(), "vault-info-rename");
        }
    }

    fn names(self: &Rc<Self>, stats: &VaultStats) -> adw::PreferencesGroup {
        let name = self.vaults.vault(&self.vault).map(|v| v.name).unwrap_or_default();
        let group = adw::PreferencesGroup::new();
        let row = forms::text_row("vault-info-name", "Name", &name);
        let rename = suffix(&row, icon_button("vault-info-rename", icons::RENAME, "Rename Vault…"));
        self.on_click(&rename, |me| async move { me.rename().await });
        group.add(&row);
        let row = forms::text_row("vault-info-path", "Folder", &stats.path);
        row.set_tooltip_text(Some(&format!("ID {}", self.vault)));
        let copy = suffix(&row, icon_button("vault-info-copy", icons::COPY, "Copy Path"));
        let (cx, path) = (self.vaults.cx().clone(), stats.path.clone());
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&path);
            cx.toast("Path copied");
        });
        let show = suffix(&row, icon_button("vault-info-show-folder", icons::FOLDER_OPEN, "Show Folder"));
        let (cx, vault) = (self.vaults.cx().clone(), self.vault.clone());
        show.connect_clicked(move |_| cx.send(AppMsg::ShowVaultFolder { vault: Some(vault.clone()) }));
        group.add(&row);
        group
    }

    fn sizes(&self, stats: &VaultStats) -> adw::PreferencesGroup {
        let parts = size_parts(&stats.disk, stats.git.as_ref());
        let whole: u64 = parts.iter().map(|p| p.size).sum();
        let group = adw::PreferencesGroup::builder()
            .name("vault-info-size")
            .title("Size on Disk")
            .description(format!("{} · {}", size_text(whole), count(stats.disk.files as usize, "file")))
            .build();
        let bar = SizeBar::new("vault-info-size");
        bar.set_parts(&parts);
        group.add(bar.widget());
        if stats.git.as_ref().is_some_and(|g| g.submodule) {
            let note = forms::paragraph(
                "vault-info-git-outside",
                "Git history lives outside the vault, in the code project’s repository.",
            );
            note.add_css_class("dimmed");
            note.set_margin_top(6);
            group.add(&note);
        }
        group
    }

    fn objects(&self, stats: &VaultStats) -> adw::PreferencesGroup {
        let group = adw::PreferencesGroup::builder().name("vault-info-objects").title("Objects").build();
        let mut rows = type_rows(&stats.objects.by_type);
        let more = [("In trash", stats.objects.trashed), ("Not downloaded", stats.objects.not_downloaded)];
        rows.extend(more.into_iter().filter(|(_, n)| *n > 0).map(|(what, n)| (what.to_owned(), n)));
        if rows.is_empty() {
            rows.push(("Notes".into(), 0));
        }
        for (what, n) in rows {
            let number = gtk::Label::new(Some(&n.to_string()));
            number.add_css_class("numeric");
            number.add_css_class("dimmed");
            let row = adw::ActionRow::builder().title(what).use_markup(false).focusable(false).build();
            row.add_suffix(&number);
            group.add(&row);
        }
        group
    }

    fn git(self: &Rc<Self>, stats: &VaultStats) -> adw::PreferencesGroup {
        let group = adw::PreferencesGroup::builder().name("vault-info-git").title("Git").build();
        let setup = Setup::of(stats);
        let Some(git) = &stats.git else {
            group.set_description(Some("This vault is not in git."));
            group.add(&self.setup_row("vault-info-enable-git", setup));
            return group;
        };
        let fact = |name: &str, title: &str, text: &str| group.add(&forms::text_row(name, title, text));
        fact("vault-info-branch", "Branch", git.branch.as_deref().unwrap_or("Detached HEAD"));
        fact("vault-info-commits", "Commits", &git.commit_count.to_string());
        if let Some(commit) = &git.last_commit {
            fact("vault-info-last-commit", "Last Commit", &commit_text(commit));
        }
        if let Some(commit) = git.first_commit.as_ref().filter(|_| git.commit_count > 1) {
            fact("vault-info-first-commit", "First Commit", &commit_text(commit));
        }
        if let Some((uncommitted, ahead)) = self.status() {
            fact("vault-info-uncommitted", "Uncommitted", &uncommitted);
            if let Some(ahead) = ahead {
                fact("vault-info-ahead", "Remote", &ahead);
            }
        }
        if git.submodule {
            fact("vault-info-submodule", "Submodule", &git.git_dir);
        }
        self.remotes(&group, git, setup);
        group
    }

    fn remotes(self: &Rc<Self>, group: &adw::PreferencesGroup, git: &GitSummary, setup: Setup) {
        for remote in &git.remotes {
            let row = forms::text_row(&format!("vault-info-{}", remote.name), &remote.name, &remote.url);
            if remote.name == "origin" {
                let change = suffix(&row, icon_button("vault-info-change-remote", icons::EDIT, "Change Remote…"));
                let url = remote.url.clone();
                self.on_click(&change, move |me| {
                    let url = url.clone();
                    async move { setup::ask(&me.vaults, &me.vault, Setup::ChangeRemote, &url).await }
                });
            }
            group.add(&row);
        }
        if origin(git).is_none() {
            if git.remotes.is_empty() {
                group.add(&forms::text_row("vault-info-no-remote", "Remote", "None"));
            }
            group.add(&self.setup_row("vault-info-add-remote", setup));
        }
    }

    fn setup_row(self: &Rc<Self>, name: &str, setup: Setup) -> adw::ButtonRow {
        let row = adw::ButtonRow::builder().name(name).title(format!("{}…", setup.title())).build();
        let weak = Rc::downgrade(self);
        row.connect_activated(move |_| {
            if let Some(me) = weak.upgrade() {
                relm4::spawn_local(async move {
                    if setup::ask(&me.vaults, &me.vault, setup, "").await {
                        me.read();
                    }
                });
            }
        });
        row
    }

    /// What is not committed, and what there is to push and pull. Known only
    /// of the open vault.
    fn status(&self) -> Option<(String, Option<String>)> {
        let state = self.vaults.cx().state.read();
        let GitState::Known(git) = &state.git else { return None };
        if state.vault.as_ref() != Some(&self.vault) {
            return None;
        }
        let changes = git.objects.len() + git.files.len();
        let text = if changes == 0 { "Nothing".into() } else { count(changes, "change") };
        Some((text, ahead_text(git.ahead.unwrap_or_default(), git.behind.unwrap_or_default())))
    }

    fn remove(&self) -> adw::PreferencesGroup {
        let row = adw::ButtonRow::builder().name("vault-info-remove").title("Remove From List…").build();
        let (cx, vault) = (self.vaults.cx().clone(), self.vault.clone());
        row.connect_activated(move |_| {
            // What it shows is about to go.
            cx.dialogs.close(NAME);
            cx.send(AppMsg::AskRemoveVaults { vaults: vec![vault.clone()] });
        });
        let group = adw::PreferencesGroup::new();
        group.add(&row);
        group
    }

    fn on_click<F>(self: &Rc<Self>, button: &gtk::Button, run: impl Fn(Rc<Self>) -> F + 'static)
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                let (work, me) = (run(me.clone()), me);
                relm4::spawn_local(async move {
                    work.await;
                    me.read();
                });
            }
        });
    }

    async fn rename(&self) {
        let Some(vault) = self.vaults.vault(&self.vault) else { return };
        let form = Form::new("vault-rename", "Rename Vault", "_Rename");
        let name = adw::EntryRow::builder().name("vault-rename-name").title("Name").text(&vault.name).build();
        let old = vault.name.clone();
        form.entry(&name, move |text| match text.trim() {
            "" => Check::Missing,
            same if same == old => Check::Missing,
            other if folder_of(other).is_none() => Check::Wrong("The name needs a letter or a digit.".into()),
            _ => Check::Fine,
        });
        // The form lives as long as its dialog, and so does the row.
        let shown = form.clone();
        let describe = move |name: &str| {
            let folder = folder_of(name).unwrap_or_else(|| "….cerbo".into());
            shown.describe(&glib::markup_escape_text(&format!(
                "Its folder becomes {folder}. A vault inside a code project keeps its folder."
            )));
        };
        describe(&vault.name);
        let held = Rc::new(RefCell::new(Some(describe)));
        let mine = held.clone();
        form.dialog().connect_closed(move |_| drop(mine.take()));
        name.connect_changed(move |name| {
            if let Some(describe) = &*held.borrow() {
                describe(&name.text());
            }
        });
        let (vaults, id) = (self.vaults.clone(), self.vault.clone());
        forms::run(self.vaults.cx(), &form, move || {
            let (vaults, id, name) = (vaults.clone(), id.clone(), name.text().trim().to_owned());
            async move {
                vaults.saved(&id).await?;
                let vault = id.clone();
                let done = vaults.cx().wait(move |s| s.vault_rename(&vault, &name)).await;
                vaults.look_for_unfinished(None).await;
                vaults.moved(&id);
                done.map(drop).map_err(|e| e.to_string())
            }
        })
        .await;
    }
}

fn suffix(row: &adw::ActionRow, button: gtk::Button) -> gtk::Button {
    button.set_valign(gtk::Align::Center);
    row.add_suffix(&button);
    button
}

fn commit_text(commit: &CommitBrief) -> String {
    let hash = commit.commit.get(..7).unwrap_or(&commit.commit);
    format!("{hash} {} · {}, {}", commit.subject, commit.author, date_text(&commit.date))
}

fn focus_named(widget: &gtk::Widget, name: &str) -> bool {
    if widget.widget_name() == name && widget.is_focusable() {
        return widget.grab_focus();
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if focus_named(&widget, name) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}
