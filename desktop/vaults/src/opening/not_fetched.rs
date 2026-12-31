//! A vault that is an empty submodule of a code project is fetched before it
//! opens.

use crate::forms;
use crate::git::ask::{Purpose, with_answers};
use crate::names::count;
use cerbo_core::vault::Vault;
use cerbo_services::daemon::VaultFetched;
use cerbo_services::local::NotFetched;
use cerbo_ui::widgets::Form;
use cerbo_ui::{AppMsg, AreaCx};
use gtk::glib::markup_escape_text;

/// The id of the fetched vault: its files name it.
pub async fn ask(cx: &AreaCx, vault: &str, name: &str, found: NotFetched) -> Option<String> {
    let form = Form::new("not-fetched", "Fetch Vault", "_Fetch");
    form.describe(&markup_escape_text(&format!(
        "“{name}” is a submodule of a code project that was cloned without its submodules, so its folder is empty. \
         Fetch downloads this vault only; the project itself is not changed."
    )));
    form.row(&forms::text_row("not-fetched-path", "Vault", &found.path.display().to_string()));
    form.row(&forms::text_row("not-fetched-project", "Project", &found.project.display().to_string()));
    forms::start_on_submit(&form);
    let (app, id) = (cx.clone(), vault.to_owned());
    let fetched = forms::run_blocking(cx, &form, move || {
        let (cx, id) = (app.clone(), id.clone());
        async move {
            let fetch = async |answer| {
                let id = id.clone();
                cx.wait(move |s| s.vault_fetch(&id, answer)).await
            };
            with_answers(&cx, Purpose::Fetch, async || None, fetch).await.map_err(|e| e.to_string())
        }
    })
    .await?;
    if let Some(text) = missing_text(fetched.not_downloaded.len()) {
        cx.toast(text);
    }
    cx.send(AppMsg::ReloadVaults);
    let vaults = cx.wait(|s| s.vault_list()).await.map(|list| list.vaults).unwrap_or_default();
    Some(fetched_id(&vaults, &fetched, vault))
}

/// The list takes over the id in the fetched files, so that one is looked for
/// first, then the folder.
fn fetched_id(vaults: &[Vault], fetched: &VaultFetched, opened_as: &str) -> String {
    let answered = fetched.vault.as_ref().filter(|id| vaults.iter().any(|v| v.id == **id));
    let by_path = || vaults.iter().find(|v| v.path.as_os_str() == fetched.path.as_str()).map(|v| &v.id);
    answered.or_else(by_path).or(fetched.vault.as_ref()).map_or_else(|| opened_as.into(), Clone::clone)
}

fn missing_text(missing: usize) -> Option<String> {
    let was = if missing == 1 { "was" } else { "were" };
    (missing > 0).then(|| {
        let what = count(missing, "attachment");
        format!("The vault was fetched, but {what} {was} not downloaded; the next sync downloads them.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_fetched_vault() {
        let vault = |id: &str, path: &str| Vault { id: id.into(), name: id.into(), path: path.into(), is_auto: false };
        let vaults = [vault("own-id", "/p/notes"), vault("other", "/p/other")];
        let fetched = |id: Option<&str>, path: &str| VaultFetched {
            vault: id.map(Into::into),
            path: path.into(),
            not_downloaded: vec![],
        };
        assert_eq!(fetched_id(&vaults, &fetched(Some("own-id"), "/p/notes"), "registered"), "own-id");
        assert_eq!(fetched_id(&vaults, &fetched(Some("unknown"), "/p/notes"), "registered"), "own-id");
        assert_eq!(fetched_id(&[], &fetched(None, "/x"), "registered"), "registered");
    }

    #[test]
    fn counts_what_is_missing() {
        assert_eq!(missing_text(0), None);
        assert!(missing_text(1).unwrap().contains("1 attachment was not downloaded"));
        assert!(missing_text(137).unwrap().contains("137 attachments were not downloaded"));
    }
}
