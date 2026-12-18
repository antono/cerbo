//! Agilo, the agent built into Cerbo (spec `agilo-agent`): an ACP agent that
//! talks to an OpenAI-compatible Chat Completions API and whose only tools
//! are the session's MCP servers. The binary is `cerbo-agilo`
//! (`src/bin/cerbo-agilo.rs`); the logic is here so it is tested.

pub mod agent;
pub mod choices;
pub mod in_process;
pub mod mcp;
pub mod openai;
pub mod prompt;

pub use choices::choices_for_settings;
use cerbo_core::agilo::AgiloSettings;
use std::path::PathBuf;

/// Where `cerbo-agilo` reads its settings: `$AGILO_CONFIG` (the daemon sets it
/// to the read-only copy in the agent home), else Cerbo's own config file.
pub fn settings_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("AGILO_CONFIG").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(cerbo_core::agilo::path(&config.join("cerbo")))
}

/// The settings, or why Agilo cannot run.
pub fn load_settings() -> Result<AgiloSettings, String> {
    let file = settings_file().ok_or("Agilo has no settings file: neither AGILO_CONFIG nor HOME is set")?;
    cerbo_core::agilo::load_file(&file)?
        .ok_or_else(|| "Agilo is not set up: give it a base URL, a model and an API key in the agent panel (or `cerbo agent agilo`)".to_string())
}
