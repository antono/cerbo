//! What another program does to the open vault.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;
use std::path::Path;

const PAGE: &str = "a1b2c3d4-0000-4000-8000-000000000137";

fn write_meta(folder: &Path, title: &str) {
    let text = format!(
        "@prefix schema: <https://schema.org/> .\n<cerbo:///{PAGE}> a schema:NoteDigitalDocument ;\n\tschema:name \"{title}\" .\n"
    );
    fs::write(folder.join("meta.ttl"), text).unwrap();
}

#[test]
fn the_tree_and_the_links_follow() {
    let setup = Setup::new().vault();
    let text = format!("# Index\n\n[To the import](cerbo:///{PAGE})\n");
    fs::write(setup.vault_path().join("vault").join(TEST_PAGE).join("page.md"), &text).unwrap();
    let app = start(setup);
    app.wait_state("open", &json!(TEST_PAGE));
    app.key("ctrl+e");
    app.wait_state("mode", &json!("Write"));
    let link = text.find("To the import").unwrap();
    let wait_link = |broken: bool| {
        app.wait(&format!("the link broken: {broken}"), || {
            let looks = app.probe("editor", json!({ "at": link + 1 }))["looks"].to_string();
            (looks.contains("Link") && looks.contains("BrokenLink") == broken).then_some(())
        });
    };
    wait_link(true);

    let folder = app.vault().join("vault").join(PAGE);
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("page.md"), "# Imported\n\n137\n").unwrap();
    write_meta(&folder, "Imported Outside");
    app.get_text("Imported Outside");
    wait_link(false);

    write_meta(&folder, "Renamed Outside");
    app.get_text("Renamed Outside");
    assert!(app.find_text("Imported Outside").is_none());

    fs::remove_dir_all(&folder).unwrap();
    app.wait("the page to go", || app.find_text("Renamed Outside").is_none().then_some(()));
    wait_link(true);
    assert_eq!(app.state("open"), json!(TEST_PAGE));
}

#[test]
fn a_page_shows_up_in_the_drawer_of_a_phone() {
    let app = start(Setup::new().vault());
    app.as_phone();
    app.click("header-sidebar");
    app.expect_on_screen("toolbar-vault");
    add_page(app.root(), &app.vault(), "Phone Outside", None, "137\n");
    let [x, y, w, h] = app.get_text("Phone Outside").bounds();
    let (width, height) = PHONE;
    assert!(x >= 0.0 && x + w <= f64::from(width) && y >= 0.0 && y + h <= f64::from(height), "{x},{y} {w}x{h}");
}
