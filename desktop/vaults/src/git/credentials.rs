//! The tokens in the system credential store, one per host.

use crate::forms::focus_lost;
use adw::prelude::*;
use cerbo_services::daemon::LogoutReport;
use cerbo_services::{ServiceError, ServiceResult};
use cerbo_ui::AreaCx;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

const NAME: &str = "git-credentials-dialog";

struct View {
    cx: AreaCx,
    hosts: adw::PreferencesGroup,
    result: gtk::Label,
    other: adw::EntryRow,
    rows: RefCell<Vec<adw::ActionRow>>,
}

/// What forgetting a host did, in words.
fn forgotten(answer: &ServiceResult<LogoutReport>) -> String {
    match answer {
        Ok(LogoutReport { host, removed: true }) => {
            format!("Forgot the credentials for {host}. The next push or fetch asks again.")
        }
        Ok(LogoutReport { host, .. }) => format!("No credentials were stored for {host}."),
        Err(ServiceError { message, .. }) => message.clone(),
    }
}

/// Why nothing is remembered, or cannot be read.
fn store_note(available: bool, error: Option<&str>) -> Option<String> {
    match (available, error) {
        (true, None) => None,
        (true, Some(why)) => Some(format!("The credential store could not be read: {why}")),
        (false, why) => Some(format!(
            "No credential store is available ({}): tokens are used for one operation and not remembered.",
            why.unwrap_or("unknown reason")
        )),
    }
}

pub(super) fn toggle(cx: &AreaCx) {
    if cx.dialogs.close(NAME) {
        return;
    }
    let result = gtk::Label::builder()
        .name("git-credentials-result")
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .visible(false)
        .accessible_role(gtk::AccessibleRole::Status)
        .build();
    let hosts = adw::PreferencesGroup::builder()
        .name("git-credentials-hosts")
        .title("Hosts")
        .description("Reading the credential store…")
        .build();
    let about = adw::PreferencesGroup::builder()
        .description(
            "Tokens for git remotes live in the system credential store, one per host. Forget one to sign in again, \
             for example with a new token; the next push or fetch asks for it.",
        )
        .build();
    about.add(&result);
    let other = adw::EntryRow::builder().name("git-credentials-other").title("Other Host").build();
    let forget = gtk::Button::builder()
        .name("git-credentials-other-forget")
        .label("_Forget")
        .use_underline(true)
        .valign(gtk::Align::Center)
        .sensitive(false)
        .build();
    other.add_suffix(&forget);
    let manual = adw::PreferencesGroup::new();
    manual.add(&other);
    let page = adw::PreferencesPage::new();
    for group in [&about, &hosts, &manual] {
        page.add(group);
    }
    let view = adw::ToolbarView::builder().content(&page).build();
    view.add_top_bar(&adw::HeaderBar::new());
    let dialog = adw::Dialog::builder().title("Git Credentials").content_width(520).content_height(520).child(&view);
    let dialog = dialog.build();

    let me = Rc::new(View { cx: cx.clone(), hosts, result, other: other.clone(), rows: RefCell::default() });
    let button = forget.downgrade();
    other.connect_changed(move |other| {
        if let Some(button) = button.upgrade() {
            button.set_sensitive(!other.text().trim().is_empty());
        }
    });
    let (weak, field) = (Rc::downgrade(&me), other.downgrade());
    let run = Rc::new(move || {
        let (Some(me), Some(field)) = (weak.upgrade(), field.upgrade()) else { return };
        let host = field.text().trim().to_owned();
        if !host.is_empty() {
            // This turns the button off, which may have the focus.
            field.set_text("");
            field.grab_focus();
            me.forget(host);
        }
    });
    let press = run.clone();
    forget.connect_clicked(move |_| press());
    other.connect_entry_activated(move |_| run());
    me.load();
    let owned = RefCell::new(Some(me));
    dialog.connect_closed(move |_| drop(owned.take()));
    cx.dialogs.present(NAME, &dialog);
}

impl View {
    fn load(self: &Rc<Self>) {
        let me = self.clone();
        self.cx.ask_always(
            |s| s.credentials_overview(),
            move |answer| {
                // The button that was pressed goes with its row. GTK looks for
                // another place for the focus only in the next frame, and would
                // take it from where it is put after that.
                let focus = gtk::prelude::GtkWindowExt::focus(&me.cx.window);
                if focus.is_some_and(|f| f.is_ancestor(&me.hosts)) {
                    me.other.grab_focus();
                }
                me.rows.take().iter().for_each(|row| me.hosts.remove(row));
                let overview = match answer {
                    Ok(overview) => overview,
                    Err(e) => return me.hosts.set_description(Some(&glib::markup_escape_text(&e.message))),
                };
                let empty = overview.hosts.is_empty().then(|| "No vault has a remote yet.".to_owned());
                let note = store_note(overview.available, overview.error.as_deref());
                let text = note.into_iter().chain(empty).collect::<Vec<_>>().join("\n");
                me.hosts.set_description((!text.is_empty()).then(|| glib::markup_escape_text(&text)).as_deref());
                for host in overview.hosts {
                    let state = if host.stored { "Token stored" } else { "No token stored" };
                    let short = host.host.split_once("://").map_or(&*host.host, |(_, rest)| rest);
                    let row = adw::ActionRow::builder()
                        .name(format!("git-credentials-{short}"))
                        .use_markup(false)
                        .title(&host.host)
                        .subtitle(format!("{} · {state}", host.vaults.join(", ")))
                        .build();
                    let forget = gtk::Button::builder()
                        .name(format!("git-credentials-{short}-forget"))
                        .label("Forget")
                        .tooltip_text(format!("Forget the token for {}", host.host))
                        .valign(gtk::Align::Center)
                        .sensitive(host.stored)
                        .build();
                    let weak = Rc::downgrade(&me);
                    forget.connect_clicked(move |_| {
                        if let Some(me) = weak.upgrade() {
                            me.forget(host.host.clone());
                        }
                    });
                    row.add_suffix(&forget);
                    me.hosts.add(&row);
                    me.rows.borrow_mut().push(row);
                }
                if focus_lost(&me.cx, NAME) {
                    me.other.grab_focus();
                }
            },
        );
    }

    fn forget(self: &Rc<Self>, host: String) {
        let me = self.clone();
        self.cx.ask_always(
            move |s| s.git_logout(&host),
            move |answer| {
                me.result.set_label(&forgotten(&answer));
                me.result.set_visible(true);
                if answer.is_err() {
                    me.result.add_css_class("error");
                } else {
                    me.result.remove_css_class("error");
                }
                me.load();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgetting_says_what_it_did() {
        let report = |removed| Ok(LogoutReport { host: "forge.example".into(), removed });
        assert_eq!(
            forgotten(&report(true)),
            "Forgot the credentials for forge.example. The next push or fetch asks again."
        );
        assert_eq!(forgotten(&report(false)), "No credentials were stored for forge.example.");
        assert_eq!(forgotten(&Err(ServiceError::failed("the store is locked"))), "the store is locked");
    }

    #[test]
    fn a_missing_store_is_explained() {
        assert_eq!(store_note(true, None), None);
        assert_eq!(store_note(true, Some("locked")).unwrap(), "The credential store could not be read: locked");
        let none = store_note(false, Some("no D-Bus")).unwrap();
        assert!(none.contains("(no D-Bus)") && none.ends_with("not remembered."), "{none}");
    }
}
