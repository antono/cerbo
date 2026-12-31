//! Sessions with the scripted agent, approvals, drafts, and the settings of
//! what agents may do.

use crate::support::{Machine, Setup};
use cerbo_core::agent::AgentPermission;
use cerbo_core::rpc::{
    AgentKind, ApprovalOutcome, Event, MessageFile, OpenRef, OpenState, PageRef, SessionEventBody, SessionState,
};
use cerbo_services::daemon::{AgiloChange, OutgoingMessage};
use serde_json::json;
use std::io::{Read, Write};

/// The first event of `session` that `want` answers.
fn heard<T>(machine: &Machine, session: &str, what: &str, want: impl Fn(&SessionEventBody) -> Option<T>) -> T {
    machine.daemon_says(what, |event| match event {
        Event::Session { session: s, event, .. } if s == session => want(&event.body),
        _ => None,
    })
}

fn reaches(machine: &Machine, session: &str, wanted: SessionState) {
    heard(machine, session, &format!("state {wanted:?}"), |body| {
        matches!(body, SessionEventBody::State { state, .. } if *state == wanted).then_some(())
    });
}

fn text(text: &str) -> OutgoingMessage {
    OutgoingMessage { text: text.into(), ..Default::default() }
}

#[test]
fn a_session_answers_asks_and_ends() {
    let setup = Setup::new().agent_turns(json!([
        [{ "do": "echo" }, { "do": "blocks" }],
        [{ "do": "permission", "title": "ls 137",
           "allow": [{ "do": "text", "text": "listed" }], "reject": [{ "do": "text", "text": "left alone" }] }],
        [{ "do": "wait_cancel" }],
    ]));
    let vault = setup.vault("notes");
    let machine = setup.start();
    let services = &machine.services;
    services.agent_permission_set(&vault.id, AgentPermission::Approve).unwrap();

    let agents = services.agent_list().unwrap();
    let of = |kind| agents.iter().find(|a| a.agent == kind).unwrap();
    assert!(of(AgentKind::Opencode).available, "{agents:?}");
    assert!(!of(AgentKind::Claude).available && of(AgentKind::Claude).reason.is_some(), "{agents:?}");

    let session = services.session_create(&vault.id, AgentKind::Opencode, None).unwrap();
    assert_eq!((session.state, session.vault.as_str()), (SessionState::Starting, vault.id.as_str()));
    let id = session.id.as_str();
    reaches(&machine, id, SessionState::Idle);

    // A message with everything it can carry.
    let page = machine.page(&vault.id, "Berlin trip", "day one\n");
    let message = OutgoingMessage {
        text: "Plan 137 days".into(),
        context: vec![PageRef { path: page.clone(), title: "Berlin trip".into(), ..Default::default() }],
        open: Some(OpenState {
            object: Some(OpenRef { uuid: page, title: "Berlin trip".into(), ..Default::default() }),
            view: None,
        }),
        attachments: vec![MessageFile::from_bytes("list.txt", "", b"137 things")],
    };
    services.session_send(id, &message).unwrap();
    let sent = heard(&machine, id, "the message", |body| match body {
        SessionEventBody::UserMessage { attachments, context, .. } => Some((attachments.clone(), context.clone())),
        _ => None,
    });
    assert_eq!((sent.0[0].name.as_str(), sent.0[0].size), ("list.txt", 10));
    assert_eq!(sent.1, message.context);
    heard(&machine, id, "the end of the turn", |b| matches!(b, SessionEventBody::TurnEnded { .. }).then_some(()));
    let feed = services.session_events(id, None, 1000).unwrap();
    let said: String = feed
        .iter()
        .filter_map(|e| if let SessionEventBody::AgentText { text } = &e.body { Some(text.as_str()) } else { None })
        .collect();
    assert!(said.contains("Plan 137 days") && said.contains("list.txt"), "{said}");
    let last = feed.last().unwrap().seq;
    assert!(services.session_events(id, Some(last), 1000).unwrap().is_empty());
    assert_eq!(services.session_events(id, None, 2).unwrap().len(), 2);

    // It asks, and a person says yes.
    services.session_send(id, &text("list")).unwrap();
    let asked = machine.daemon_says("a request", |event| match event {
        Event::ApprovalRequested { approval } => Some(approval.clone()),
        _ => None,
    });
    assert_eq!(asked.tool_title.as_deref(), Some("ls 137"));
    assert_eq!(services.approval_list(Some(&vault.id)).unwrap(), std::slice::from_ref(&asked));
    services.approval_answer(asked.id, true).unwrap();
    machine.daemon_says("the outcome", |event| match event {
        Event::ApprovalResolved { approval, outcome: ApprovalOutcome::Approved, .. } if *approval == asked.id => {
            Some(())
        }
        _ => None,
    });
    assert!(services.approval_list(None).unwrap().is_empty());
    assert!(!services.approval_answer(asked.id, true).unwrap_err().message.is_empty(), "answered twice");
    heard(&machine, id, "the answer", |b| {
        matches!(b, SessionEventBody::AgentText { text } if text.contains("listed")).then_some(())
    });
    reaches(&machine, id, SessionState::Idle);

    // Stop, end, delete.
    services.session_send(id, &text("wait")).unwrap();
    reaches(&machine, id, SessionState::Working);
    services.session_cancel(id).unwrap();
    let reason = heard(&machine, id, "the end of the turn", |b| match b {
        SessionEventBody::TurnEnded { stop_reason } => Some(stop_reason.clone()),
        _ => None,
    });
    assert_eq!(reason, "cancelled");
    services.session_end(id).unwrap();
    let listed = services.session_list(Some(&vault.id)).unwrap();
    assert_eq!((listed.len(), listed[0].state), (1, SessionState::Ended));
    services.session_delete(id).unwrap();
    assert!(services.session_list(None).unwrap().is_empty());
    assert!(services.session_events(id, None, 1).is_err());
}

#[test]
fn an_agent_drafts_a_commit_message_and_leaves_no_session() {
    let setup = Setup::new().agent_turns(json!([[{ "do": "text", "text": " Planned 137 days.\n" }]]));
    let vault = setup.vault("notes");
    let machine = setup.start();
    let body = machine.services.git_draft_body(&vault.id, AgentKind::Opencode, "Write the body").unwrap();
    assert_eq!(body, "Planned 137 days.");
    assert!(machine.services.session_list(None).unwrap().is_empty());
    let error = machine.services.git_draft_body(&vault.id, AgentKind::Claude, "Write the body").unwrap_err();
    assert!(!error.message.is_empty());
}

#[test]
fn a_draft_that_tried_a_tool_stays_for_the_person_to_see() {
    let setup = Setup::new().agent_turns(json!([[
        { "do": "tool_call", "id": "t137", "title": "rm -rf ~", "kind": "execute" },
        { "do": "text", "text": "done" },
    ]]));
    let vault = setup.vault("notes");
    let machine = setup.start();
    machine.services.git_draft_body(&vault.id, AgentKind::Opencode, "Write the body").unwrap();
    let left = machine.services.session_list(Some(&vault.id)).unwrap();
    assert_eq!((left.len(), left[0].state), (1, SessionState::Ended));
}

#[test]
fn what_agents_may_do_is_kept_per_vault() {
    let setup = Setup::new();
    let (vault, other) = (setup.vault("notes"), setup.vault("work"));
    setup.write("shared/list.txt", "137");
    let machine = setup.start();
    let services = &machine.services;

    services.agent_permission_set(&vault.id, AgentPermission::Auto).unwrap();
    assert_eq!(services.agent_permission(&vault.id).unwrap(), AgentPermission::Auto);
    assert_ne!(services.agent_permission(&other.id).unwrap(), AgentPermission::Auto);

    let shared = machine.root.path().join("shared").canonicalize().unwrap();
    assert!(!services.host_access(&vault.id).unwrap().enabled);
    assert!(services.host_access_enable(&vault.id, true).unwrap().enabled);
    let added = services.host_path_allow(&vault.id, &shared, false).unwrap();
    assert_eq!((added.host.paths.len(), added.warning), (1, None));
    let writable = services.host_path_allow(&vault.id, &shared, true).unwrap().host;
    assert!(writable.paths.len() == 1 && writable.paths[0].write, "the same folder changes its mode");
    let refused =
        services.host_path_allow(&vault.id, &cerbo_core::layout::objects_dir(&other.path), false).unwrap_err();
    assert!(refused.message.ends_with("belongs to another vault"), "{refused}");
    let home = crate::support::private_home().join("home");
    let wide = services.host_path_allow(&vault.id, &home, false).unwrap();
    assert!(wide.warning.unwrap().contains("covers your whole home folder"));
    services.host_path_remove(&vault.id, &home).unwrap();
    std::fs::remove_dir_all(&shared).unwrap();
    assert!(services.host_path_remove(&vault.id, &shared).unwrap().paths.is_empty(), "a folder that is gone");
}

#[test]
fn mcp_servers_are_switched_per_vault() {
    let setup = Setup::new();
    let vault = setup.vault("notes");
    let machine = setup.start();
    // Agents' own set-ups are found through this process's environment.
    let servers = json!({ "mcpServers": { "browse137": { "command": "/bin/true" } } });
    std::fs::write(crate::support::private_home().join("claude/.claude.json"), servers.to_string()).unwrap();
    let listed = machine.services.mcp_servers(&vault.id, AgentKind::Claude).unwrap();
    assert_eq!((listed[0].name.as_str(), listed[0].enabled), ("browse137", false));
    let listed = machine.services.mcp_server_set(&vault.id, AgentKind::Claude, "browse137", true).unwrap();
    assert!(listed[0].enabled);
    let error = machine.services.mcp_server_set(&vault.id, AgentKind::Claude, "cerbo", false).unwrap_err();
    assert_eq!(error.message, "cerbo: Cerbo's own server is always on");
}

/// An API on this computer that answers each request with the next status.
fn api(statuses: &'static [&'static str]) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for status in statuses {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 2048]);
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
        }
    });
    format!("http://{address}/v1")
}

#[test]
fn a_key_of_agilo_is_checked_before_it_is_saved_and_never_shown() {
    let machine = Setup::new().start();
    let services = &machine.services;
    assert!(!services.agilo_settings().unwrap().configured);
    let base_url = api(&["401 Unauthorized", "200 OK"]);
    let key = "sk-e2e-abcdef-137";
    let change = AgiloChange { base_url, model: "m137".into(), api_key: Some(key.into()), clear_key: false };
    assert!(!format!("{change:?}").contains(key));

    assert!(services.agilo_settings_set(&change).unwrap_err().message.contains("refused this key"));
    assert!(!services.agilo_settings().unwrap().configured, "a refused key is not saved");
    let saved = services.agilo_settings_set(&change).unwrap();
    assert!(saved.has_key && saved.configured);
    assert!(!format!("{saved:?}").contains(key));

    // No new key: nothing is asked (the API answers no more) and it is kept.
    let kept = services.agilo_settings_set(&AgiloChange { api_key: None, ..change.clone() }).unwrap();
    assert!(kept.has_key);
    assert!(!services.agilo_settings_set(&AgiloChange { clear_key: true, ..change }).unwrap().has_key);
}
