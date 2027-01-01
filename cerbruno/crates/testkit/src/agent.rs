//! Agents that need no model and no network.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use cerbo_core::rpc::AgentKind;
use serde_json::{Value, json};

use crate::{TestHome, programs};

const FAKE_AGENT_ENV: &str = "CERBO_E2E_FAKE_AGENT";
const AGILO_ENV: &str = "CERBO_E2E_AGILO";
const ALL: [AgentKind; 5] = [
    AgentKind::Opencode,
    AgentKind::Claude,
    AgentKind::Agilo,
    AgentKind::Codex,
    AgentKind::Antigravity,
];

/// The name of `kind` in `agents.toml`.
fn name(kind: AgentKind) -> String {
    let name = serde_json::to_value(kind).expect("a name");
    name.as_str().expect("a text").to_owned()
}

fn login_file(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Opencode => "data/opencode/auth.json",
        AgentKind::Claude => "claude/.credentials.json",
        AgentKind::Codex => "codex/auth.json",
        AgentKind::Antigravity => "home/.gemini/antigravity-cli/antigravity-oauth-token",
        AgentKind::Agilo => "config/cerbo/agilo.toml",
    }
}

fn settings(home: &TestHome) -> PathBuf {
    home.dirs().config_dir.join("agents.toml")
}

/// Settings with no agent, so that none of the person's is found on `PATH`.
pub(crate) fn write_none(home: &TestHome) {
    let mut agents = toml::Table::new();
    agents.insert("sandbox".into(), "none".into());
    for kind in ALL {
        let nowhere = home.path().join("missing").join(name(kind));
        agents.insert(name(kind), nowhere.display().to_string().into());
    }
    let file = toml::Table::from_iter([("agent".to_owned(), agents.into())]);
    std::fs::write(settings(home), file.to_string()).expect("written settings");
}

fn change(home: &TestHome, change: impl FnOnce(&mut toml::Table)) {
    let text = std::fs::read_to_string(settings(home)).expect("the settings of the kit");
    let mut file: toml::Table = text.parse().expect("the settings of the kit");
    change(
        file["agent"]
            .as_table_mut()
            .expect("the settings of the kit"),
    );
    std::fs::write(settings(home), file.to_string()).expect("written settings");
}

impl TestHome {
    /// OpenCode is installed and signed in, and does what `script` says from
    /// its next session on. The steps are in `cerboid/src/bin/fake-acp-agent.rs`.
    pub fn agent(&self, script: Value) {
        self.agent_as(AgentKind::Opencode, script);
    }

    /// [`TestHome::agent`] as another agent.
    pub fn agent_as(&self, kind: AgentKind, script: Value) {
        assert!(kind != AgentKind::Agilo, "Agilo is real: use `agilo()`");
        let given = std::env::var_os(FAKE_AGENT_ENV);
        let program = programs::of_main_workspace("cerbo-fake-agent", FAKE_AGENT_ENV, given);
        change(self, |agents| {
            agents.insert(name(kind), program.display().to_string().into());
        });
        self.sign_in(kind);
        let folder = self.path().join("data/cerbo/agents").join(name(kind));
        self.write_json(folder.join("home/fake-acp-script.json"), &script);
    }

    /// Write the file by which the daemon tells that `kind` is signed in.
    fn sign_in(&self, kind: AgentKind) {
        let content = match kind {
            AgentKind::Antigravity => json!({ "token": {
                "access_token": "test", "token_type": "Bearer", "expiry": "2099-01-01T00:00:00Z",
            }}),
            _ => json!({}),
        };
        self.write_json(self.path().join(login_file(kind)), &content);
    }

    /// `kind` stays installed and is not signed in any more.
    pub fn sign_out(&self, kind: AgentKind) {
        std::fs::remove_file(self.path().join(login_file(kind)))
            .expect("an agent that is signed in");
    }

    /// Agilo, the agent built into Cerbo, is there and not set up yet. A
    /// [`crate::ModelServer`] can be its model.
    pub fn agilo(&self) {
        let given = std::env::var_os(AGILO_ENV);
        let program = programs::of_main_workspace("cerbo-agilo", AGILO_ENV, given);
        change(self, |agents| {
            agents.insert("agilo".into(), program.display().to_string().into());
        });
    }

    /// OpenCode's own settings, such as `{"mcp": {..}}`.
    pub fn opencode_settings(&self, settings: Value) {
        self.write_json(self.path().join("config/opencode/opencode.json"), &settings);
    }

    /// Run agents in the real sandbox instead of none.
    pub fn sandbox(&self) {
        let bwrap = std::env::var_os("CERBO_BWRAP").unwrap_or_else(|| "bwrap".into());
        let works = Command::new(&bwrap)
            .args(["--unshare-all", "--ro-bind", "/", "/", "true"])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        assert!(works, "this test needs a working bubblewrap: {bwrap:?}");
        change(self, |agents| {
            agents.insert("sandbox".into(), "bwrap".into());
        });
    }

    fn write_json(&self, path: PathBuf, value: &Value) {
        std::fs::create_dir_all(path.parent().expect("a file in a folder")).expect("a folder");
        std::fs::write(path, value.to_string()).expect("a written file");
    }
}
