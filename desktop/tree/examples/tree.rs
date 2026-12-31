//! The tree area alone: `cargo run -p cerbo-ui-tree --example tree -- [VAULT]`.

fn main() {
    cerbo_test_driver::standalone::run(cerbo_ui::AreaId::Tree, cerbo_ui_tree::launch);
}
