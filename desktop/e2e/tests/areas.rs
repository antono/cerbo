//! Every area starts alone (`cargo run -p cerbo-ui-<area> --example <area>`).
use cerbo_gtk_e2e::*;

fn alone(area: &'static str, widget: &str) {
    let app = Setup::new().program(Program::Example(area)).start();
    app.get(widget);
}

#[test]
fn every_area_starts_alone() {
    for (area, widget) in [
        ("shell", "area-shell-window"),
        ("tree", "area-tree-sidebar"),
        ("editor", "area-editor-editor"),
        ("preview", "area-preview-preview"),
        ("viewers", "area-viewers-database"),
        ("knowledge", "area-knowledge-links"),
        ("vaults", "area-vaults-vault-history"),
        ("agent", "area-agent-agent"),
    ] {
        alone(area, widget);
    }
}

#[test]
fn an_example_opens_a_copy_of_the_vault_it_is_given() {
    let vault = repo().join("test-vault.cerbo");
    let app = Setup::new().program(Program::Example("tree")).arg(vault.display().to_string()).start();
    app.wait("the vault", || app.state("vault").is_string().then_some(()));
    assert_eq!(app.state("vaults").as_array().map(Vec::len), Some(1));
}
