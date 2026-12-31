//! Showing what a commit, or nobody's commit yet, changed in an object.

use super::Git;
use super::history::{kind_label, short};
use cerbo_services::ServiceResult;
use cerbo_services::daemon::{LogEntry, ObjectChange};
use cerbo_ui::{AppMsg, DiffView, LeaveReason};
use adw::prelude::*;

impl Git {
    /// Show the object before and after `commit`, or its uncommitted changes.
    pub(super) async fn show_change(&self, uuid: &str, title: String, commit: Option<&LogEntry>) -> ServiceResult<()> {
        let Some(vault) = self.vault() else { return Ok(()) };
        let cx = self.cx();
        let stamp = cx.epoch.stamp();
        if commit.is_none() {
            // The diff shows what the person sees.
            cx.leave.run(LeaveReason::OpenOther).await?;
        }
        let (object, id) = (uuid.to_owned(), commit.map(|c| c.commit.clone()));
        let versions = cx.wait(move |s| s.git_object_versions(&vault, &object, id.as_deref())).await?;
        if !cx.epoch.is_current(stamp) {
            return Ok(());
        }
        let label = match commit {
            None => "Uncommitted changes".into(),
            Some(c) if c.subject.is_empty() => format!("Changes in {}", short(&c.commit)),
            Some(c) => format!("Changes in {} · {}", short(&c.commit), c.subject),
        };
        cx.send(AppMsg::ShowDiff(DiffView { uuid: uuid.into(), title, files: versions.files, label }));
        Ok(())
    }
}

/// The title of an object in a commit; its kind when it has none.
pub(super) fn title(object: &ObjectChange) -> String {
    if object.title.is_empty() { kind_label(&object.kind) } else { object.title.clone() }
}

/// The subject of a commit as a row shows it.
pub(super) fn subject(entry: &LogEntry) -> &str {
    if entry.subject.is_empty() { "(no message)" } else { &entry.subject }
}

/// A commit in a list: the subject, and what else is to know about it.
pub(super) fn commit_row(name: &str, entry: &LogEntry, about: &str) -> adw::ExpanderRow {
    adw::ExpanderRow::builder()
        .name(name)
        .use_markup(false)
        .title(subject(entry))
        .subtitle(about)
        .title_lines(2)
        .tooltip_text(format!("{} · {}", short(&entry.commit), entry.date))
        .build()
}

/// The first row of an open commit: its description, its id and `buttons`.
pub(super) fn commit_details(name: &str, entry: &LogEntry, buttons: &[&gtk::Button]) -> gtk::ListBoxRow {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let label = |text: &str, class: &str| {
        gtk::Label::builder()
            .label(text)
            .css_classes([class])
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .selectable(true)
            .build()
    };
    if let Some(body) = entry.body.as_deref().filter(|b| !b.trim().is_empty()) {
        content.append(&label(body.trim(), "body"));
    }
    let id = label(entry.commit.get(..10).unwrap_or(&entry.commit), "monospace");
    id.add_css_class("dim-label");
    id.set_tooltip_text(Some("Commit id"));
    content.append(&id);
    if !buttons.is_empty() {
        let bar = adw::WrapBox::builder().child_spacing(6).line_spacing(6).margin_top(6).build();
        buttons.iter().for_each(|b| bar.append(*b));
        content.append(&bar);
    }
    gtk::ListBoxRow::builder().name(name).activatable(false).selectable(false).child(&content).build()
}
