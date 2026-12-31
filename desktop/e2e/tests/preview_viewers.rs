//! The picture viewer, the PDF viewer and the zoom viewer, with the area alone.

mod preview_files;

use cerbo_gtk_e2e::*;
use preview_files::*;

fn percent(app: &App, text: &str) {
    app.wait(text, || (app.get("zoom-percent").text() == text).then_some(()));
}

#[test]
fn a_picture() {
    let it = alone(&[]);
    let app = &it.app;
    it.open(PICTURE);
    app.wait("its size", || (app.get("image-size").text() == "137 × 137").then_some(()));
    assert_eq!(app.get_text("dot.png").text(), "dot.png");
    let shot = app.screenshot("preview-picture.png");
    let [x, y, w, h] = app.get("image-viewer-img").bounds();
    let at = |dx: f64| (x + w / 2.0 + dx, y + h / 2.0);
    // Not enlarged: 137 pixels, the left half blue, checkered on the right.
    assert!(is_blue(pixel(&shot, at(-60.0))) && !is_blue(pixel(&shot, at(-75.0))));
    let clear: std::collections::HashSet<_> = (0..16).map(|i| pixel(&shot, at(20.0 + f64::from(i)))).collect();
    assert_eq!(clear.len(), 2, "two kinds of squares: {clear:?}");
    app.as_phone();
    for button in ["viewer-title", "image-fit", "image-fullscreen", "viewer-open-externally"] {
        app.expect_on_screen(button);
    }
    app.screenshot("preview-picture-phone.png");
}

#[test]
fn a_large_picture_is_fitted_or_scrolls() {
    let it = alone_with(&[], |vault| attach(vault, FAR, "wide.png", "image/png", &png(3000, 2000)));
    let app = &it.app;
    it.open(FAR);
    app.wait("its size", || (app.get("image-size").text() == "3000 × 2000").then_some(()));
    let window = f64::from(DESKTOP.0);
    assert!(app.get("image-viewer-img").bounds()[2] <= window);
    app.click("image-fit");
    app.wait("the actual size", || (app.get("image-viewer-img").bounds()[2] == 3000.0).then_some(()));
    assert_eq!(app.get("image-fit").text(), "Fit");
    app.wheel("image-viewer", 3);
    assert!(scrolled(app, "image-viewer") > 0.0);
    app.click("image-fit");
    app.wait("the whole", || (app.get("image-viewer-img").bounds()[2] <= window).then_some(()));
}

#[test]
fn what_cannot_be_shown_says_why() {
    let it = alone_with(&[], |vault| {
        attach(vault, FAR, "broken.png", "image/png", b"no picture");
        attach(vault, "a7000137-0000-4000-8000-000000000005", "broken.pdf", "application/pdf", b"no paper");
        let gone = "a7000137-0000-4000-8000-000000000006";
        attach(vault, gone, "gone.png", "image/png", b"");
        std::fs::remove_file(vault.join("vault").join(gone).join("gone.png")).unwrap();
    });
    let app = &it.app;
    it.open(FAR);
    app.get_text("This image cannot be shown.");
    it.open("a7000137-0000-4000-8000-000000000006");
    app.get_text("gone.png has no file.");
    app.get_text("Cannot Show This File");
    it.open("a7000137-0000-4000-8000-000000000005");
    app.wait("the reason", || {
        app.tree().iter().any(|n| n.visible() && n.text().starts_with("This PDF cannot be shown: ")).then_some(())
    });
    app.screenshot("preview-problem.png");
}

#[test]
fn the_title_can_be_changed() {
    let it = alone(&[]);
    let app = &it.app;
    it.open(PICTURE);
    app.click("viewer-title");
    app.get("viewer-title-input");
    app.type_text("never");
    app.key("Escape");
    app.get_text("dot.png");
    app.click("viewer-title");
    app.get("viewer-title-input");
    app.type_text("Blue half.png");
    app.key("Return");
    app.get_text("Blue half.png");
    let folder = it.vault().join("vault").join(PICTURE);
    app.wait("the file", || {
        std::fs::read_to_string(folder.join("meta.ttl")).unwrap().contains("Blue half.png").then_some(())
    });
    assert!(folder.join("dot.png").exists(), "the file keeps its name");
}

#[test]
fn a_moving_picture_moves() {
    let it = alone_with(&[], |vault| {
        let mut gif = b"GIF89a\x40\x00\x40\x00\x80\x00\x00\x14\x3c\xdc\xdc\x14\x14".to_vec();
        gif.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
        for colour in [0u8, 1] {
            gif.extend(b"\x21\xf9\x04\x00\x0a\x00\x00\x00\x2c\x00\x00\x00\x00\x40\x00\x40\x00\x00\x02");
            gif.extend(one_colour(colour, 64 * 64));
            gif.push(0);
        }
        gif.push(0x3b);
        attach(vault, FAR, "moving.gif", "image/gif", &gif);
    });
    let app = &it.app;
    it.open(FAR);
    app.wait("its size", || (app.get("image-size").text() == "64 × 64").then_some(()));
    let middle = app.get("image-viewer-img").center();
    let blue = |wanted: bool| {
        app.wait("the other picture", || {
            (is_blue(pixel(&app.screenshot("preview-moving.png"), middle)) == wanted).then_some(())
        });
    };
    blue(true);
    blue(false);
    blue(true);
}

/// A GIF picture of one colour: codes of 3 bits with a "clear" before the
/// code size would grow.
fn one_colour(colour: u8, pixels: usize) -> Vec<u8> {
    let mut codes = Vec::new();
    for i in 0..pixels {
        if i % 2 == 0 {
            codes.push(4);
        }
        codes.push(colour);
    }
    codes.push(5);
    let bits: Vec<u8> = codes.iter().flat_map(|c| (0..3).map(move |b| c >> b & 1)).collect();
    let bytes: Vec<u8> = bits.chunks(8).map(|b| b.iter().enumerate().map(|(i, v)| v << i).sum()).collect();
    bytes.chunks(255).flat_map(|b| [&[b.len() as u8], b].concat()).collect()
}

#[test]
fn a_pdf_with_all_its_pages() {
    let it = alone_with(&[], |vault| attach(vault, FAR, "book.pdf", "application/pdf", &pdf(137)));
    let app = &it.app;
    it.open(PDF);
    app.wait("the count", || (app.get("pdf-page-count").text() == "2 pages").then_some(()));
    let page = app.get("pdf-page").bounds();
    let ink = || {
        app.wait("the ink of page 1", || {
            let shot = app.screenshot("preview-pdf.png");
            let [x, y, w, _] = app.get("pdf-page").bounds();
            let scale = w / 595.0;
            let line = |x: f64| pixel(&shot, (x, y + (842.0 - 715.0) * scale));
            (0..(140.0 * scale) as i32).any(|i| line(x + 72.0 * scale + f64::from(i))[0] < 60).then_some(())
        });
    };
    ink();
    assert_eq!(app.get("pdf-zoom").text(), "100%");
    app.click("pdf-zoom-in");
    assert_eq!(app.get("pdf-zoom").text(), "125%");
    app.wait("a wider page", || (app.get("pdf-page").bounds()[2] > page[2] * 1.2).then_some(()));
    ink();
    app.click("pdf-zoom");
    assert_eq!(app.get("pdf-zoom").text(), "100%");
    (0..2).for_each(|_| app.click("pdf-zoom-out"));
    assert_eq!(app.get("pdf-zoom").text(), "50%");
    assert!(!app.get("pdf-zoom-out").enabled());

    // Another one starts at the full width again; its last page can be read.
    it.open(FAR);
    app.wait("the count", || (app.get("pdf-page-count").text() == "137 pages").then_some(()));
    assert_eq!(app.get("pdf-zoom").text(), "100%");
    app.as_phone();
    for button in ["viewer-title", "pdf-zoom-out", "pdf-zoom", "pdf-zoom-in", "viewer-open-externally"] {
        app.expect_on_screen(button);
    }
    let width = app.get("pdf-page").bounds()[2];
    assert_eq!(width, app.get("pdf-viewer").bounds()[2] - 40.0);
    app.screenshot("preview-pdf-phone.png");
}

#[test]
fn zooming_a_picture() {
    let it = alone(&[]);
    let app = &it.app;
    it.open(PICTURE);
    app.wait("its size", || (app.get("image-size").text() == "137 × 137").then_some(()));
    app.click("image-viewer-img");
    percent(app, "100%");
    app.as_desktop();
    for button in ["zoom-out", "zoom-in", "zoom-fit", "zoom-actual", "zoom-close"] {
        app.expect_on_screen(button);
    }
    app.click("zoom-in");
    percent(app, "125%");
    app.key("Plus");
    percent(app, "156%");
    app.key("-");
    percent(app, "125%");
    app.key("0");
    percent(app, "100%");

    // The wheel keeps the point under the pointer.
    let stage = app.get("zoom-stage").center();
    app.move_to(stage.0 - 60.0, stage.1);
    app.settle();
    app.button(4, true);
    app.button(4, false);
    percent(app, "122%");
    let shot = app.screenshot("preview-zoom.png");
    assert!(is_blue(pixel(&shot, (stage.0 - 60.0, stage.1))));

    app.key("0");
    let at = (stage.0 - 30.0, stage.1);
    for wanted in ["200%", "100%"] {
        app.settle();
        std::thread::sleep(std::time::Duration::from_millis(500));
        double_click_at(app, at);
        percent(app, wanted);
    }

    // Dragged away, what was behind it is empty, and a click there closes.
    app.drag(at, (at.0 + 300.0, at.1));
    let shot = app.screenshot("preview-zoom-moved.png");
    assert!(!is_blue(pixel(&shot, at)) && is_blue(pixel(&shot, (at.0 + 300.0, at.1))));
    app.press_at(1, at);
    app.gone("zoom-viewer");
    app.get("image-viewer");

    app.as_phone();
    app.click("image-fullscreen");
    percent(app, "100%");
    for button in ["zoom-out", "zoom-in", "zoom-fit", "zoom-actual", "zoom-close"] {
        app.expect_on_screen(button);
    }
    app.screenshot("preview-zoom-phone.png");
    app.click("zoom-close");
    app.gone("zoom-viewer");
}

#[test]
fn zooming_a_diagram_keeps_it_sharp() {
    let text =
        format!("# Diagrams\n\n```mermaid\nflowchart LR\n  A[Write] --> B[Read]\n```\n\n{}", "Words.\n\n".repeat(80));
    let it = alone(&[("Diagrams", &text)]);
    let app = &it.app;
    it.open_page(0);
    app.click("mermaid-diagram");
    percent(app, "100%");
    app.screenshot("preview-diagram.png");
    // No key reaches the page behind.
    app.key("j");
    app.key("ctrl+e");
    for _ in 0..6 {
        app.key("Plus");
    }
    percent(app, "381%");
    std::thread::sleep(std::time::Duration::from_millis(400));
    app.screenshot("preview-diagram-large.png");
    app.key("1");
    percent(app, "100%");
    app.key("Escape");
    app.gone("zoom-viewer");
    app.wait_state("mode", &serde_json::json!("Preview"));
    assert_eq!(scrolled(app, "page-preview"), 0.0);
}

#[test]
fn the_zoom_viewer_has_the_name_of_the_picture() {
    let it = alone(&[("Named", &format!("![Blue half](cerbo:///{PICTURE})\n\nWords.\n"))]);
    let app = &it.app;
    it.open_page(0);
    app.click("page-image");
    app.get("zoom-viewer");
    // Only assistive technology reads the name: the label is not shown.
    app.wait("the name of the dialog", || {
        let label = |n: &Node| n.0["path"].as_str().is_some_and(|p| p.ends_with("/zoom-viewer/GtkLabel"));
        app.tree().iter().any(|n| label(n) && n.text() == "Blue half").then_some(())
    });
    app.key("Escape");
    app.gone("zoom-viewer");
    // Its bytes go while the page still shows it.
    std::fs::remove_file(it.vault().join("vault").join(PICTURE).join("dot.png")).unwrap();
    app.click("page-image");
    assert_eq!(app.get("zoom-problem").text(), "Cannot Show This Picture");
    app.expect_on_screen("zoom-close");
    app.screenshot("preview-zoom-problem.png");
    app.click("zoom-close");
    app.gone("zoom-viewer");
}
