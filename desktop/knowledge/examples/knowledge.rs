//! The knowledge area alone: `cargo run -p cerbo-ui-knowledge --example knowledge -- [VAULT]`.

fn main() {
    cerbo_test_driver::register_probe("knowledge.requests", |_| {
        let asked = cerbo_ui_knowledge::requests();
        serde_json::json!({ "backlinks": asked.backlinks, "outgoing": asked.outgoing, "similar": asked.similar })
    });
    cerbo_test_driver::standalone::run(cerbo_ui::AreaId::Knowledge, cerbo_ui_knowledge::launch);
}
