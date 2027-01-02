//! The API Agilo talks to. Agilo is the agent built into Cerbo; its settings
//! are of this computer and not of a vault.

use std::path::Path;
use std::time::Duration;

use cerbo_core::agilo::{self, AgiloSettingsView, DEFAULT_BASE_URL};
use cerbruno_shell::{Lane, Shell, icons, widgets};
use rune::{ClipboardContent, El, TextEdit, Tx, col, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, RadioGroup, RadioItem};

use crate::parts;

const OPENROUTER: &str = "https://openrouter.ai/api/v1";
const OPENROUTER_KEYS: &str = "https://openrouter.ai/keys";
/// OpenRouter picks the model.
const OPENROUTER_MODEL: &str = "openrouter/auto";
/// The address of a server that plays OpenRouter in a test.
const TEST_OPENROUTER: &str = "CERBO_TEST_OPENROUTER_URL";
/// The shortest text that can be a whole OpenRouter key.
const KEY_LENGTH: usize = 20;
/// How many seconds typing must pause before a key is checked.
const PAUSE: f64 = 0.8;
/// How long the API may take to answer about a key.
const CHECK: Duration = Duration::from_secs(10);

fn openrouter() -> String {
    std::env::var(TEST_OPENROUTER).unwrap_or_else(|_| OPENROUTER.to_owned())
}

fn is_openrouter(url: &str) -> bool {
    agilo::is_openrouter(url) || url == openrouter()
}

/// Whether a key stored for one address may go to the other. All addresses of
/// OpenRouter take the same keys.
fn same_api(stored: &str, url: &str) -> bool {
    let tidy = |url: &str| url.trim().trim_end_matches('/').to_owned();
    tidy(stored) == tidy(url) || (is_openrouter(stored) && is_openrouter(url))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Provider {
    #[default]
    OpenRouter,
    Other,
}

#[derive(Default)]
pub(crate) struct Agilo {
    /// What is stored; `None` until it is read.
    stored: Option<AgiloSettingsView>,
    provider: Provider,
    url: TextEdit,
    model: TextEdit,
    key: TextEdit,
    /// The text of the key field comes from the clipboard.
    pasted: bool,
    /// The key was typed and may be complete.
    typed: bool,
    /// When to check it, on the clock of the window.
    due: Option<f64>,
    saving: bool,
    saved: bool,
    /// Ask whether the stored key goes.
    removing: bool,
    error: Option<String>,
}

/// What to store.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Form {
    url: String,
    model: String,
    key: Option<String>,
    clear: bool,
}

impl Agilo {
    /// The address of the API that is chosen now.
    fn address(&self) -> String {
        match self.provider {
            Provider::OpenRouter => openrouter(),
            Provider::Other => self.url.text_with_preedit().trim().to_owned(),
        }
    }

    /// The stored key is for the API that is chosen now.
    fn has_key(&self) -> bool {
        let of = |s: &AgiloSettingsView| s.has_key && same_api(&s.base_url, &self.address());
        self.stored.as_ref().is_some_and(of)
    }

    /// Show what is stored. What the person typed is replaced.
    fn fill(&mut self, stored: AgiloSettingsView) {
        let other = !is_openrouter(&stored.base_url);
        self.provider = if stored.configured && other {
            Provider::Other
        } else {
            Provider::OpenRouter
        };
        let (url, model) = if other {
            (stored.base_url.as_str(), stored.model.as_str())
        } else {
            (DEFAULT_BASE_URL, "")
        };
        // The field that has the focus keeps it.
        self.url.replace_text(url);
        self.model.replace_text(model);
        self.key.replace_text("");
        self.stored = Some(stored);
    }

    fn form(&self) -> Form {
        // With a stored key the field is hidden, whatever it still has.
        let key = Some(self.key.text.trim()).filter(|key| !key.is_empty() && !self.has_key());
        let model = match self.provider {
            Provider::OpenRouter => {
                let stored = self.stored.as_ref();
                let stored = stored.filter(|s| s.configured && is_openrouter(&s.base_url));
                let model = stored.map(|s| s.model.trim()).filter(|m| !m.is_empty());
                model.unwrap_or(OPENROUTER_MODEL).to_owned()
            }
            Provider::Other => self.model.text_with_preedit().trim().to_owned(),
        };
        Form {
            url: self.address(),
            model,
            key: key.map(str::to_owned),
            clear: false,
        }
    }

    /// Without the stored key. Another API stays as it is stored: a local
    /// server needs no key.
    fn form_without_key(&self) -> Form {
        let mut form = self.form();
        if let Some(stored) = self
            .stored
            .as_ref()
            .filter(|_| self.provider == Provider::Other)
        {
            form.url.clone_from(&stored.base_url);
            form.model.clone_from(&stored.model);
        }
        Form {
            key: None,
            clear: true,
            ..form
        }
    }

    fn problem(&self, form: &Form) -> Option<&'static str> {
        let web = |rest: &str| !rest.is_empty() && !rest.contains(char::is_whitespace);
        let url = form.url.as_str();
        let rest = url.strip_prefix("https://").or(url.strip_prefix("http://"));
        if is_openrouter(url) && form.key.is_none() && !self.has_key() {
            Some("Paste your OpenRouter API key")
        } else if !rest.is_some_and(web) {
            Some("The base URL must start with https:// or http://")
        } else if form.model.is_empty() {
            Some("Enter the model name")
        } else {
            None
        }
    }

    /// OpenRouter needs nothing but the key, so a whole key is enough.
    fn is_complete(&self) -> bool {
        self.provider == Provider::OpenRouter && self.key.text.trim().len() >= KEY_LENGTH
    }
}

/// Read what is stored.
pub(crate) fn load(s: &mut Shell) {
    s.spawn(
        Lane::Files,
        |b| agilo::view(&b.dirs().config_dir),
        |s, stored, _| {
            let agilo = s.get_mut::<Agilo>();
            if agilo.saving {
                return;
            }
            agilo.saved = false;
            agilo.removing = false;
            match stored {
                Ok(stored) => {
                    agilo.error = None;
                    agilo.fill(stored);
                }
                Err(e) => agilo.error = Some(e),
            }
        },
    );
}

/// A typed key is checked once typing pauses.
pub(crate) fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let agilo = s.get_mut::<Agilo>();
    if std::mem::take(&mut agilo.typed) {
        agilo.due = agilo.is_complete().then_some(clock + PAUSE);
    }
    match agilo.due {
        Some(due) if clock >= due => {
            save(s, tx);
            true
        }
        Some(due) => {
            tx.wake_at(due);
            false
        }
        None => false,
    }
}

fn key_changed(s: &mut Shell, tx: &mut Tx) {
    let agilo = s.get_mut::<Agilo>();
    agilo.error = None;
    agilo.saved = false;
    if std::mem::take(&mut agilo.pasted) && agilo.is_complete() {
        save(s, tx);
    } else {
        agilo.typed = true;
    }
}

fn save(s: &mut Shell, _: &mut Tx) {
    let agilo = s.get_mut::<Agilo>();
    agilo.due = None;
    agilo.typed = false;
    if agilo.saving {
        return;
    }
    agilo.saved = false;
    let form = agilo.form();
    agilo.error = agilo.problem(&form).map(str::to_owned);
    if agilo.error.is_none() {
        store(s, form);
    }
}

fn remove_key(s: &mut Shell, _: &mut Tx) {
    let agilo = s.get_mut::<Agilo>();
    if !agilo.saving {
        agilo.error = None;
        let form = agilo.form_without_key();
        store(s, form);
    }
}

fn store(s: &mut Shell, form: Form) {
    let agilo = s.get_mut::<Agilo>();
    agilo.saving = true;
    agilo.removing = false;
    let cleared = form.clear;
    s.spawn(
        Lane::Free,
        move |b| store_now(&b.dirs().config_dir, form),
        move |s, stored, _| {
            let agilo = s.get_mut::<Agilo>();
            agilo.saving = false;
            match stored {
                Ok(stored) => {
                    agilo.fill(stored);
                    agilo.saved = !cleared;
                }
                Err(e) => agilo.error = Some(e),
            }
        },
    );
}

/// A new key is checked before anything is stored. Without one the stored key
/// stays, so the address must be of the API that key is for.
fn store_now(config: &Path, form: Form) -> Result<AgiloSettingsView, String> {
    let (url, model) = agilo::normalize(&form.url, &form.model)?;
    if let Some(key) = &form.key {
        agilo::check_key(&url, key, CHECK)?;
    } else if !form.clear
        && let Ok(stored) = agilo::view(config)
        && stored.has_key
        && !same_api(&stored.base_url, &url)
    {
        return Err(format!(
            "The stored key is for {}. Enter a key for this API, or remove the stored one first.",
            stored.base_url
        ));
    }
    agilo::save(config, &url, &model, form.key.as_deref(), form.clear)?;
    agilo::view(config)
}

fn choose(s: &mut Shell, provider: Provider) {
    let agilo = s.get_mut::<Agilo>();
    if agilo.provider != provider {
        // It was typed for the other API.
        agilo.key = TextEdit::default();
    }
    agilo.provider = provider;
    agilo.error = None;
    agilo.saved = false;
    agilo.removing = false;
    agilo.due = None;
}

/// The form: `compact` in the settings, else in place of the agent, which is
/// not set up yet.
pub(crate) fn view(s: &Shell, compact: bool, k: &Kit) -> El {
    let agilo = s.get::<Agilo>();
    // Both can be on screen.
    let key = |part: &str| {
        let place = if compact { "settings" } else { "tab" };
        format!("vaults-agilo-{place}-{part}")
    };
    let mut form = if compact {
        parts::section("Agilo", None, k)
    } else {
        parts::section("Set up Agilo", None, k).child(parts::words(
            k,
            "Agilo is the agent built into Cerbo. The quickest start is an OpenRouter key; it also works with any OpenAI-compatible API: OpenAI, a company gateway or a local server such as Ollama.",
        ))
    };
    form = form.key(key("form")).gap(12.0);
    let item = |label: &str, name: &str, provider| {
        RadioItem::new(label, agilo.provider == provider)
            .key(key(name))
            .on_select(move |s: &mut Shell| choose(s, provider))
    };
    form = form.child(
        RadioGroup::new()
            .key(key("provider"))
            .label("Provider")
            .hide_label()
            .horizontal()
            .gap(20.0)
            .disabled(agilo.saving)
            .item(item("OpenRouter", "openrouter", Provider::OpenRouter))
            .item(item("Other API", "other", Provider::Other))
            .build(k),
    );
    let has_key = agilo.has_key();
    match agilo.provider {
        Provider::OpenRouter if !has_key => {
            let keys = parts::link(k, "Open openrouter.ai/keys")
                .key(key("keys"))
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    if let Err(e) = tx.open_url(OPENROUTER_KEYS) {
                        s.fail("Could not open the browser", e);
                    }
                });
            form = form
                .child(
                    parts::hint(
                        k,
                        "Paste an API key from openrouter.ai/keys. Agilo starts on OpenRouter's automatic model; pick another under \"Model and effort\".",
                    )
                    .key(key("about-keys")),
                )
                .child(row().key(key("keys-line")).child(keys));
        }
        Provider::OpenRouter => {}
        Provider::Other => {
            let url = parts::input(&agilo.url, "Base URL")
                .placeholder(DEFAULT_BASE_URL)
                .disabled(agilo.saving)
                .on_edit(|s: &mut Shell| &mut s.get_mut::<Agilo>().url)
                .on_submit(save)
                .build(k)
                .key(key("url"));
            let model = parts::input(&agilo.model, "Model")
                .placeholder("gpt-4.1-mini")
                .disabled(agilo.saving)
                .on_edit(|s: &mut Shell| &mut s.get_mut::<Agilo>().model)
                .on_submit(save)
                .build(k)
                .key(key("model"));
            form = form
                .child(parts::field(k, "Base URL", url, None))
                .child(parts::field(k, "Model", model, None));
        }
    }
    let key_field = if has_key {
        stored_key(agilo, &key, k)
    } else {
        new_key(agilo, &key, k)
    };
    form = form
        .child(parts::field(k, "API key", key_field, None))
        .child(
            parts::hint(
                k,
                "The key is stored on this computer only, readable by you alone. A new key is checked with the API first, without using tokens.",
            )
            .key(key("about-key")),
        );
    let news = if agilo.saving {
        let checking = !has_key && !agilo.key.text.trim().is_empty();
        Some(if checking {
            "Checking the key…"
        } else {
            "Saving…"
        })
    } else {
        let saved = agilo.saved && agilo.error.is_none();
        saved.then_some("Saved. New sessions use these settings.")
    };
    let news = news.map(|words| {
        let news = parts::hint(k, words).key(key("news"));
        news.role("status").label(words)
    });
    let error = agilo.error.as_ref();
    let error = error.map(|e| parts::error(k, e).key(key("error")));
    let needs_save = agilo.provider == Provider::Other || !has_key;
    let save = needs_save.then(|| {
        let save = widgets::secondary("Save")
            .disabled(agilo.saving)
            .on_press(save)
            .build(k)
            .key(key("save"));
        row().key(key("save-line")).child(save)
    });
    form.children(news).children(error).children(save)
}

fn new_key(agilo: &Agilo, key: &dyn Fn(&str) -> String, k: &Kit) -> El {
    let stored = agilo.stored.as_ref().is_some_and(|s| s.has_key);
    let placeholder = match agilo.provider {
        Provider::OpenRouter => "sk-or-…",
        Provider::Other if stored => "sk-…  (the stored key is for another API)",
        Provider::Other => "sk-…  (empty for a local server)",
    };
    parts::input(&agilo.key, "API key")
        .placeholder(placeholder)
        .secure()
        .disabled(agilo.saving)
        .on_edit(|s: &mut Shell| &mut s.get_mut::<Agilo>().key)
        .on_input_paste(|s: &mut Shell, _: &ClipboardContent, _: &mut Tx| {
            s.get_mut::<Agilo>().pasted = true;
            // The field takes the text itself.
            false
        })
        .on_change(key_changed)
        .on_submit(save)
        .build(k)
        .key(key("key"))
}

/// The stored key, masked, with a way to remove it.
fn stored_key(agilo: &Agilo, key: &dyn Fn(&str) -> String, k: &Kit) -> El {
    let hint = agilo.stored.as_ref().and_then(|s| s.key_hint.clone());
    let hint = hint.unwrap_or_else(|| "••••".to_owned());
    let line = row().w_full().flex_wrap().gap(8.0).center_y().child(
        text(hint.clone())
            .key(key("hint"))
            .label(format!("Stored key {hint}"))
            .font(k.ty.ui)
            .color(k.c.text_base),
    );
    let ask = |yes: bool| {
        move |s: &mut Shell| {
            s.get_mut::<Agilo>().removing = yes;
        }
    };
    if !agilo.removing {
        return line.child(
            IconButton::new(&icons::TRASH2)
                .variant(IconButtonVariant::Ghost)
                .label("Remove the stored key")
                .help("Remove the stored key")
                .disabled(agilo.saving)
                .on_press(ask(true))
                .build(k)
                .key(key("remove")),
        );
    }
    line.child(text("Remove the key?").font(k.ty.ui).color(k.c.text_base))
        .child(
            widgets::danger(k, "Remove")
                .on_press(remove_key)
                .build(k)
                .key(key("remove-yes")),
        )
        .child(
            widgets::secondary("Keep")
                .on_press(ask(false))
                .build(k)
                .key(key("remove-no")),
        )
}

/// What the Agent tab shows until an agent is set up.
pub(crate) fn tab(s: &Shell, cx: &mut rune::Cx<Shell>) -> El {
    use rune_kit::KitCx;
    let k = cx.kit();
    col()
        .key("vaults-agilo-tab")
        .w_full()
        .padding(16.0)
        .child(view(s, false, &k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(url: &str, model: &str, has_key: bool) -> AgiloSettingsView {
        AgiloSettingsView {
            base_url: url.to_owned(),
            model: model.to_owned(),
            has_key,
            key_hint: None,
            configured: true,
        }
    }

    fn filled(stored: AgiloSettingsView) -> Agilo {
        let mut agilo = Agilo::default();
        agilo.fill(stored);
        agilo
    }

    #[test]
    fn openrouter_needs_only_a_key() {
        let mut agilo = Agilo::default();
        let form = agilo.form();
        assert_eq!(form.url, OPENROUTER);
        assert_eq!(form.model, OPENROUTER_MODEL);
        assert_eq!(agilo.problem(&form), Some("Paste your OpenRouter API key"));
        agilo.key = TextEdit::new(" sk-or-137 ");
        let form = agilo.form();
        assert_eq!(form.key.as_deref(), Some("sk-or-137"));
        assert_eq!(agilo.problem(&form), None);
    }

    #[test]
    fn the_model_the_person_picked_stays() {
        let agilo = filled(stored(OPENROUTER, "maker/model-137", true));
        assert_eq!(agilo.provider, Provider::OpenRouter);
        assert_eq!(agilo.form().model, "maker/model-137");
        assert_eq!(agilo.problem(&agilo.form()), None, "the stored key is kept");
    }

    #[test]
    fn a_key_belongs_to_the_api_it_was_stored_for() {
        let mut agilo = filled(stored("http://localhost:137/v1", "m137", true));
        assert_eq!(agilo.provider, Provider::Other);
        assert!(agilo.has_key());
        agilo.provider = Provider::OpenRouter;
        assert!(!agilo.has_key());
        assert!(agilo.problem(&agilo.form()).is_some());
    }

    #[test]
    fn a_stored_key_is_only_for_its_address() {
        let mut agilo = filled(stored("http://localhost:137/v1", "m137", true));
        agilo.url = TextEdit::new(" http://localhost:137/v1/ ");
        assert!(agilo.has_key(), "it is the same one");
        for other in ["http://localhost:1370/v1", "https://localhost:137/v1", ""] {
            agilo.url = TextEdit::new(other);
            assert!(!agilo.has_key(), "{other}");
        }
        assert!(same_api(OPENROUTER, "https://openrouter.ai/api/v1/"));
        assert!(!same_api(OPENROUTER, DEFAULT_BASE_URL));
    }

    #[test]
    fn a_key_goes_only_to_the_api_it_was_typed_for() {
        let mut agilo = filled(stored("http://localhost:137/v1", "m137", true));
        agilo.url = TextEdit::new("http://localhost:1370/v1");
        agilo.key = TextEdit::new("sk-137");
        assert_eq!(agilo.form().key.as_deref(), Some("sk-137"));
        // Its field is gone again, but the text is still there.
        agilo.url = TextEdit::new("http://localhost:137/v1");
        assert_eq!(agilo.form().key, None);
    }

    #[test]
    fn another_api_needs_an_address_and_a_model() {
        let mut agilo = filled(stored("ftp://example.org", "", false));
        assert_eq!(
            agilo.problem(&agilo.form()),
            Some("The base URL must start with https:// or http://")
        );
        agilo.url = TextEdit::new("http://localhost:137/v1");
        assert_eq!(agilo.problem(&agilo.form()), Some("Enter the model name"));
        agilo.model = TextEdit::new("m137");
        assert_eq!(agilo.problem(&agilo.form()), None, "it needs no key");
    }

    #[test]
    fn without_its_key_another_api_stays_as_it_is_stored() {
        let mut agilo = filled(stored("http://localhost:137/v1", "m137", true));
        agilo.model = TextEdit::new("half typed");
        let form = agilo.form_without_key();
        assert_eq!((form.model.as_str(), form.clear), ("m137", true));
    }

    #[test]
    fn only_a_whole_openrouter_key_is_checked_by_itself() {
        let mut agilo = Agilo {
            key: TextEdit::new("sk-or-137"),
            ..Agilo::default()
        };
        assert!(!agilo.is_complete());
        agilo.key = TextEdit::new("sk-or-v1-137137137137137");
        assert!(agilo.is_complete());
        agilo.provider = Provider::Other;
        assert!(!agilo.is_complete());
    }
}
