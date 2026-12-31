//! Pieces of the dialogs with fields.

use crate::remote_url::{RemoteKind, convert_remote, remote_kind};
use adw::prelude::*;
use cerbo_ui::pick::{Pick, What};
use cerbo_ui::widgets::{Form, icon_button};
use cerbo_ui::{AreaCx, icons};
use gtk::pango;
use relm4::tokio::sync::oneshot;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// Show the form and wait until it is closed: what its work answered, or none
/// when the person cancelled. An error of the work stays in the form, which
/// can be sent again.
pub async fn run<T, F>(cx: &AreaCx, form: &Form, work: impl Fn() -> F + 'static) -> Option<T>
where
    T: 'static,
    F: Future<Output = Result<T, String>> + 'static,
{
    run_with(cx, form, work, Form::present).await
}

/// [`run`] for a form that must be answered first: no hotkey works over it.
pub async fn run_blocking<T, F>(cx: &AreaCx, form: &Form, work: impl Fn() -> F + 'static) -> Option<T>
where
    T: 'static,
    F: Future<Output = Result<T, String>> + 'static,
{
    run_with(cx, form, work, Form::present_blocking).await
}

async fn run_with<T, F>(
    cx: &AreaCx,
    form: &Form,
    work: impl Fn() -> F + 'static,
    present: fn(&Form, &AreaCx),
) -> Option<T>
where
    T: 'static,
    F: Future<Output = Result<T, String>> + 'static,
{
    let answer: Rc<RefCell<Option<T>>> = Rc::default();
    let kept = answer.clone();
    form.on_submit(move || {
        let (work, kept) = (work(), kept.clone());
        async move {
            kept.replace(Some(work.await.map_err(|e| sentence(&e))?));
            Ok(())
        }
    });
    let (tx, rx) = oneshot::channel();
    let tx = RefCell::new(Some(tx));
    form.dialog().connect_closed(move |_| {
        if let Some(tx) = tx.take() {
            let _ = tx.send(());
        }
    });
    present(form, cx);
    let _ = rx.await;
    answer.take()
}

/// Whether nothing in the dialog `name`, the one in front, has the focus:
/// what had it was turned off or removed. Such a dialog does not hear Esc, so
/// the caller focuses what comes next.
pub fn focus_lost(cx: &AreaCx, name: &str) -> bool {
    cx.dialogs.front().as_deref() == Some(name)
        && !gtk::prelude::GtkWindowExt::focus(&cx.window).is_some_and(|w| w.is_sensitive() && w.is_mapped())
}

/// The services' errors begin in lower case.
pub fn sentence(error: &str) -> String {
    let mut letters = error.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// Start on the button that does it, for a form with nothing to fill in.
pub fn start_on_submit(form: &Form) {
    form.dialog().set_focus(form.dialog().default_widget().as_ref());
}

/// Checks the form again, for a widget in it that is not an entry row. Lets go
/// of the form when it is closed: it holds the widget.
pub fn refresher(form: &Form) -> impl Fn() + Clone + 'static {
    let held = Rc::new(RefCell::new(Some(form.clone())));
    let mine = held.clone();
    form.dialog().connect_closed(move |_| drop(mine.take()));
    move || {
        let form = held.borrow().clone();
        if let Some(form) = form {
            form.refresh();
        }
    }
}

/// A row that shows a path or an address in full, on as many lines as it takes.
pub fn text_row(name: &str, title: &str, text: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .name(name)
        .title(title)
        .subtitle(text)
        .use_markup(false)
        .subtitle_selectable(true)
        .focusable(false)
        .build();
    row.add_css_class("property");
    row
}

/// A paragraph in a dialog.
pub fn paragraph(name: &str, text: &str) -> gtk::Label {
    gtk::Label::builder()
        .name(name)
        .label(text)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .attributes(&no_hyphens())
        .xalign(0.0)
        .build()
}

/// For a text that is compared or copied character by character: Pango puts a
/// hyphen where it breaks a word, and nobody can tell that it is not part of it.
pub fn no_hyphens() -> pango::AttrList {
    let list = pango::AttrList::new();
    list.insert(pango::AttrInt::new_insert_hyphens(false));
    list
}

/// A field for a folder that need not exist yet. Its button lets the person
/// choose the folder around it, and `fill` makes the path from that.
pub fn folder_row(
    cx: &AreaCx,
    name: &str,
    title: &str,
    pick_title: &'static str,
    fill: impl Fn(PathBuf) -> String + 'static,
) -> adw::EntryRow {
    let row = adw::EntryRow::builder().name(name).title(title).activates_default(true).build();
    let button = icon_button(&format!("{name}-choose"), icons::FOLDER_OPEN, "Choose Folder…");
    button.set_valign(gtk::Align::Center);
    row.add_suffix(&button);
    let (cx, weak, fill) = (cx.clone(), row.downgrade(), Rc::new(fill));
    button.connect_clicked(move |_| {
        let (cx, weak, fill) = (cx.clone(), weak.clone(), fill.clone());
        relm4::spawn_local(async move {
            let pick = Pick::new(What::Folder, pick_title).start(gtk::glib::home_dir());
            let picked = cx.pick(pick).await.pop();
            if let (Some(path), Some(row)) = (picked, weak.upgrade()) {
                row.set_text(&fill(path));
                row.set_position(-1);
            }
        });
    });
    row
}

/// The URL of a repository with a switch between its HTTPS and SSH form. The
/// switch follows what is typed and rewrites it when it is flipped; a text
/// that is neither, such as a local path, stays as it is.
pub struct UrlRows {
    pub group: adw::PreferencesGroup,
    pub url: adw::EntryRow,
}

impl UrlRows {
    /// The widgets are `<name>` and `<name>-kind`.
    pub fn new(name: &str, title: &str) -> Self {
        let url = adw::EntryRow::builder().name(name).title(title).activates_default(true).build();
        url.set_input_purpose(gtk::InputPurpose::Url);
        let kinds = adw::ToggleGroup::builder().name(format!("{name}-kind")).valign(gtk::Align::Center).build();
        kinds.add(adw::Toggle::builder().name("https").label("HTTPS").build());
        kinds.add(adw::Toggle::builder().name("ssh").label("SSH").build());
        let row = adw::ActionRow::builder().title("Connection").subtitle(example(RemoteKind::Https)).build();
        row.add_suffix(&kinds);
        let group = adw::PreferencesGroup::new();
        group.add(&url);
        group.add(&row);

        let weak = kinds.downgrade();
        url.connect_changed(move |url| {
            if let (Some(kinds), Some(kind)) = (weak.upgrade(), remote_kind(&url.text())) {
                kinds.set_active_name(Some(name_of(kind)));
            }
        });
        let weak = url.downgrade();
        kinds.connect_active_notify(move |kinds| {
            let kind = if kinds.active_name().as_deref() == Some("ssh") { RemoteKind::Ssh } else { RemoteKind::Https };
            row.set_subtitle(&example(kind));
            let Some(url) = weak.upgrade() else { return };
            let text = convert_remote(&url.text(), kind);
            if text != url.text() {
                url.set_text(&text);
                url.set_position(-1);
            }
        });
        Self { group, url }
    }
}

fn name_of(kind: RemoteKind) -> &'static str {
    match kind {
        RemoteKind::Https => "https",
        RemoteKind::Ssh => "ssh",
    }
}

fn example(kind: RemoteKind) -> String {
    format!("Such as {}", kind.example())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_word_gets_no_hyphen() {
        let attributes = no_hyphens().attributes();
        let [only] = attributes.as_slice() else { panic!("{} attributes", attributes.len()) };
        assert_eq!(only.type_(), pango::AttrType::InsertHyphens);
        assert_eq!(only.downcast_ref::<pango::AttrInt>().map(|a| a.value()), Some(0));
    }
}
