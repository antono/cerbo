//! Volo, the agent built into Cerbo (spec `volo-agent`): an ACP agent that
//! talks to an OpenAI-compatible Chat Completions API and whose only tools
//! are the session's MCP servers. The binary is `cerbo-volo`
//! (`src/bin/cerbo-volo.rs`); the logic is here so it is tested.

pub mod agent;
pub mod choices;
pub mod in_process;
pub mod mcp;
pub mod openai;
pub mod prompt;

pub use choices::choices_for_settings;
use cerbo_core::volo::VoloSettings;
use std::path::PathBuf;

/// Where `cerbo-volo` reads its settings: `$VOLO_CONFIG` (the daemon sets it
/// to the read-only copy in the agent home), else Cerbo's own config file.
pub fn settings_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("VOLO_CONFIG").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(cerbo_core::volo::path(&config.join("cerbo")))
}

/// The settings, or why Volo cannot run.
pub fn load_settings() -> Result<VoloSettings, String> {
    let file = settings_file().ok_or("Volo has no settings file: neither VOLO_CONFIG nor HOME is set")?;
    cerbo_core::volo::load_file(&file)?
        .ok_or_else(|| "Volo is not set up: give it a base URL, a model and an API key in the agent panel (or `cerbo agent volo`)".to_string())
}
