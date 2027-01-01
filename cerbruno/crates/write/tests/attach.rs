//! Files and fragments dropped on the page or pasted into it.

mod common;

use std::io::{Read, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use cerbo_core::object;
use cerbruno_backend::Lane;
use cerbruno_shell::{Event, How, Mode, Target};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use rune::{ClipboardContent, ClipboardImage, Color};

use common::*;

/// Files outside the vault.
fn sources<const N: usize>(home: &TestHome, files: [(&str, &[u8]); N]) -> [PathBuf; N] {
    let folder = home.path().join("sources");
    std::fs::create_dir_all(&folder).unwrap();
    files.map(|(name, bytes)| {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    })
}

/// The attachments the page refers to: uuid, name and type.
fn listed(vault: &TestVault, page: &str) -> Vec<(String, String, String)> {
    let infos = object::attachment_infos(vault.ctx(), page).unwrap();
    let infos = infos.into_iter();
    infos
        .map(|a| (a.uuid, a.title, a.mime_type.unwrap_or_default()))
        .collect()
}

/// The folders of the objects of the vault.
fn objects(vault: &TestVault) -> Vec<String> {
    let entries = std::fs::read_dir(vault.path().join("vault")).unwrap();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The one new attachment of the page, by the name in its folder.
fn content(vault: &TestVault, uuid: &str, name: &str) -> Vec<u8> {
    std::fs::read(vault.object(uuid).join(name)).unwrap()
}

/// The left edge of the character at `at`.
fn before(ui: &Ui, at: usize) -> (f32, f32) {
    let [x, y, _, h] = ui.rt.text_range_rects(FIELD, at..at + 1)[0];
    (x + 1.0, y + h / 2.0)
}

fn drop_files(ui: &mut Ui, files: &[PathBuf], at: (f32, f32)) {
    ui.rt.drag_files(files.to_vec(), Some(at));
    ui.frame(0.0);
    ui.rt.drop_files(files.to_vec(), Some(at));
    ui.frame(0.0);
}

/// Another program drops something it offers in these forms.
fn drop_offer(ui: &mut Ui, forms: &[(&str, &[u8])], at: (f32, f32)) {
    let mimes: Vec<String> = forms.iter().map(|(mime, _)| (*mime).to_owned()).collect();
    ui.rt.drag_offer(mimes.clone(), Some(at));
    ui.frame(0.0);
    ui.rt.drop_offer(mimes, Some(at));
    for _ in 0..8 {
        ui.frame(0.0);
        for request in ui.rt.take_drop_read_requests() {
            let (_, bytes) = forms
                .iter()
                .find(|(mime, _)| *mime == request.mime)
                .unwrap();
            ui.rt
                .complete_drop_read(request.read_id, Ok(bytes.to_vec()));
        }
    }
}

fn until_text(ui: &mut Ui, what: &str, holds: impl Fn(&str) -> bool) {
    ui.until(what, |s| holds(s.doc().expect("an open page").text()));
}

fn until_linked(ui: &mut Ui) {
    until_text(ui, "the reference is there", |t| t.contains("cerbo:///"));
}

#[test]
fn dropped_files_become_attachments_where_they_are_dropped() {
    covers!("editor-47", "editor-49");
    let text_before = "# Page\n\nBefore after\n\nLast line";
    let (home, vault, id, mut ui) = page(text_before);
    let photo = picture(20, 10);
    let files = sources(
        &home,
        [
            ("report.pdf", b"%PDF-137"),
            ("photo.bmp", &photo),
            ("a[1].txt", b"137"),
        ],
    );
    caret_at(&mut ui, "Last");
    let at = text_before.find("after").unwrap();
    let place = before(&ui, at);
    drop_files(&mut ui, &files, place);
    until_linked(&mut ui);
    saved(&mut ui);

    let stored = listed(&vault, &id);
    let names: Vec<&str> = stored.iter().map(|(_, name, _)| name.as_str()).collect();
    assert_eq!(names, ["report.pdf", "photo.bmp", "a[1].txt"]);
    let [pdf, bmp, txt] = [0, 1, 2].map(|i| stored[i].0.clone());
    let made = format!(
        "[report.pdf](cerbo:///{pdf})\n![photo.bmp](cerbo:///{bmp})\n[a\\[1\\].txt](cerbo:///{txt})"
    );
    let expected = format!("# Page\n\nBefore {made}after\n\nLast line");
    assert_eq!(vault.read(&id), expected);
    // The caret is after them, ready to type on.
    assert_eq!(selection(&ui), (at + made.len(), at + made.len()));
    typed(&mut ui, "!");
    assert!(text(&ui).contains("!after"));
    ui.keys("ctrl+z");

    assert_eq!(content(&vault, &pdf, "report.pdf"), b"%PDF-137");
    assert_eq!(content(&vault, &bmp, "photo.bmp"), photo);
    assert_eq!(stored[0].2, "application/pdf");
    let meta = std::fs::read_to_string(vault.object(&pdf).join("meta.ttl")).unwrap();
    assert!(
        meta.contains("report.pdf") && meta.contains("application/pdf"),
        "{meta}"
    );
    // The sources stay.
    assert_eq!(std::fs::read(&files[0]).unwrap(), b"%PDF-137");
    assert!(files.iter().all(|f| f.exists()));

    // The picture is shown on the page.
    caret_at(&mut ui, "Last");
    ui.until_shown("image", "photo.bmp");

    ui.keys("ctrl+z");
    assert_eq!(text(&ui), text_before, "one step back");
}

#[test]
fn a_drop_beside_the_text_goes_to_the_caret() {
    covers!("editor-49");
    let (home, vault, id, mut ui) = page("One two\n");
    let [file] = sources(&home, [("report.pdf", b"137")]);
    caret_at(&mut ui, "two");
    let [x, y, _, _] = ui.look(&format!("write-page-{id}")).rect;
    drop_files(&mut ui, &[file], (x + 4.0, y + 4.0));
    until_linked(&mut ui);
    saved(&mut ui);
    let uuid = &listed(&vault, &id)[0].0;
    assert_eq!(
        vault.read(&id),
        format!("One [report.pdf](cerbo:///{uuid})two\n")
    );
}

#[test]
fn reading_takes_no_files() {
    covers!("editor-47");
    let (home, vault, id, mut ui) = page("One two\n");
    let [file] = sources(&home, [("report.pdf", b"137")]);
    let at = place(&ui, 1);
    ui.keys("escape");
    assert_eq!(ui.shell().mode(), Mode::Read);
    let before = objects(&vault);
    drop_files(&mut ui, &[file], at);
    settle(&mut ui);
    assert_eq!(
        (vault.read(&id).as_str(), objects(&vault)),
        ("One two\n", before)
    );
}

#[test]
fn the_reference_goes_to_its_place_while_one_types_on() {
    covers!("editor-49");
    let (home, _vault, _id, mut ui) = page("One two three\n");
    let [file] = sources(&home, [("report.pdf", b"137")]);
    let at = before(&ui, "One two ".len());
    caret(&mut ui, 0);
    // The files wait behind this.
    let (go, wait) = channel::<()>();
    ui.rt.update(move |s, _| {
        s.spawn(Lane::Files, move |_| wait.recv().ok(), |_, _, _| {});
    });
    drop_files(&mut ui, &[file], at);
    caret(&mut ui, 0);
    typed(&mut ui, "137 ");
    assert_eq!(text(&ui), "137 One two three\n");
    go.send(()).unwrap();
    until_linked(&mut ui);
    let now = text(&ui);
    assert!(
        now.starts_with("137 One two [report.pdf](cerbo:///") && now.ends_with(")three\n"),
        "{now}"
    );
}

#[test]
fn a_dropped_file_waits_until_git_is_done() {
    let (home, vault, id, mut ui) = page("One two\n");
    let [file] = sources(&home, [("report.pdf", b"%PDF-137")]);
    let at = before(&ui, 4);
    caret(&mut ui, 0);
    let count = objects(&vault).len();
    let hold = ui.rt.state.hold_saves("a test");
    drop_files(&mut ui, &[file], at);
    settle(&mut ui);
    assert_eq!(objects(&vault).len(), count, "git is still at work");
    assert_eq!(text(&ui), "One two\n");
    let written = |ui: &Ui| ui.heard().iter().any(|e| matches!(e, Event::VaultWritten));
    assert!(!written(&ui));

    drop(hold);
    until_linked(&mut ui);
    assert!(written(&ui), "git looks again");
    saved(&mut ui);
    let uuid = listed(&vault, &id)[0].0.clone();
    assert_eq!(
        vault.read(&id),
        format!("One [report.pdf](cerbo:///{uuid})two\n")
    );
    assert_eq!(content(&vault, &uuid, "report.pdf"), b"%PDF-137");
}

#[test]
fn a_download_is_linked_in_the_page_that_was_left() {
    covers!("editor-49");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (first, second) = (vault.page("First", "One\n"), vault.page("Second", "Two\n"));
    let mut ui = open(&home, &vault, &first);
    let count = objects(&vault).len();
    let (go, wait) = channel();
    let web = serve_after(wait, "image/bmp", picture(20, 10));
    let at = before(&ui, 0);
    let link = format!("{web}/lake.bmp");
    drop_offer(&mut ui, &[("text/uri-list", link.as_bytes())], at);
    // The download does not hold up the way to the other page.
    let target = Target::object(&second);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    ui.until("the other page is open", |s| {
        s.doc().is_some_and(|d| d.uuid() == second)
    });
    go.send(()).unwrap();
    ui.until_said("Attached 1 file(s) to “First”");
    assert_eq!(objects(&vault).len(), count + 1);
    let uuid = &listed(&vault, &first)[0].0;
    assert_eq!(
        (vault.read(&first), vault.read(&second)),
        (format!("![lake.bmp](cerbo:///{uuid})One\n"), "Two\n".into())
    );
}

#[test]
fn a_download_is_linked_after_another_vault_was_opened() {
    let home = TestHome::new();
    let (vault, other) = (home.vault("notes"), home.vault("other"));
    let (first, second) = (vault.page("First", "One\n"), other.page("Second", "Two\n"));
    let mut ui = open(&home, &vault, &first);
    let (go, wait) = channel();
    let web = serve_after(wait, "image/bmp", picture(20, 10));
    let at = before(&ui, 0);
    let link = format!("{web}/lake.bmp");
    drop_offer(&mut ui, &[("text/uri-list", link.as_bytes())], at);
    open_vault(&mut ui, &other);
    go.send(()).unwrap();
    ui.until_said("Attached 1 file(s) to “First”");
    let uuid = &listed(&vault, &first)[0].0;
    assert_eq!(
        vault.read(&first),
        format!("![lake.bmp](cerbo:///{uuid})One\n")
    );
    assert_eq!(other.read(&second), "Two\n");
}

fn open_vault(ui: &mut Ui, vault: &TestVault) {
    let id = vault.entry().id.clone();
    ui.rt.update(|s, tx| s.open_vault(id.clone(), None, tx));
    ui.until("the other vault is open", |s| {
        s.vault().is_some_and(|v| v.id == id)
    });
}

/// Let what is stored in the vault wait until something is sent.
fn block_files(ui: &mut Ui) -> Sender<()> {
    let (go, wait) = channel::<()>();
    ui.rt.update(move |s, _| {
        s.spawn(Lane::Files, move |_| wait.recv().ok(), |_, _, _| {});
    });
    go
}

fn paste_picture(ui: &mut Ui) {
    let image = ClipboardImage::from_rgba(1, 1, &[137, 0, 0, 255]).unwrap();
    ui.rt
        .paste_content(ClipboardContent::new("a picture").with_image(image));
    ui.frame(0.0);
}

#[test]
fn a_picture_that_cannot_be_pasted_says_so() {
    let (_home, vault, id, mut ui) = page("One two\n");
    caret(&mut ui, 4);
    // What the kit gives for a picture that it did not take.
    let paste = |ui: &mut Ui, mime: &str| {
        let content = ClipboardContent::new("").with_offered_types(vec![mime.to_owned()]);
        ui.rt.paste_content(content.into_offered_only());
        ui.frame(0.0);
    };
    paste(&mut ui, "image/png");
    assert!(ui.says("Could not paste the picture"));
    assert!(ui.says("It is too large or damaged."));
    paste(&mut ui, "image/webp");
    assert!(ui.says("Its format cannot be pasted."));
    assert_eq!(text(&ui), "One two\n");
    assert!(listed(&vault, &id).is_empty());
}

#[test]
fn text_beside_a_picture_is_pasted_as_before() {
    let (_home, _vault, _id, mut ui) = page("One two\n");
    caret(&mut ui, 4);
    let types = vec!["image/png".to_owned(), "text/plain".to_owned()];
    ui.rt
        .paste_content(ClipboardContent::new("137 ").with_offered_types(types));
    ui.frame(0.0);
    assert_eq!(text(&ui), "One 137 two\n");
    assert!(!ui.says("Could not paste the picture"));
}

#[test]
fn a_pasted_picture_is_linked_before_the_window_closes() {
    let (_home, vault, id, mut ui) = page("One two\n");
    caret(&mut ui, 4);
    settle(&mut ui);
    let go = block_files(&mut ui);
    paste_picture(&mut ui);
    assert!(!ui.close(), "the picture is stored first");
    go.send(()).unwrap();
    let start = Instant::now();
    while ui.rt.take_shell_request() != Some(rune::Shell::Close) {
        assert!(start.elapsed() < Duration::from_secs(20), "it stays open");
        ui.frame(0.0);
        std::thread::sleep(Duration::from_millis(2));
    }
    let (uuid, name, _) = listed(&vault, &id).remove(0);
    assert_eq!(
        vault.read(&id),
        format!("One ![{name}](cerbo:///{uuid})two\n")
    );
}

#[test]
fn a_pasted_picture_is_linked_before_another_vault_opens() {
    let home = TestHome::new();
    let (vault, other) = (home.vault("notes"), home.vault("other"));
    let id = vault.page("Page", "One two\n");
    let mut ui = open(&home, &vault, &id);
    caret(&mut ui, 4);
    settle(&mut ui);
    let go = block_files(&mut ui);
    paste_picture(&mut ui);
    let next = other.entry().id.clone();
    ui.rt.update(|s, tx| s.open_vault(next.clone(), None, tx));
    settle(&mut ui);
    assert!(ui.shell().vault().is_some_and(|v| v.id != next));
    go.send(()).unwrap();
    ui.until("the other vault is open", |s| {
        s.vault().is_some_and(|v| v.id == next)
    });
    let (uuid, name, _) = listed(&vault, &id).remove(0);
    assert_eq!(
        vault.read(&id),
        format!("One ![{name}](cerbo:///{uuid})two\n")
    );
}

#[test]
fn who_quits_is_told_of_a_download() {
    let (_home, _vault, _id, mut ui) = page("One two\n");
    let (go, wait) = channel();
    let web = serve_after(wait, "image/bmp", picture(20, 10));
    let at = before(&ui, 4);
    let link = format!("{web}/lake.bmp");
    drop_offer(&mut ui, &[("text/uri-list", link.as_bytes())], at);
    assert!(!ui.close());
    ui.until_said("A file from the web is still being downloaded.");
    ui.keys("escape");
    go.send(()).unwrap();
    until_linked(&mut ui);
    saved(&mut ui);
    ui.close();
    assert!(!ui.says("A file from the web"), "nothing is left to say");
}

#[test]
fn a_drop_on_a_picture_goes_below_it() {
    const PLAN: &str = "c7000137-0000-4000-8000-000000000001";
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PLAN, "plan.bmp", &picture(320, 137));
    let above = format!("One two\n![Plan](cerbo:///{PLAN})\n");
    let id = vault.page("Page", &format!("{above}end\n"));
    let [file] = sources(&home, [("report.pdf", b"137")]);
    let mut ui = open(&home, &vault, &id);
    ui.until_shown("image", "Plan");
    ui.frame(0.0);
    let mut elements = ui.rt.elements().into_iter();
    let shown = elements.find(|e| e.role == "image").unwrap();
    let [x, y, w, h] = shown.rect;
    let at = (x + w / 2.0, y + h - 10.0);
    ui.rt.drag_files(vec![file.clone()], Some(at));
    for _ in 0..3 {
        ui.frame(0.0);
    }
    let caret = ui.look("write-drop-caret").rect;
    assert!(caret[1] >= y + h, "{caret:?}");
    drop_files(&mut ui, &[file], at);
    until_linked_as(&mut ui, "report.pdf");
    saved(&mut ui);
    let all = listed(&vault, &id);
    let mut all = all.iter();
    let (uuid, ..) = all.find(|(_, name, _)| name == "report.pdf").unwrap();
    assert_eq!(
        vault.read(&id),
        format!("{above}[report.pdf](cerbo:///{uuid})\nend\n")
    );
}

fn until_linked_as(ui: &mut Ui, name: &str) {
    let link = format!("[{name}](cerbo:///");
    until_text(ui, "the reference is there", |t| t.contains(&link));
}

#[test]
fn a_dropped_text_or_html_is_stored_as_a_file() {
    covers!("editor-48", "editor-49");
    let (_home, vault, id, mut ui) = page("One two\n");
    let at = before(&ui, 4);
    caret(&mut ui, 0);
    drop_offer(
        &mut ui,
        &[("text/plain;charset=utf-8", "Grüße 137".as_bytes())],
        at,
    );
    until_linked(&mut ui);
    saved(&mut ui);
    let (uuid, name, mime) = listed(&vault, &id).remove(0);
    assert!(
        name.starts_with("dropped-") && name.ends_with(".txt"),
        "{name}"
    );
    assert_eq!(name.len(), "dropped-20261231-131415.txt".len());
    assert_eq!(mime, "text/plain");
    assert_eq!(content(&vault, &uuid, &name), "Grüße 137".as_bytes());
    assert_eq!(
        vault.read(&id),
        format!("One [{name}](cerbo:///{uuid})two\n")
    );
    ui.keys("ctrl+z");
    assert_eq!(text(&ui), "One two\n");

    let forms: [(&str, &[u8]); 3] = [
        ("text/uri-list", b"https://example.com/137\r\n"),
        ("text/html", b"<p>One <b>bold</b></p>"),
        ("text/plain", b"One bold"),
    ];
    drop_offer(&mut ui, &forms, at);
    until_linked(&mut ui);
    saved(&mut ui);
    let (uuid, name, _) = listed(&vault, &id).remove(0);
    assert!(name.ends_with(".html"), "{name}");
    assert_eq!(content(&vault, &uuid, &name), forms[1].1);
}

#[test]
fn a_picture_offered_as_data_is_stored() {
    covers!("editor-48");
    let (_home, vault, id, mut ui) = page("One two\n");
    let at = before(&ui, 4);
    let photo = picture(20, 10);
    let forms: [(&str, &[u8]); 2] = [("text/html", b"<img src='x'>"), ("image/bmp", &photo)];
    drop_offer(&mut ui, &forms, at);
    until_linked(&mut ui);
    saved(&mut ui);
    let (uuid, name, _) = listed(&vault, &id).remove(0);
    assert!(
        name.starts_with("dropped-") && name.ends_with(".bmp"),
        "{name}"
    );
    assert_eq!(content(&vault, &uuid, &name), photo);
    assert!(
        vault
            .read(&id)
            .starts_with(&format!("One ![{name}](cerbo:///"))
    );
}

/// A web server on this computer that answers once with the bytes.
fn serve(kind: &'static str, bytes: Vec<u8>) -> String {
    let (go, wait) = channel();
    go.send(()).unwrap();
    serve_after(wait, kind, bytes)
}

fn serve_after(wait: Receiver<()>, kind: &'static str, bytes: Vec<u8>) -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut asked = [0; 4096];
        let _ = stream.read(&mut asked).unwrap();
        wait.recv().unwrap();
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(&bytes).unwrap();
    });
    format!("http://{address}")
}

#[test]
fn a_picture_dragged_out_of_a_web_page_is_downloaded() {
    covers!("editor-48");
    let (_home, vault, id, mut ui) = page("One two\n");
    let at = before(&ui, 4);
    let photo = picture(20, 10);
    let web = serve("image/bmp", photo.clone());
    let html = format!(
        "<meta charset=\"utf-8\"><a href=\"x\"><img src=\"{web}/a/lake?size=1&amp;v=2\"></a>"
    );
    let forms: [(&str, &[u8]); 3] = [
        ("text/uri-list", b"https://example.com/page"),
        ("text/html", html.as_bytes()),
        ("text/plain", b"https://example.com/page"),
    ];
    drop_offer(&mut ui, &forms, at);
    until_linked(&mut ui);
    saved(&mut ui);
    let (uuid, name, _) = listed(&vault, &id).remove(0);
    assert_eq!(
        (name.as_str(), content(&vault, &uuid, &name)),
        ("lake.bmp", photo)
    );
    assert_eq!(
        vault.read(&id),
        format!("One ![lake.bmp](cerbo:///{uuid})two\n")
    );
}

#[test]
fn what_is_no_file_and_not_on_the_web_is_refused() {
    covers!("editor-48", "editor-51");
    let (_home, vault, id, mut ui) = page("One two\n");
    let at = place(&ui, 4);
    let before = objects(&vault);
    drop_offer(
        &mut ui,
        &[("text/uri-list", b"sftp://example.com/137.txt")],
        at,
    );
    ui.until_said("Could not attach sftp://example.com/137.txt");
    assert!(ui.says("only files and web links can be attached"));
    assert_eq!(
        (vault.read(&id).as_str(), objects(&vault)),
        ("One two\n", before)
    );
}

#[test]
fn a_file_that_cannot_be_copied_is_named_and_leaves_nothing() {
    covers!("editor-51");
    let (home, vault, id, mut ui) = page("One two\n");
    let at = before(&ui, 4);
    let [good, gone] = sources(&home, [("good.txt", b"137"), ("gone.txt", b"")]);
    std::fs::remove_file(&gone).unwrap();
    let count = objects(&vault).len();
    let folder = good.parent().map(Path::to_owned).unwrap();
    drop_files(&mut ui, &[gone, folder, good], at);
    ui.until_said("Could not attach gone.txt");
    assert!(ui.says("Could not attach sources"));
    assert!(ui.says("it is a folder"));
    until_linked(&mut ui);
    saved(&mut ui);
    // The good one is there, and nothing of the others.
    let stored = listed(&vault, &id);
    assert_eq!(stored.len(), 1);
    assert_eq!(
        vault.read(&id),
        format!("One [good.txt](cerbo:///{})two\n", stored[0].0)
    );
    assert_eq!(objects(&vault).len(), count + 1);
}

#[test]
fn a_drag_shows_where_the_reference_would_go() {
    covers!("editor-51");
    let (home, _vault, id, mut ui) = page("# Page\n\nOne two\n\nLast");
    let [file] = sources(&home, [("report.pdf", b"137")]);
    let page = format!("write-page-{id}");
    let plain = ui.look(&page);
    // The `P`: the `#` before it is hidden.
    let calm = place(&ui, 2);
    assert!(!ui.shows("write-drop-caret"));
    for part in ["two", "Last"] {
        let at = text(&ui).find(part).unwrap();
        let (x, y) = before(&ui, at);
        ui.rt.drag_files(vec![file.clone()], Some((x, y)));
        for _ in 0..3 {
            ui.frame(0.0);
        }
        let [left, top, width, height] = ui.look("write-drop-caret").rect;
        assert!((left - x).abs() < 3.0 && width == 2.0, "{left} for {x}");
        assert!(top < y && y < top + height, "{top} for {y}");
    }
    assert_eq!(place(&ui, 2), calm, "the text stays where it is");
    // Colours change over some frames.
    ui.frame(1.0);
    let over = ui.look(&page);
    let accent = Color::srgb(0x60a5fa);
    let (fill, wanted) = (over.fill, plain.fill.mix(accent, 0.06));
    assert_ne!(fill, plain.fill);
    let parts = [(fill.r, wanted.r), (fill.g, wanted.g), (fill.b, wanted.b)];
    assert!(
        parts.iter().all(|(is, wanted)| (is - wanted).abs() < 0.002),
        "{fill:?}, not {wanted:?}"
    );
    assert!(plain.border_color.is_none());
    let border = over.border_color.expect("a border");
    assert!(is_color(border, 0x60a5fa), "{border:?}");
    // The drag leaves the window.
    ui.rt.drag_files_leave();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(!ui.shows("write-drop-caret"));
    assert_eq!(ui.look(&page).fill, plain.fill);
}

#[test]
fn a_file_copied_in_a_file_manager_is_pasted_as_an_attachment() {
    covers!("editor-50");
    let (home, vault, id, mut ui) = page("One two\n");
    let [file] = sources(&home, [("report.pdf", b"%PDF-137")]);
    caret(&mut ui, 4);
    let path = file.display().to_string();
    ui.rt
        .paste_content(ClipboardContent::new(path).with_files([file.clone()]));
    until_linked(&mut ui);
    saved(&mut ui);
    let uuid = listed(&vault, &id)[0].0.clone();
    assert_eq!(
        vault.read(&id),
        format!("One [report.pdf](cerbo:///{uuid})two\n")
    );
    assert_eq!(content(&vault, &uuid, "report.pdf"), b"%PDF-137");
    assert!(file.exists());
}

#[test]
fn a_copied_picture_is_pasted_and_not_its_text() {
    covers!("editor-50");
    let (_home, vault, id, mut ui) = page("One two\n");
    let image = ClipboardImage::from_rgba(2, 1, &[137, 0, 0, 255, 0, 137, 0, 255]).unwrap();
    // The reference takes the place of what is selected.
    select(&mut ui, 4, 7);
    let content_ = ClipboardContent::new("https://example.com/a.png")
        .with_html("<img src=\"https://example.com/a.png\">")
        .with_image(image.clone());
    ui.rt.paste_content(content_);
    until_linked(&mut ui);
    saved(&mut ui);
    let (uuid, name, mime) = listed(&vault, &id).remove(0);
    assert!(
        name.starts_with("pasted-") && name.ends_with(".png"),
        "{name}"
    );
    assert_eq!(mime, "image/png");
    assert_eq!(content(&vault, &uuid, &name), image.png());
    assert_eq!(vault.read(&id), format!("One ![{name}](cerbo:///{uuid})\n"));
}

#[test]
fn a_copied_text_is_pasted_as_text() {
    covers!("editor-50");
    let (_home, vault, id, mut ui) = page("One two\n");
    let before = objects(&vault);
    caret(&mut ui, 4);
    let copied = ClipboardContent::new("/tmp/137.txt ").with_html("<b>/tmp/137.txt</b> ");
    ui.rt.paste_content(copied);
    ui.frame(0.0);
    assert_eq!(text(&ui), "One /tmp/137.txt two\n");
    saved(&mut ui);
    assert_eq!(
        (vault.read(&id).as_str(), objects(&vault)),
        ("One /tmp/137.txt two\n", before)
    );
}

#[test]
fn a_dragged_selection_only_moves() {
    covers!("editor-48");
    let (_home, vault, id, mut ui) = page("One two three\n");
    let before_drag = objects(&vault);
    select(&mut ui, 4, 8);
    let (from, to) = (place(&ui, 5), before(&ui, 0));
    // The hand rests on the selection before it takes it.
    ui.rt.pointer_move(from.0, from.1);
    ui.frame(0.0);
    ui.drag_at(from, (to.0 - 1.0, to.1));
    ui.frame(0.0);
    saved(&mut ui);
    assert_eq!(vault.read(&id), "two One three\n");
    assert_eq!(objects(&vault), before_drag);
}

#[test]
fn others_can_insert_at_the_caret() {
    let (_home, vault, id, mut ui) = page("One two\n");
    caret(&mut ui, 4);
    ui.rt
        .update(|s, tx| s.emit(Event::InsertAtCaret("137 ".into()), tx));
    ui.frame(0.0);
    assert_eq!(text(&ui), "One 137 two\n");
    assert_eq!(selection(&ui), (8, 8));
    saved(&mut ui);
    assert_eq!(vault.read(&id), "One 137 two\n");
    ui.keys("ctrl+z");
    assert_eq!(text(&ui), "One two\n");
}
