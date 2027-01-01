//! The agent the person picked last, in a small file of the app's settings.

use std::path::{Path, PathBuf};

use cerbo_core::rpc::AgentKind;
use cerbruno_backend::Lane;
use cerbruno_shell::Shell;

use crate::chat::Chat;

fn file(config_dir: &Path) -> PathBuf {
    config_dir.join("agent-tab.toml")
}

/// The name an agent has in the daemon's messages, such as `claude`.
pub fn name(agent: AgentKind) -> String {
    let name = serde_json::to_value(agent).ok();
    let name = name.as_ref().and_then(|name| name.as_str());
    name.unwrap_or_default().to_owned()
}

pub fn agent(name: &str) -> Option<AgentKind> {
    serde_json::from_value(name.into()).ok()
}

fn read(text: &str) -> Option<AgentKind> {
    let line = text.lines().find_map(|line| line.strip_prefix("agent"))?;
    let value = line.trim_start().strip_prefix('=')?.trim();
    agent(value.trim_matches('"'))
}

/// Read it while the window starts. A choice made meanwhile stays.
pub fn load(s: &mut Shell) {
    s.spawn(
        Lane::Files,
        |b| read(&std::fs::read_to_string(file(&b.dirs().config_dir)).ok()?),
        |s, agent, _| {
            let chat = s.get_mut::<Chat>();
            chat.chosen = chat.chosen.or(agent);
        },
    );
}

pub fn store(s: &mut Shell, agent: AgentKind) {
    s.spawn(
        Lane::Files,
        move |b| {
            let text = format!("agent = \"{}\"\n", name(agent));
            cerbo_core::fsio::write_atomic_str(&file(&b.dirs().config_dir), &text)
                .map_err(|e| e.to_string())
        },
        |s, stored, _| {
            if let Err(e) = stored {
                s.fail("The agent could not be remembered", e);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_names_the_agent() {
        assert_eq!(read("agent = \"claude\"\n"), Some(AgentKind::Claude));
        assert_eq!(read("# mine\nagent=\"agilo\""), Some(AgentKind::Agilo));
        assert_eq!(read("agent = \"other\""), None);
        assert_eq!(read(""), None);
        assert_eq!(name(AgentKind::Opencode), "opencode");
    }
}
