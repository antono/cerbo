//! Add Vault From Git: clone a repository and open the vault in it.

mod logic;

use crate::forms::{self, UrlRows};
use crate::git::ask::{Purpose, with_answers};
use crate::names::{folder_check, storage_hint, typed_path};
use crate::remote_url::url_problem;
use crate::vaults::Vaults;
use adw::prelude::*;
use cerbo_core::rpc::{CODE_AUTH_REQUIRED, CODE_SSH_HOST_UNKNOWN, CODE_SSH_PASSPHRASE_REQUIRED};
use cerbo_core::vault::Vault;
use cerbo_services::daemon::{CloneAnswer, CloneRequest, RemoteAnswer};
use cerbo_services::{AppEvent, ServiceError, ServiceResult};
use cerbo_ui::widgets::{Check, Form};
use cerbo_ui::{AreaCx, News, Question, icons};
use gtk::glib;
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// What came out of it, once a vault was made.
enum Outcome {
    Vault { vault: Vault, notice: Option<String> },
    Empty,
}

pub async fn ask(vaults: &Vaults) {
    let cx = vaults.cx();
    let storage = cx.wait(|s| s.storage_dir()).await.ok();
    let form = Form::new("clone-vault", "Add Vault From Git", "_Clone");
    form.describe(
        "Clone a vault repository into Cerbo’s vault storage, or into a folder that is missing or empty. Its \
         attachments are downloaded too.",
    );
    let remote = UrlRows::new("clone-url", "Repository URL");
    let warning = adw::ActionRow::builder().name("clone-url-warning").use_markup(false).visible(false).build();
    warning.add_prefix(&gtk::Image::from_icon_name(icons::WARNING));
    remote.group.add(&warning);
    form.group(&remote.group);

    let url = remote.url.clone();
    let name = adw::EntryRow::builder().name("clone-name").title("Name").build();
    // Whether the name is the person's own; else it follows the other fields.
    let own_name = Rc::new(Cell::new(false));
    let own = own_name.clone();
    let (typed_url, typed_name) = (url.downgrade(), name.downgrade());
    let folder = forms::folder_row(cx, "clone-path", "Folder (Optional)", "Choose Where to Clone the Vault", {
        move |parent: PathBuf| {
            if cerbo_core::vault_folder::has_suffix(&parent) {
                return parent.display().to_string();
            }
            let url = typed_url.upgrade().map(|u| u.text().to_string()).unwrap_or_default();
            let name = typed_name.upgrade().filter(|_| own.get()).map(|n| n.text().to_string()).unwrap_or_default();
            let folder = logic::storage_folder(&url, &name).unwrap_or_else(|| "vault.cerbo".into());
            parent.join(folder).display().to_string()
        }
    });
    let place = adw::PreferencesGroup::builder().name("clone-storage").build();
    place.add(&folder);
    place.add(&name);
    form.group(&place);

    form.watch(
        &url,
        |text| {
            if text.trim().is_empty() { Check::Missing } else { Check::from_problem(url_problem(text)) }
        },
    );
    form.watch(&folder, folder_check);
    name.set_activates_default(true);
    follow(&url, &folder, &name, &own_name);

    let hints = {
        let (url, folder, name) = (url.downgrade(), folder.downgrade(), name.downgrade());
        let (place, warning) = (place.downgrade(), warning.downgrade());
        move || {
            let (Some(url), Some(folder), Some(name)) = (url.upgrade(), folder.upgrade(), name.upgrade()) else {
                return;
            };
            if let Some(place) = place.upgrade() {
                let hint = folder.text().trim().is_empty().then(|| {
                    let hint =
                        storage_hint(storage.as_deref(), logic::storage_folder(&url.text(), &name.text()).as_deref());
                    glib::markup_escape_text(&hint)
                });
                place.set_description(hint.as_deref());
            }
            if let Some(warning) = warning.upgrade() {
                let text = logic::name_warning(&url.text());
                warning.set_visible(text.is_some());
                warning.set_title(&text.unwrap_or_default());
            }
        }
    };
    hints();
    for row in [&url, &folder, &name] {
        let hints = hints.clone();
        row.connect_changed(move |_| hints());
    }

    let shown = form.clone();
    let last = RefCell::new(None);
    let progress = cx.events.subscribe(move |news| {
        if let News::Service(AppEvent::Clone(next)) = news {
            let now = logic::merge(last.borrow().as_ref(), next.clone());
            shown.progress(&logic::progress_text(&now), logic::fraction(&now));
            last.replace(Some(now));
        }
    });
    let app = cx.clone();
    let made = forms::run(cx, &form, move || {
        let request = CloneRequest {
            url: url.text().trim().into(),
            path: typed_path(&folder.text()),
            name: Some(name.text().trim().to_owned()).filter(|n| !n.is_empty()),
            init_empty: false,
            answer: RemoteAnswer::default(),
        };
        clone_one(app.clone(), request)
    })
    .await;
    drop(progress);
    if let Some((vault, notice)) = made {
        vaults.open_new(vault);
        if let Some(notice) = notice {
            vaults.cx().toast(notice);
        }
    }
}

/// Fill in the name from the folder or the URL until the person types one.
fn follow(url: &adw::EntryRow, folder: &adw::EntryRow, name: &adw::EntryRow, own: &Rc<Cell<bool>>) {
    let setting = Rc::new(Cell::new(false));
    let (typed, by_us) = (own.clone(), setting.clone());
    name.connect_changed(move |name| {
        if !by_us.get() {
            typed.set(!name.text().trim().is_empty());
        }
    });
    for row in [url, folder] {
        let (url, folder, name) = (url.downgrade(), folder.downgrade(), name.downgrade());
        let (own, setting) = (own.clone(), setting.clone());
        row.connect_changed(move |_| {
            let (Some(url), Some(folder), Some(name)) = (url.upgrade(), folder.upgrade(), name.upgrade()) else {
                return;
            };
            if !own.get() {
                setting.set(true);
                name.set_text(&logic::default_name(&url.text(), &folder.text()));
                setting.set(false);
            }
        });
    }
}

/// Clone, asking what the remote wants to know, and whether to start a vault
/// in a repository that is empty.
async fn clone_one(cx: AreaCx, request: CloneRequest) -> Result<(Vault, Option<String>), String> {
    // Told again to an empty repository, so that nobody signs in twice.
    let known = RefCell::new(RemoteAnswer::default());
    let url = async || Some(request.url.clone());
    let attempt = |init_empty: bool| {
        let (cx, request, known) = (&cx, &request, &known);
        async move |answer: RemoteAnswer| {
            if answer != RemoteAnswer::default() {
                known.replace(answer);
            }
            let request = CloneRequest { init_empty, answer: known.borrow().clone(), ..request.clone() };
            cx.wait(move |s| outcome(s.vault_clone(request)?)).await
        }
    };
    let mut made = with_answers(&cx, Purpose::Clone, url, attempt(false)).await.map_err(|e| e.to_string())?;
    if let Outcome::Empty = made {
        let question = Question::new("clone-empty-repository", "Create Vault in Empty Repository?", "_Create Vault")
            .body(logic::empty_text(request.path.as_deref()));
        if !cx.dialogs.ask(question).await {
            return Err("The repository is empty. Nothing was cloned.".into());
        }
        made = with_answers(&cx, Purpose::Clone, url, attempt(true)).await.map_err(|e| e.to_string())?;
    }
    match made {
        Outcome::Vault { vault, notice } => Ok((vault, notice)),
        Outcome::Empty => Err("The repository is empty.".into()),
    }
}

/// What the remote asks becomes the error the daemon has for it, which
/// [`with_answers`] understands.
fn outcome(answer: CloneAnswer) -> ServiceResult<Outcome> {
    let ask = |code: &str, message, data| Err(ServiceError { code: code.into(), message, data });
    match answer {
        CloneAnswer::Cloned { vault, not_downloaded, notes, .. } => {
            Ok(Outcome::Vault { vault, notice: logic::notice(not_downloaded.len(), &notes) })
        }
        CloneAnswer::OldLayout { vault } => Ok(Outcome::Vault { vault, notice: None }),
        CloneAnswer::EmptyRepository => Ok(Outcome::Empty),
        CloneAnswer::AuthRequired { message, .. } => ask(CODE_AUTH_REQUIRED, message, None),
        CloneAnswer::SshPassphraseRequired { message, key, wrong } => {
            ask(CODE_SSH_PASSPHRASE_REQUIRED, message, Some(json!({ "key": key, "wrong": wrong })))
        }
        CloneAnswer::SshHostUnknown { message, host_key } => {
            ask(CODE_SSH_HOST_UNKNOWN, message, serde_json::to_value(host_key).ok())
        }
    }
}
