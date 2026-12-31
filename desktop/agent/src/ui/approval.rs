//! The card of something the agent asks to do.

use super::feed::{Links, Rows};
use super::{column, line, only_class, row, selectable, text};
use crate::logic::feed::{Body, DiffLine, Entry, diff_line};
use crate::logic::permission;
use cerbo_core::rpc::{ApprovalInfo, ApprovalOutcome};
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Lines of one kind that follow each other are one label: a long diff would
/// be thousands of widgets.
fn diff_blocks(diff: &str) -> Vec<(DiffLine, String)> {
    let mut blocks: Vec<(DiffLine, String)> = Vec::new();
    for line in diff.lines() {
        match (diff_line(line), blocks.last_mut()) {
            (kind, Some((last, text))) if kind == *last => {
                text.push('\n');
                text.push_str(line);
            }
            (kind, _) => blocks.push((kind, line.into())),
        }
    }
    blocks
}

fn diff_widget(diff: &str) -> gtk::ScrolledWindow {
    let lines = column("agent-approval-diff-lines", 0);
    for (kind, block) in diff_blocks(diff) {
        let class = match kind {
            DiffLine::Hunk => "diff-hunk",
            DiffLine::Added => "diff-added",
            DiffLine::Removed => "diff-removed",
            DiffLine::Context => "diff-context",
        };
        let label = selectable("agent-approval-diff-block", &block, &["monospace", "caption", class]);
        label.set_wrap(false);
        lines.append(&label);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .name("agent-approval-diff")
        .propagate_natural_height(true)
        .max_content_height(280)
        .child(&lines)
        .build();
    scroll.add_css_class("agent-code");
    scroll.update_property(&[gtk::accessible::Property::Label("Changes")]);
    scroll
}

pub struct ApprovalRow {
    root: gtk::Box,
    result: gtk::Label,
    stale: gtk::Label,
    buttons: gtk::Box,
    asked: ApprovalInfo,
    /// The answer is on its way.
    answering: Rc<Cell<bool>>,
}

impl ApprovalRow {
    pub fn new(asked: &ApprovalInfo, links: &Links) -> Self {
        let root = column("agent-approval-card", 12);
        root.add_css_class("card");
        root.add_css_class("agent-approval");
        root.set_accessible_role(gtk::AccessibleRole::Group);
        let title = permission::heading(asked);
        root.update_property(&[gtk::accessible::Property::Label(&title)]);
        let head = row("agent-approval-head", 12);
        let label = text("agent-approval-title", &title, &["heading"]);
        label.set_hexpand(true);
        let result = line("agent-approval-outcome", "", &["caption-heading"]);
        result.set_valign(gtk::Align::Start);
        head.append(&label);
        head.append(&result);
        root.append(&head);
        let about = if asked.action == "tool" { asked.tool_kind.as_ref() } else { Some(&asked.summary) };
        if let Some(about) = about {
            root.append(&selectable("agent-approval-summary", about, &["dimmed"]));
        }
        if let Some(diff) = asked.diff.as_ref().filter(|d| !d.trim().is_empty()) {
            root.append(&diff_widget(diff));
        }
        let stale = text("agent-approval-stale", "No longer waiting for an answer", &["dimmed"]);
        root.append(&stale);
        let buttons = row("agent-approval-buttons", 6);
        root.append(&buttons);

        let answering = Rc::new(Cell::new(false));
        for (name, label, class, approve) in
            [("agent-reject", "_Reject", None, false), ("agent-approve", "_Approve", Some("suggested-action"), true)]
        {
            let button = gtk::Button::builder().name(name).label(label).use_underline(true).hexpand(true).build();
            class.iter().for_each(|c| button.add_css_class(c));
            let (store, answering, all, id) = (links.store.clone(), answering.clone(), buttons.clone(), asked.id);
            button.connect_clicked(move |_| {
                answering.set(true);
                all.set_sensitive(false);
                let (store, answering, all) = (store.clone(), answering.clone(), all.clone());
                relm4::spawn_local(async move {
                    store.answer(id, approve).await;
                    answering.set(false);
                    all.set_sensitive(true);
                });
            });
            buttons.append(&button);
        }
        Self { root, result, stale, buttons, asked: asked.clone(), answering }
    }
}

const OUTCOMES: [&str; 5] = ["pending", "approved", "rejected", "timed-out", "cancelled"];

impl Rows for ApprovalRow {
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    fn update(&self, entry: &Entry, links: &Links) -> bool {
        let Entry::One(item) = entry else { return false };
        let Body::Approval { info, outcome } = &item.body else { return false };
        if **info != self.asked {
            return false;
        }
        let (words, class) = outcome.map_or(("", "pending"), permission::outcome);
        only_class(&self.root, &OUTCOMES, class);
        self.result.set_visible(outcome.is_some());
        self.result.set_label(words);
        only_class(
            &self.result,
            &["success", "error"],
            match outcome {
                Some(ApprovalOutcome::Approved) => "success",
                Some(ApprovalOutcome::Rejected) => "error",
                _ => "",
            },
        );
        let live = links.is_pending(info.id);
        self.buttons.set_visible(outcome.is_none() && live);
        self.stale.set_visible(outcome.is_none() && !live);
        self.buttons.set_sensitive(!self.answering.get());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_a_kind_stay_together() {
        let blocks = diff_blocks("@@ -1,2 +1,3 @@\n a\n-b\n-c\n+d\n e\n");
        let expected = [
            (DiffLine::Hunk, "@@ -1,2 +1,3 @@"),
            (DiffLine::Context, " a"),
            (DiffLine::Removed, "-b\n-c"),
            (DiffLine::Added, "+d"),
            (DiffLine::Context, " e"),
        ];
        assert_eq!(blocks, expected.map(|(k, t)| (k, t.to_owned())));
    }
}
