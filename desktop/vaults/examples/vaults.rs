//! The vaults area alone: `cargo run -p cerbo-ui-vaults --example vaults -- [VAULT]`.

fn main() {
    cerbo_test_driver::standalone::run(cerbo_ui::AreaId::Vaults, cerbo_ui_vaults::launch);
}
