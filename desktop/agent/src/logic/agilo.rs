//! The set-up of Agilo, the agent built into Cerbo. The stored key never comes
//! back: only whether there is one, and a masked hint.

use cerbo_core::agilo::{AgiloSettingsView, is_openrouter};
use cerbo_services::daemon::AgiloChange;
use std::time::Duration;

pub const OPENAI_URL: &str = "https://api.openai.com/v1";
const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";
/// Picks a model for each request, so nobody has to choose one at first.
const OPENROUTER_MODEL: &str = "openrouter/auto";
pub const OPENROUTER_KEYS: &str = "https://openrouter.ai/keys";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Provider {
    /// Only the key is asked.
    #[default]
    OpenRouter,
    /// Any API that works like OpenAI's.
    Other,
}

/// The provider the form opens with.
pub fn provider(settings: &AgiloSettingsView) -> Provider {
    if settings.configured && !is_openrouter(&settings.base_url) { Provider::Other } else { Provider::OpenRouter }
}

/// Whether the stored key is one for `provider`.
pub fn has_key(settings: &AgiloSettingsView, provider: Provider) -> bool {
    settings.has_key && is_openrouter(&settings.base_url) == (provider == Provider::OpenRouter)
}

/// What the person typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fields {
    pub provider: Provider,
    pub base_url: String,
    pub model: String,
    pub key: String,
}

/// What to save, or why it cannot be.
pub fn change(fields: &Fields, stored: &AgiloSettingsView) -> Result<AgiloChange, &'static str> {
    let key = fields.key.trim();
    let (base_url, model) = match fields.provider {
        Provider::OpenRouter => openrouter(stored),
        Provider::Other => (fields.base_url.trim().into(), fields.model.trim().into()),
    };
    if is_openrouter(&base_url) && key.is_empty() && !has_key(stored, Provider::OpenRouter) {
        return Err("Paste your OpenRouter API key");
    }
    let host = base_url.strip_prefix("https://").or(base_url.strip_prefix("http://"));
    if host.is_none_or(|h| h.is_empty() || h.contains(char::is_whitespace)) {
        return Err("The base URL must start with https:// or http://");
    }
    if model.is_empty() {
        return Err("Enter the model name");
    }
    Ok(AgiloChange { base_url, model, api_key: (!key.is_empty()).then(|| key.into()), clear_key: false })
}

/// Take the key away and leave the rest as it is stored.
pub fn without_key(stored: &AgiloSettingsView) -> AgiloChange {
    AgiloChange {
        base_url: stored.base_url.clone(),
        model: stored.model.clone(),
        api_key: None,
        clear_key: true,
    }
}

/// A model chosen on OpenRouter before stays.
fn openrouter(stored: &AgiloSettingsView) -> (String, String) {
    let keep = stored.configured && is_openrouter(&stored.base_url) && !stored.model.trim().is_empty();
    (OPENROUTER_URL.into(), if keep { stored.model.clone() } else { OPENROUTER_MODEL.into() })
}

/// How long typing must stop before a typed key is checked.
pub const TYPING_PAUSE: Duration = Duration::from_millis(800);

/// Whether the key is saved without a press on Save: OpenRouter needs nothing
/// else, and the text is long enough to be a whole key (they have about 73
/// characters).
pub fn saves_itself(provider: Provider, key: &str) -> bool {
    provider == Provider::OpenRouter && key.trim().len() >= 20
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(base_url: &str, model: &str, has_key: bool) -> AgiloSettingsView {
        AgiloSettingsView { base_url: base_url.into(), model: model.into(), has_key, key_hint: None, configured: true }
    }

    fn nothing() -> AgiloSettingsView {
        AgiloSettingsView { configured: false, ..stored(OPENAI_URL, "", false) }
    }

    fn other(base_url: &str, model: &str, key: &str) -> Fields {
        Fields { provider: Provider::Other, base_url: base_url.into(), model: model.into(), key: key.into() }
    }

    fn openrouter_key(key: &str) -> Fields {
        Fields { key: key.into(), ..Default::default() }
    }

    #[test]
    fn the_form_opens_on_openrouter_unless_another_api_is_stored() {
        assert_eq!(provider(&nothing()), Provider::OpenRouter);
        assert_eq!(provider(&stored("http://localhost:11434/v1", "m", false)), Provider::Other);
        assert_eq!(provider(&stored(OPENROUTER_URL, "m", true)), Provider::OpenRouter);
    }

    #[test]
    fn another_api_needs_an_address_and_a_model() {
        let ok = change(&other(" http://localhost:11434/v1 ", " m137 ", ""), &nothing()).unwrap();
        assert_eq!((ok.base_url.as_str(), ok.model.as_str()), ("http://localhost:11434/v1", "m137"));
        assert_eq!((ok.api_key, ok.clear_key), (None, false), "an empty field keeps the stored key");
        assert_eq!(change(&other(OPENAI_URL, "m", " sk-137 "), &nothing()).unwrap().api_key.unwrap(), "sk-137");
        assert!(change(&other("api.openai.com", "m", ""), &nothing()).unwrap_err().contains("https://"));
        assert!(change(&other("https://", "m", ""), &nothing()).is_err());
        assert!(change(&other(OPENAI_URL, " ", ""), &nothing()).unwrap_err().contains("model"));
    }

    #[test]
    fn openrouter_needs_only_a_key() {
        assert!(change(&openrouter_key(""), &nothing()).unwrap_err().contains("OpenRouter API key"));
        let first = change(&openrouter_key("sk-or-137"), &nothing()).unwrap();
        assert_eq!((first.base_url.as_str(), first.model.as_str()), (OPENROUTER_URL, OPENROUTER_MODEL));
        let model = |s: &AgiloSettingsView| change(&openrouter_key("k"), s).unwrap().model;
        assert_eq!(model(&stored(OPENROUTER_URL, "x/model-137", true)), "x/model-137");
        assert_eq!(model(&stored(OPENAI_URL, "gpt-137", true)), OPENROUTER_MODEL);
        assert!(change(&openrouter_key(""), &stored(OPENROUTER_URL, "m", true)).is_ok());
        assert!(change(&openrouter_key(""), &stored(OPENAI_URL, "m", true)).is_err(), "a key for another API");
    }

    #[test]
    fn a_stored_key_shows_for_its_own_provider() {
        assert!(has_key(&stored(OPENROUTER_URL, "m", true), Provider::OpenRouter));
        assert!(!has_key(&stored(OPENROUTER_URL, "m", true), Provider::Other));
        assert!(has_key(&stored(OPENAI_URL, "m", true), Provider::Other));
        assert!(!has_key(&stored(OPENAI_URL, "m", false), Provider::Other));
        let cleared = without_key(&stored(OPENAI_URL, "m137", true));
        assert_eq!((cleared.model.as_str(), cleared.clear_key), ("m137", true));
    }

    #[test]
    fn a_whole_openrouter_key_saves_itself() {
        assert!(saves_itself(Provider::OpenRouter, &format!(" {} ", "x".repeat(20))));
        assert!(!saves_itself(Provider::OpenRouter, "sk-or-v1-137"));
        assert!(!saves_itself(Provider::Other, &"x".repeat(137)));
    }
}
