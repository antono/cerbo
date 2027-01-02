//! Draws the Agent tab after a talk with a scripted agent, to look at it:
//! `agent_shown [light] --settle --snap out.png`, with `--script events.json` and
//! what else Rune takes.

use std::time::{Duration, Instant};

use cerbo_core::agent::{AgentPermission, set_permission};
use cerbo_core::rpc::{AgentKind, Call, PageRef, SessionInfo};
use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_shell::{Plugin, Shell, Start, VaultChoice, app};
use cerbruno_testkit::{Daemon, TestHome};
use serde_json::{Value, json};

static PLUGINS: &[&Plugin] = &[&cerbruno_agent::PLUGIN];

fn script(page: &str) -> Value {
    let model = |id: &str, name: &str| json!({ "value": id, "name": name });
    json!({
        "config_options": [
            { "id": "model", "category": "model", "type": "select", "name": "Model",
              "currentValue": "m137",
              "options": [model("m137", "Large Model 137"), model("m138", "Small 138")] },
            { "id": "effort", "category": "thought_level", "type": "select", "name": "Effort",
              "currentValue": "medium",
              "options": [model("low", "Low"), model("medium", "Medium")] },
        ],
        "turns": [
            [
                { "do": "thought", "text": "The plans are in one page." },
                { "do": "tool_call", "id": "c1", "title": "mcp__cerbo__page_read",
                  "kind": "read", "status": "completed", "raw_input": { "page": page } },
                { "do": "tool_call", "id": "c2", "title": "cargo test", "kind": "execute",
                  "status": "failed", "raw_input": { "command": "cargo test" } },
                { "do": "text", "text": "## Plans\n\nThere are **137** plans in `Plans`:\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 137 |\n" },
                { "do": "usage", "used": 148_000, "size": 200_000, "cost": 1.37, "meta": {
                    "cerbo/spent": 1_370_000, "cerbo/estimated": true,
                    "cerbo/parts": [
                        { "label": "System prompt", "tokens": 13_700 },
                        { "label": "Tools", "tokens": 60_000 },
                        { "label": "Conversation", "tokens": 50_000 },
                        { "label": "Files", "tokens": 12_000 },
                    ] } },
            ],
            [
                { "do": "text", "text": "I will add a line." },
                { "do": "mcp_call", "tool": "page_update", "id": "c3", "arguments": {
                    "page": page, "content": "138 plans\n" } },
                { "do": "sleep", "ms": 60_000 },
            ],
        ],
    })
}

fn main() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "137 plans\n");
    let args: Vec<_> = std::env::args().collect();
    let has = |arg: &str| args.iter().any(|a| a == arg);
    let settings = UiSettings {
        theme: Some(if has("light") { "light" } else { "dark" }.into()),
        right_sidebar_visible: Some(true),
        right_panel_tab: Some("agent".into()),
        ..UiSettings::default()
    };
    save_ui_settings(home.dirs(), &settings).expect("saved");
    let id = vault.entry().id.clone();
    set_permission(home.dirs(), &id, AgentPermission::Approve).expect("saved");
    if !has("none") {
        home.agent(script(&page));
        let daemon = home.daemon();
        if !has("empty") {
            talk(&daemon, &id, &page);
        }
    }
    let start = Start {
        vault: VaultChoice::Folder(vault.path().into()),
        page: Some(page),
        wait: true,
        mobile: false,
    };
    let backend = home.backend();
    if has("none") {
        home.daemon();
    }
    backend.daemon().start();
    let begin = Instant::now();
    app(Shell::new(backend, PLUGINS, start))
        .settle_ready(Duration::from_secs(5), move |_| {
            begin.elapsed() > Duration::from_secs(2)
        })
        .run();
}

fn talk(daemon: &Daemon, vault: &str, page: &str) {
    let call = |call| daemon.call(call).expect("an answer");
    let session = call(Call::SessionCreate {
        vault: vault.to_owned(),
        agent: AgentKind::Opencode,
        resume_from: None,
        ephemeral: false,
        text_only: false,
    });
    let session: SessionInfo = serde_json::from_value(session).expect("a session");
    let pause = || std::thread::sleep(Duration::from_millis(1500));
    let quote = |comment: Option<&str>| PageRef {
        path: page.to_owned(),
        title: "Plans".into(),
        quote: comment.map(|_| "137 plans, and one more that nobody wrote down yet".into()),
        comment: comment.map(str::to_owned),
    };
    let says = [
        (
            format!("How many are in [Plans](cerbo:///{page})?"),
            vec![quote(None), quote(Some("Is that all?"))],
        ),
        ("Make it 138.".to_owned(), vec![]),
    ];
    for (text, context) in says {
        pause();
        call(Call::SessionSend {
            session: session.id.clone(),
            text,
            context,
            open: None,
            attachments: vec![],
        });
    }
    pause();
}
