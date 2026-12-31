//! The message flow of `desktop/README.md`, in the example of `cerbo-ui`.
use cerbo_gtk_e2e::*;

fn start() -> App {
    Setup::new().program(Program::Example("flow")).start()
}

#[test]
fn a_background_answer_reaches_the_widget() {
    let app = start();
    app.click("flow-count");
    app.wait("the answer", || (app.get("flow-counted").text() == "Counted to 137").then_some(()));
}

#[test]
fn a_request_goes_to_its_owner_and_a_toast_button_sends_one() {
    let app = start();
    app.click("flow-toast");
    app.get_text("Said it");
    app.click_text("Undo");
    app.wait("the inbox", || (app.get("flow-counted").text() == "Asked for Step(-1)").then_some(()));
}

#[test]
fn a_contributed_hotkey_changes_the_state_and_the_news_arrives() {
    let app = start();
    app.key("ctrl+alt+m");
    app.wait("the news", || (app.get("flow-mode").text() == "write").then_some(()));
    app.wait_state("mode", &serde_json::json!("Write"));
}
