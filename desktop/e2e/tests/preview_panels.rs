//! The outline and the attachments, with the area alone.

mod preview_files;

use cerbo_gtk_e2e::*;
use preview_files::*;
use serde_json::json;

fn headings(app: &App) -> Vec<String> {
    let rows = app.tree().into_iter().filter(|n| n.name() == "outline-item" && n.visible());
    rows.map(|n| n.0["tooltip"].as_str().unwrap_or_default().to_owned()).collect()
}

fn current(app: &App) -> Option<String> {
    let mut rows = app.tree().into_iter().filter(|n| n.name() == "outline-item");
    rows.find(|n| n.has_class("current")).map(|n| n.0["tooltip"].as_str().unwrap_or_default().to_owned())
}

fn chapters() -> String {
    let mut text = "Before all.\n\n```\n# not a heading\n```\n\nThe Book\n========\n\n##\n\n".to_string();
    for i in 1..=30 {
        text.push_str(&format!("## Chapter {i}\n\n### Part {i}\n\n{}", "Words of it.\n\n".repeat(6)));
    }
    text
}

#[test]
fn the_outline_lists_and_jumps() {
    let it = alone(&[("Book", &chapters()), ("Plain", "Only words.\n")]);
    let app = &it.app;
    it.open_page(0);
    text_at(app, "The Book");
    app.click_text("Outline");
    let listed = app.wait("the headings", || Some(headings(app)).filter(|h| !h.is_empty()));
    assert_eq!(listed.len(), 61);
    assert_eq!(listed[..3], ["The Book", "Chapter 1", "Part 1"]);
    // Each level is a step further in.
    let labels: Vec<f64> = ["The Book", "Chapter 1", "Part 1"].map(|t| app.get_text(t).bounds()[0]).to_vec();
    assert!(labels[0] < labels[1] && labels[1] < labels[2], "{labels:?}");
    app.screenshot("preview-outline.png");

    app.click_text("Chapter 5");
    app.wait_state("heading", &json!(9));
    app.wait("the mark", || (current(app).as_deref() == Some("Chapter 5")).then_some(()));
    app.click_text("preview");
    wait_at_top(app, "Chapter 5");
    // A reader who scrolls on is in another one.
    app.wheel("page-preview", 8);
    app.wait("a later heading", || (app.state("heading").as_u64() > Some(9)).then_some(()));
    app.wheel("page-preview", -100);
    app.wait_state("heading", &json!(null));

    it.open_page(1);
    app.click_text("Outline");
    assert_eq!(app.get("outline-empty").text(), "This page has no headings.");
}

#[test]
fn the_last_heading_stays_marked_after_a_jump() {
    let it = alone(&[("Book", &format!("{}\n## Last\n\nEnd.\n", chapters()))]);
    let app = &it.app;
    it.open_page(0);
    text_at(app, "The Book");
    app.click_text("Outline");
    app.wait("the headings", || (headings(app).len() == 62).then_some(()));
    app.wheel("outline-panel", 60);
    app.click_text("Last");
    app.wait_state("heading", &json!(61));
    app.click_text("preview");
    app.get("page-preview");
    std::thread::sleep(std::time::Duration::from_millis(300));
    app.wait_state("heading", &json!(61));
    app.key("k");
    app.wait("another heading", || (app.state("heading") != json!(61)).then_some(()));
}

fn files_page() -> String {
    format!("# Files\n\n[dot](cerbo:///{PICTURE}) and [paper](cerbo:///{PDF}).\n")
}

#[test]
fn attachments_are_listed_copied_and_deleted() {
    let it = alone(&[("Files", &files_page()), ("Plain", "Words.\n")]);
    let app = &it.app;
    it.open_page(1);
    app.click_text("Attachments");
    assert_eq!(app.get("attachments-empty").text(), "No attachments for this page.");
    app.click_text("preview");
    it.open_page(0);
    app.wait_state("attachments", &json!(2));
    app.click_text("Attachments");
    app.click_text("dot.png");
    app.get_text("Link Copied");
    app.screenshot("preview-attachments.png");
    app.as_phone();
    app.expect_on_screen("attachment-open");
    app.expect_on_screen("attachment-delete");

    app.click("attachment-delete");
    app.get_text("Delete Attachment?");
    app.screenshot("preview-delete-phone.png");
    app.click_text("Cancel");
    app.gone("delete-attachment");
    app.wait_state("attachments", &json!(2));
    let first = app.get("attachment-item").text().to_owned();
    app.click("attachment-delete");
    app.click_text("Delete");
    app.wait_state("attachments", &json!(1));
    let uuid = if first == "dot.png" { PICTURE } else { PDF };
    assert!(!it.vault().join("vault").join(uuid).exists());
    let trash = std::fs::read_dir(it.vault().join("trash")).unwrap();
    assert!(trash.into_iter().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(uuid)));
    let page = it.vault().join("vault").join(&it.pages[0]).join("page.md");
    assert_eq!(std::fs::read_to_string(page).unwrap(), files_page());
}
