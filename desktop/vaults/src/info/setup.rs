//! Put a vault into git, or set the remote it syncs with.

use super::logic::Setup;
use crate::forms::{self, UrlRows};
use crate::git::identity;
use crate::remote_url::url_problem;
use crate::vaults::Vaults;
use adw::prelude::*;
use cerbo_ui::AppMsg;
use cerbo_ui::widgets::{Check, Form};

/// Whether it was done. `now` is the remote there is, or empty.
pub async fn ask(vaults: &Vaults, vault: &str, setup: Setup, now: &str) -> bool {
    let cx = vaults.cx();
    let form = Form::new("git-setup", setup.title(), setup.verb());
    form.describe(setup.text());
    let title = if setup == Setup::Enable { "Remote URL (Optional)" } else { "Remote URL" };
    let remote = UrlRows::new("git-setup-url", title);
    form.group(&remote.group);
    form.watch(&remote.url, move |url| match url.trim() {
        "" if setup != Setup::Enable => Check::Missing,
        url => Check::from_problem(url_problem(url)),
    });
    if !now.is_empty() {
        remote.url.set_text(now);
        // Often only its end changes, and typing replaces all of it.
        remote.url.select_region(0, -1);
    }
    let (app, id, url) = (cx.clone(), vault.to_owned(), remote.url.clone());
    let sync = forms::run(cx, &form, move || {
        let (cx, id, url) = (app.clone(), id.clone(), url.text().trim().to_owned());
        async move {
            if setup != Setup::Enable {
                let set = cx.wait(move |s| s.git_set_remote(&id, &url)).await.map_err(|e| e.to_string())?;
                return Ok(set.changed);
            }
            if !identity::ensure(&cx, "first commit", "Enable").await {
                return Err("The first commit needs a name and email.".into());
            }
            // The first commit holds what the person sees.
            if cx.state.read().vault.as_ref() == Some(&id) {
                cx.leave.run(cerbo_ui::LeaveReason::OpenOther).await?;
            }
            let made = cx.wait(move |s| s.git_init(&id, Some(&url))).await.map_err(|e| e.to_string())?;
            Ok(made.remote)
        }
    })
    .await;
    let Some(sync) = sync else { return false };
    cx.send(AppMsg::RefreshGitStatus);
    if sync && cx.state.read().vault.as_deref() == Some(vault) {
        cx.send(AppMsg::SyncVault);
    }
    true
}
