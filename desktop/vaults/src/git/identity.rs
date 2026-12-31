//! The name and email on commits.

use adw::prelude::*;
use cerbo_services::ServiceResult;
use cerbo_services::daemon::GitIdentity;
use cerbo_ui::AreaCx;
use cerbo_ui::widgets::{Check, Form};
use relm4::tokio::sync::oneshot;
use std::cell::RefCell;
use std::rc::Rc;

/// `name@place`, no blanks: what git and the forges accept.
fn check_email(text: &str) -> Check {
    let text = text.trim();
    let fine = text.split_once('@').is_some_and(|(name, place)| {
        !name.is_empty() && !place.is_empty() && !place.contains('@') && !text.contains(char::is_whitespace)
    });
    if fine { Check::Fine } else { Check::Missing }
}

/// Make sure commits have an author before `action` ("commit", "sync",
/// "migration", "first commit"): ask when neither git nor Cerbo has one.
/// `verb` is what goes on then: "Commit". `false` when the person cancelled.
/// When the question cannot be answered, `action` goes on and gives its own
/// error.
pub(crate) async fn ensure(cx: &AreaCx, action: &str, verb: &str) -> bool {
    let known = cx.wait(|s| s.git_identity()).await;
    !must_ask(&known) || edit(cx, Some((action, verb)), "", "").await
}

fn must_ask(known: &ServiceResult<Option<GitIdentity>>) -> bool {
    matches!(known, Ok(None))
}

/// The command: change what is set, or close the dialog again.
pub(super) fn toggle(cx: &AreaCx) {
    if cx.dialogs.close("git-identity-dialog") {
        return;
    }
    let cx = cx.clone();
    relm4::spawn_local(async move {
        match cx.wait(|s| s.git_identity()).await {
            Ok(now) => {
                let (name, email) = now.map(|i| (i.name, i.email)).unwrap_or_default();
                edit(&cx, None, &name, &email).await;
            }
            Err(e) => cx.failed("read the name and email for commits", &e),
        }
    });
}

async fn edit(cx: &AreaCx, before: Option<(&str, &str)>, name: &str, email: &str) -> bool {
    let submit = before.map_or_else(|| "_Save".into(), |(_, verb)| format!("_Save and {verb}"));
    let form = Form::new("git-identity", "Git Identity", &submit);
    form.describe(&match before {
        Some((action, _)) => format!(
            "Before the {action}, give the name and email Cerbo puts on commits. Anyone who can see the repository \
             sees them."
        ),
        None => "The name and email Cerbo puts on commits. Git’s own settings, where you have them, come first.".into(),
    });
    let who = adw::EntryRow::builder().name("git-identity-name").title("Name").text(name).build();
    let mail = adw::EntryRow::builder()
        .name("git-identity-email")
        .title("Email")
        .text(email)
        .input_purpose(gtk::InputPurpose::Email)
        .build();
    form.entry(&who, Check::filled);
    form.entry(&mail, check_email);
    let (tx, rx) = oneshot::channel();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let (saved, app) = (tx.clone(), cx.clone());
    form.on_submit(move || {
        let identity = GitIdentity { name: who.text().trim().into(), email: mail.text().trim().into() };
        let (saved, app) = (saved.clone(), app.clone());
        async move {
            app.wait(move |s| s.git_identity_set(&identity)).await.map_err(|e| e.to_string())?;
            if let Some(tx) = saved.take() {
                let _ = tx.send(());
            }
            Ok(())
        }
    });
    form.dialog().connect_closed(move |_| drop(tx.take()));
    // The command closes it again; before a commit it must be answered.
    if before.is_some() {
        form.present_blocking(cx);
    } else {
        form.present(cx);
    }
    rx.await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_services::ServiceError;

    #[test]
    fn a_lookup_that_fails_asks_nothing() {
        let ann = GitIdentity { name: "Ann".into(), email: "ann@example.com".into() };
        assert!(must_ask(&Ok(None)));
        assert!(!must_ask(&Ok(Some(ann))));
        // The commit or sync goes on, and the daemon gives its own error.
        assert!(!must_ask(&Err(ServiceError::failed("the settings cannot be read"))));
    }

    #[test]
    fn an_email_needs_a_name_and_a_place() {
        for fine in ["ann@example.com", " ann@host "] {
            assert_eq!(check_email(fine), Check::Fine, "{fine}");
        }
        for not in ["", "ann", "ann@", "@example.com", "a nn@example.com", "a@b@c"] {
            assert_eq!(check_email(not), Check::Missing, "{not}");
        }
    }
}
