//! The agent area alone: `cargo run -p cerbo-ui-agent --example agent -- [VAULT]`.

fn main() {
    cerbo_test_driver::standalone::run(cerbo_ui::AreaId::Agent, cerbo_ui_agent::launch);
}
