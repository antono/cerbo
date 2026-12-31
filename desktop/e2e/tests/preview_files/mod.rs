//! Attachments and pages of the preview's tests.
#![allow(dead_code)]

use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const PICTURE: &str = "a7000137-0000-4000-8000-000000000001";
pub const PDF: &str = "a7000137-0000-4000-8000-000000000002";
pub const FAR: &str = "a7000137-0000-4000-8000-000000000004";

/// A PDF of A4 pages, each with a large "Page n".
pub fn pdf(pages: usize) -> Vec<u8> {
    let font = 3 + pages * 2;
    let kids: Vec<_> = (0..pages).map(|i| format!("{} 0 R", 3 + i * 2)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", kids.join(" ")),
    ];
    for i in 0..pages {
        let text = format!("BT /F1 48 Tf 72 700 Td (Page {}) Tj ET", i + 1);
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R /Resources << /Font << /F1 {font} 0 R >> >> >>",
            4 + i * 2
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    let mut out = "%PDF-1.4\n".to_string();
    let mut places = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        places.push(out.len());
        write!(out, "{} 0 obj\n{object}\nendobj\n", i + 1).unwrap();
    }
    let table = out.len();
    write!(out, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).unwrap();
    places.iter().for_each(|p| write!(out, "{p:010} 00000 n \n").unwrap());
    write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1).unwrap();
    out.into_bytes()
}

/// A PNG whose left half is blue and whose right half is clear.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> =
        (0..width * height).flat_map(|i| if i % width < width / 2 { [20, 60, 220, 255] } else { [0; 4] }).collect();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    out
}

pub fn attach(vault: &Path, uuid: &str, name: &str, mime: &str, bytes: &[u8]) {
    let folder = vault.join("vault").join(uuid);
    std::fs::create_dir_all(&folder).unwrap();
    let meta = format!(
        "@prefix schema: <https://schema.org/> .\n<cerbo:///{uuid}> a schema:MediaObject ;\n\tschema:name \"{name}\" ;\n\tschema:encodingFormat \"{mime}\" .\n"
    );
    std::fs::write(folder.join("meta.ttl"), meta).unwrap();
    std::fs::write(folder.join(name), bytes).unwrap();
}

/// The area alone on a copy of the test vault with these pages (title and
/// text), a picture and a PDF. The answers are the pages' uuids.
pub struct Alone {
    pub app: App,
    pub pages: Vec<String>,
}

pub fn alone(pages: &[(&str, &str)]) -> Alone {
    alone_with(pages, |_| {})
}

pub fn alone_with(pages: &[(&str, &str)], more: impl FnOnce(&Path)) -> Alone {
    let setup = Setup::new().vault().program(Program::Example("preview"));
    let (root, vault) = (setup.root().to_path_buf(), setup.vault_path());
    attach(&vault, PICTURE, "dot.png", "image/png", &png(137, 137));
    attach(&vault, PDF, "paper.pdf", "application/pdf", &pdf(2));
    more(&vault);
    let pages = pages.iter().map(|(title, text)| add_page(&root, &vault, title, None, text)).collect();
    let app = setup.arg(vault.display().to_string()).start();
    app.wait_state("listsLoaded", &json!(true));
    Alone { app, pages }
}

impl Alone {
    /// As a link from another area would.
    pub fn open(&self, uuid: &str) {
        self.app.probe("preview.open", json!(uuid));
        self.app.wait_state("open", &json!(uuid));
    }

    pub fn open_page(&self, index: usize) {
        self.open(&self.pages[index].clone());
        self.app.get("page-preview");
    }

    /// The example's own copy of the vault.
    pub fn vault(&self) -> PathBuf {
        PathBuf::from(self.app.probe("preview.vault", Value::Null).as_str().expect("a path"))
    }
}

/// Where this text of the page is.
pub fn text_at(app: &App, text: &str) -> [f64; 4] {
    app.wait(text, || {
        let place = app.probe("text.place", json!({ "widget": "page-preview", "text": text }));
        place.as_array().map(|p| std::array::from_fn(|i| p[i].as_f64().unwrap()))
    })
}

/// Wait until this text is the first thing in view.
pub fn wait_at_top(app: &App, text: &str) {
    app.wait(&format!("{text} at the top"), || {
        let top = app.get("page-preview").bounds()[1];
        (-2.0..=60.0).contains(&(text_at(app, text)[1] - top)).then_some(())
    });
}

pub fn middle([x, y, w, h]: [f64; 4]) -> (f64, f64) {
    (x + w / 2.0, y + h / 2.0)
}

/// As fast as a hand can.
pub fn double_click_at(app: &App, at: (f64, f64)) {
    app.move_to(at.0, at.1);
    for _ in 0..2 {
        app.settle();
        std::thread::sleep(Duration::from_millis(60));
        app.button(1, true);
        app.button(1, false);
    }
    app.settle();
}

pub fn click_word(app: &App, text: &str) {
    app.settle();
    app.press_at(1, middle(text_at(app, text)));
}

/// How far a widget is scrolled, once it rests.
pub fn scrolled(app: &App, widget: &str) -> f64 {
    let read = || app.probe("scroll.place", json!({ "widget": widget }))["value"].as_f64();
    app.wait("the scrolling to rest", || {
        let before = read()?;
        std::thread::sleep(Duration::from_millis(100));
        app.settle();
        (read() == Some(before)).then_some(before)
    })
}

/// The colour of a pixel of a screenshot.
pub fn pixel(shot: &Path, (x, y): (f64, f64)) -> [u8; 3] {
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(std::fs::File::open(shot).unwrap())).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    let at = (y as usize * info.width as usize + x as usize) * 3;
    [data[at], data[at + 1], data[at + 2]]
}

pub fn is_blue([r, g, b]: [u8; 3]) -> bool {
    b > 150 && r < 100 && g < 120
}

/// The rows of the outline, by the whole heading in their tooltip.
pub fn headings(app: &App) -> Vec<String> {
    let rows = app.tree().into_iter().filter(|n| n.name() == "outline-item" && n.visible());
    rows.map(|n| n.0["tooltip"].as_str().unwrap_or_default().to_owned()).collect()
}

/// The marked one.
pub fn current(app: &App) -> Option<String> {
    let mut rows = app.tree().into_iter().filter(|n| n.name() == "outline-item");
    rows.find(|n| n.has_class("current")).map(|n| n.0["tooltip"].as_str().unwrap_or_default().to_owned())
}

/// A page with 61 headings: "The Book", then 30 chapters with a part each.
pub fn chapters() -> String {
    let mut text = "Before all.\n\n```\n# not a heading\n```\n\nThe Book\n========\n\n##\n\n".to_string();
    for i in 1..=30 {
        text.push_str(&format!("## Chapter {i}\n\n### Part {i}\n\n{}", "Words of it.\n\n".repeat(6)));
    }
    text
}

/// Where the widget with this text is, once a dialog or panel stopped moving.
pub fn at_rest(app: &App, text: &str) -> [f64; 4] {
    app.wait(&format!("{text} to stand still"), || {
        let before = app.find_text(text)?.bounds();
        (0..4).for_each(|_| app.settle());
        (app.find_text(text)?.bounds() == before).then_some(before)
    })
}

/// The whole program with one more page open in read mode.
pub struct Whole {
    pub app: App,
    pub page: String,
    pub text: String,
}

pub fn whole(title: &str, text: &str) -> Whole {
    whole_with(Setup::new().vault(), title, text)
}

pub fn whole_with(setup: Setup, title: &str, text: &str) -> Whole {
    let page = add_page(setup.root(), &setup.vault_path(), title, None, text);
    let app = setup.arg(format!("cerbo:///{page}")).start();
    app.wait_state("open", &json!(page));
    app.wait_state("listsLoaded", &json!(true));
    app.wait_state("mode", &json!("Preview"));
    app.get("page-preview");
    Whole { app, page, text: text.into() }
}

impl Whole {
    pub fn on_disk(&self) -> String {
        std::fs::read_to_string(self.app.vault().join("vault").join(&self.page).join("page.md")).unwrap()
    }

    pub fn wait_on_disk(&self, wanted: &str) {
        self.app.wait(&format!("the file with {wanted:?}"), || (self.on_disk() == wanted).then_some(()));
    }

    /// Wait until the page can be typed into.
    pub fn writing(&self) {
        self.app.wait_state("mode", &json!("Write"));
        self.app.get("page-editor-input");
        self.app.wait("the caret", || {
            let ready = self.app.probe("editor", json!({}))["restoring"] == false;
            let focus = self.app.tree().into_iter().any(|n| n.name() == "page-editor-input" && n.0["focus"] == true);
            (ready && focus).then_some(())
        });
        self.app.settle();
    }

    pub fn reading(&self) {
        self.app.wait_state("mode", &json!("Preview"));
        self.app.get("page-preview");
        self.app.settle();
    }
}

/// What the system would open goes to a file instead: [`opened_outside`].
pub fn with_opener(setup: Setup) -> Setup {
    let root = setup.root().to_path_buf();
    let (bin, programs) = (root.join("bin"), root.join("data/applications"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&programs).unwrap();
    let opener = bin.join("xdg-open");
    let list = root.join("opened");
    std::fs::write(&opener, format!("#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n", list.display())).unwrap();
    std::fs::set_permissions(&opener, std::fs::Permissions::from_mode(0o755)).unwrap();
    let schemes = ["http", "https", "mailto", "tel", "tg"].map(|s| format!("x-scheme-handler/{s}"));
    std::fs::write(
        programs.join("e2e-opener.desktop"),
        format!(
            "[Desktop Entry]\nType=Application\nName=Opener\nExec={} %u\nMimeType={};\n",
            opener.display(),
            schemes.join(";")
        ),
    )
    .unwrap();
    let defaults: String = schemes.iter().map(|s| format!("{s}=e2e-opener.desktop\n")).collect();
    std::fs::write(root.join("config/mimeapps.list"), format!("[Default Applications]\n{defaults}")).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    setup.env("PATH", format!("{}:{path}", bin.display()))
}

/// Wait until the system was asked to open something that ends like this.
pub fn opened_outside(app: &App, ending: &str) {
    app.wait(&format!("{ending} outside"), || {
        let all = std::fs::read_to_string(app.root().join("opened")).unwrap_or_default();
        all.lines().any(|l| l.ends_with(ending)).then_some(())
    });
}

/// The tooltip or popover for the word under the pointer.
pub fn point_at(app: &App, word: &str) {
    let (x, y) = middle(text_at(app, word));
    app.move_to(x, y);
    app.move_to(x + 1.0, y);
}
