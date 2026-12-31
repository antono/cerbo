//! The question before the end. It is asked only when something would be lost:
//! temporary objects, which the person can still save from here.

use adw::prelude::*;
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_services::daemon::ConnectionState;
use cerbo_services::{ServiceResult, Services};
use cerbo_ui::{AppMsg, AreaCx, Question, icons};
use gtk::glib;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// How long the daemon may take to name them. One that hangs must not keep the
/// app from quitting, without a word, for the minute a call can take.
const ANSWER: Duration = Duration::from_secs(2);

/// Frames after which a new dialog has chosen its focus; it does in the second.
const FOCUS_SET: u32 = 6;

/// A temporary object, of any vault.
#[derive(Debug, Clone, PartialEq)]
struct Unsaved {
    vault: String,
    /// The vault's name, when it is not the open one.
    elsewhere: Option<String>,
    object: ObjectEntry,
}

fn kind(object_type: ObjectType) -> &'static str {
    match object_type {
        ObjectType::Database => "Database",
        ObjectType::Canvas => "Canvas",
        _ => "Note",
    }
}

fn note(count: usize) -> String {
    match count {
        0 => "Everything is saved.".into(),
        1 => "One temporary object was not saved and will be deleted:".into(),
        n => format!("{n} temporary objects were not saved and will be deleted:"),
    }
}

/// Of every vault: they all go when Cerbo ends.
fn unsaved(s: &Services, open: Option<&str>) -> ServiceResult<Vec<Unsaved>> {
    let mut found = Vec::new();
    // A question would start the daemon only to end again.
    if s.daemon_status().state != ConnectionState::Connected {
        return Ok(found);
    }
    for vault in s.vault_list()?.vaults {
        // A vault the daemon does not serve has no temporary objects.
        for object in s.temporary_list(&vault.id).unwrap_or_default() {
            let elsewhere = (open != Some(vault.id.as_str())).then(|| vault.name.clone());
            found.push(Unsaved { vault: vault.id.clone(), elsewhere, object });
        }
    }
    Ok(found)
}

/// Whether to go on with quitting.
pub async fn confirm(cx: &AreaCx) -> bool {
    let open = cx.state.read().vault.clone();
    let id = open.clone();
    let asked = Box::pin(cx.wait(move |s| unsaved(s, id.as_deref())));
    let answer = glib::future_with_timeout(ANSWER, asked).await;
    let answer = answer.unwrap_or_else(|_| Err("the daemon does not answer".into()));
    let mut found = answer.unwrap_or_else(|e| {
        eprintln!("Error: could not list the temporary objects: {e}");
        Vec::new()
    });
    if found.is_empty()
        && let Some(vault) = open
    {
        // What the lists still hold when the daemon does not answer.
        let known = cx.state.read().temporary.clone();
        found = known.into_iter().map(|object| Unsaved { vault: vault.clone(), elsewhere: None, object }).collect();
    }
    if found.is_empty() {
        return true;
    }
    let question = Question::new("quit", "Quit Cerbo?", "Quit").destructive().extra(&list(cx, found));
    cx.dialogs.ask(question).await
}

fn list(cx: &AreaCx, found: Vec<Unsaved>) -> gtk::Box {
    let left = Rc::new(Cell::new(found.len()));
    let text = gtk::Label::builder().name("quit-temporary-note").label(note(left.get())).wrap(true).xalign(0.0).build();
    let rows = gtk::ListBox::builder()
        .name("quit-temporary")
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    for item in found {
        let (text, left) = (text.clone(), Rc::clone(&left));
        rows.append(&row(cx, item, move || {
            left.set(left.get() - 1);
            text.set_label(&note(left.get()));
        }));
    }
    // A long list scrolls, so that the buttons stay in reach.
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(260)
        .child(&rows)
        .build();
    let whole = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    whole.append(&text);
    whole.append(&scrolled);
    // An AdwAlertDialog gives the focus to its extra child first, where Enter
    // would save. While that cannot have it, Cancel gets it.
    whole.set_can_focus(false);
    let frames = Cell::new(0);
    whole.add_tick_callback(move |whole, _| {
        frames.set(frames.get() + 1);
        if frames.get() < FOCUS_SET {
            return glib::ControlFlow::Continue;
        }
        whole.set_can_focus(true);
        glib::ControlFlow::Break
    });
    whole
}

fn row(cx: &AreaCx, item: Unsaved, saved: impl Fn() + 'static) -> adw::ActionRow {
    let about = match &item.elsewhere {
        Some(vault) => format!("{} · {vault}", kind(item.object.object_type)),
        None => kind(item.object.object_type).into(),
    };
    let uuid = item.object.uuid.clone();
    let row = adw::ActionRow::builder()
        .name(format!("quit-temporary-row-{uuid}"))
        .use_markup(false)
        .title(&item.object.title)
        .subtitle(about)
        .title_lines(2)
        .build();
    let button = gtk::Button::builder()
        .name(format!("quit-temporary-save-{uuid}"))
        .label("Save to Vault")
        .valign(gtk::Align::Center)
        .build();
    row.add_suffix(&button);
    let (cx, weak, saved) = (cx.clone(), row.downgrade(), Rc::new(saved));
    button.connect_clicked(move |button| {
        button.set_sensitive(false);
        button.set_label("Saving…");
        let (vault, uuid) = (item.vault.clone(), item.object.uuid.clone());
        let (row, button, saved, c) = (weak.clone(), button.clone(), Rc::clone(&saved), cx.clone());
        cx.ask_always(
            move |s| s.temporary_save(&vault, &uuid),
            move |result| {
                let Some(row) = row.upgrade() else { return };
                match result {
                    Ok(()) => {
                        row.remove(&button);
                        let done = gtk::Box::builder().name("quit-temporary-saved").spacing(6).build();
                        done.append(&gtk::Image::from_icon_name(icons::SUCCESS));
                        done.append(&gtk::Label::new(Some("Saved")));
                        row.add_suffix(&done);
                        // The button had the focus.
                        row.child_focus(gtk::DirectionType::TabForward);
                        saved();
                        c.send(AppMsg::ReloadLists);
                    }
                    Err(e) => {
                        button.set_label("Save to Vault");
                        button.set_sensitive(true);
                        row.set_subtitle_lines(0);
                        row.set_subtitle(&format!("Could not save it: {e}"));
                        row.add_css_class("error");
                    }
                }
            },
        );
    });
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_counts_what_is_left() {
        assert_eq!(note(1), "One temporary object was not saved and will be deleted:");
        assert_eq!(note(137), "137 temporary objects were not saved and will be deleted:");
        assert_eq!(note(0), "Everything is saved.");
        assert_eq!((kind(ObjectType::Database), kind(ObjectType::Note)), ("Database", "Note"));
    }
}
