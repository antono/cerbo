//! What the agent asks to do, and what it changed.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};

/// Write the page as `Alpha costs <price>.`
fn write_price(page: &str, price: &str) -> Value {
    let content = VENDORS.replace("100", price);
    json!({ "do": "mcp_call", "tool": "page_update", "arguments": { "page": page, "content": content } })
}

/// The agent wants to change the open page.
fn asking() -> (App, String) {
    let (app, page) = start_at_vendors(|page| json!({ "turns": [[write_price(page, "137")]] }));
    permit(&app, "approve");
    say(&app, "Update the price");
    app.get("agent-approve");
    (app, page)
}

#[test]
fn an_approved_change_is_applied_and_the_open_page_follows() {
    let (app, page) = asking();
    assert_eq!(app.get("agent-approval-title").text(), "Edit page");
    let card = app.get("agent-approval-card");
    assert!(card.has_class("pending"));
    let blocks = all(&app, "agent-approval-diff-block");
    let of = |class: &str| blocks.iter().find(|b| b.has_class(class)).map(|b| b.text().to_owned());
    assert_eq!(of("diff-removed").as_deref(), Some("-Alpha costs 100."));
    assert_eq!(of("diff-added").as_deref(), Some("+Alpha costs 137."));
    assert!(of("diff-hunk").is_some_and(|t| t.starts_with("@@")));
    assert!(page_file(&app, &page).contains("100"), "nothing is written while it waits");
    app.wait_state("agentBadge", &json!("WaitingForApproval"));
    app.screenshot("agent-approval.png");

    // The tab tells of it also while the panel is hidden.
    app.click("header-right-panel");
    app.gone("agent-approval-card");
    assert_eq!(app.state("agentBadge"), json!("WaitingForApproval"));
    show(&app);

    answer(&app, true);
    wait_text(&app, "agent-approval-outcome", "Applied");
    assert!(app.get("agent-approval-card").has_class("approved"));
    app.gone("agent-approve");
    app.wait("the file", || page_file(&app, &page).contains("137").then_some(()));
    box_of(&app, "page-preview", "Alpha costs 137.");
    wait_idle(&app);
    app.wait_state("agentBadge", &json!("Connected"));
}

#[test]
fn a_rejected_change_is_not_made_and_the_agent_is_told() {
    let (app, page) = asking();
    answer(&app, false);
    wait_text(&app, "agent-approval-outcome", "Rejected");
    assert!(app.get("agent-approval-card").has_class("rejected"));
    wait_reply(&app, "mcp_result:");
    assert!(replies(&app).to_lowercase().contains("reject"), "{}", replies(&app));
    wait_idle(&app);
    assert!(page_file(&app, &page).contains("100"));
    assert!(app.find("agent-page-link").is_none());
}

#[test]
fn a_request_ends_with_its_turn() {
    let (app, page) = asking();
    app.click("agent-cancel");
    wait_text(&app, "agent-approval-outcome", "Cancelled");
    app.gone("agent-approve");
    assert!(page_file(&app, &page).contains("100"));
}

#[test]
fn a_request_nobody_answers_times_out() {
    let setup = setup(&json!({}));
    let page = add_page(setup.root(), &setup.vault_path(), "Vendors", None, VENDORS);
    script(setup.root(), "opencode", &json!({ "turns": [[write_price(&page, "137")]] }));
    let file = setup.root().join("config/cerbo/agents.toml");
    let agents = std::fs::read_to_string(&file).unwrap();
    setup.config("agents.toml", &format!("approval_timeout_secs = 2\n{agents}"));
    let app = open(setup);
    permit(&app, "approve");
    say(&app, "Update the price");
    wait_text(&app, "agent-approval-outcome", "Timed out");
    assert!(page_file(&app, &page).contains("100"));
}

#[test]
fn a_tool_of_the_agent_is_asked_about_by_its_name() {
    let app = start(json!({ "turns": [[{ "do": "permission", "title": "Run ls" }]] }));
    permit(&app, "approve");
    say(&app, "List them");
    assert_eq!(app.get("agent-approval-title").text(), "Use tool: Run ls");
    assert_eq!(app.get("agent-approval-summary").text(), "edit");
    answer(&app, true);
    wait_reply(&app, "permission: selected allow");
}

#[test]
fn two_writes_in_one_turn_are_one_diff_of_words() {
    let (app, page) = start_at_vendors(
        |page| json!({ "turns": [[write_price(page, "999 in the draft"), write_price(page, "137")]] }),
    );
    permit(&app, "auto");
    say(&app, "Update the price");
    wait_text(&app, "agent-page-title", "Changed: Vendors");
    wait_idle(&app);
    assert_eq!(all(&app, "agent-page-link").len(), 1);
    assert!(page_file(&app, &page).contains("137"));
    app.click("agent-page-link");
    app.wait_state("mainView", &json!("diff"));
    assert_eq!(app.get("object-diff-title").text(), "Vendors");
    assert_eq!(app.get("object-diff-about").text(), "Changes by the agent");
    app.get("object-diff-runs");
    let shown = inside(&app, "object-diff-runs");
    assert!(shown.contains("100") && shown.contains("137") && !shown.contains("draft"), "{shown}");
    app.screenshot("agent-diff.png");
    app.click("object-diff-close");
    app.wait_state("mainView", &json!("preview"));
}

#[test]
fn a_new_database_shows_a_part_for_every_file() {
    let app = start(json!({ "turns": [[
        { "do": "mcp_call", "tool": "database_create", "arguments": { "title": "Prices" } },
    ]] }));
    permit(&app, "auto");
    say(&app, "Make a database");
    wait_text(&app, "agent-page-title", "Changed: Prices");
    wait_idle(&app);
    app.click("agent-page-link");
    app.wait_state("mainView", &json!("diff"));
    app.get("object-diff-file-heading");
    let headings = texts(&app, "object-diff-file-heading");
    assert!(headings.len() >= 2, "{headings:?}");
    assert!(headings.iter().all(|h| !h.contains(".csv")), "a table is named by its title: {headings:?}");
    assert_eq!(all(&app, "object-diff-file").len(), headings.len());
}

#[test]
fn a_request_can_be_answered_on_a_phone() {
    let (app, _) = asking();
    phone(&app);
    for part in ["agent-approval-title", "agent-approve", "agent-reject"] {
        app.expect_on_screen(part);
    }
    app.screenshot("agent-approval-phone.png");
    answer(&app, true);
    wait_text(&app, "agent-approval-outcome", "Applied");
    wait_idle(&app);
    app.click("agent-page-link");
    app.wait_state("mainView", &json!("diff"));
    app.wait_state("rightShown", &json!(false));
    app.expect_on_screen("object-diff-close");
    app.screenshot("agent-diff-phone.png");
}
