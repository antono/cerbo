//! Files, pictures and links that are pasted into a page or dropped on it.
mod editor;

use cerbo_gtk_e2e::*;
use editor::outside::Drag;
use editor::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

const SOURCE: &str = "# Trip\n\nsee here\n\nend\n";
const HERE: usize = 12;
const TEXT: &str = "UTF8_STRING";

/// The links `[label](cerbo:///uuid)` of the text, as label and uuid.
fn links(text: &str) -> Vec<(String, String)> {
    text.split("](cerbo:///")
        .zip(text.split("](cerbo:///").skip(1))
        .map(|(before, after)| {
            let label = before.rsplit_once('[').unwrap().1;
            (label.to_owned(), after.split(')').next().unwrap().to_owned())
        })
        .collect()
}

fn wait_links(app: &App, count: usize) -> Vec<(String, String)> {
    app.wait(&format!("{count} links"), || Some(links(&text(app))).filter(|l| l.len() == count))
}

fn stored(app: &App, uuid: &str, name: &str) -> Vec<u8> {
    std::fs::read(folder(app).join("vault").join(uuid).join(name)).unwrap()
}

fn objects(app: &App) -> usize {
    std::fs::read_dir(folder(app).join("vault")).unwrap().count()
}

/// Copy as another program, and wait until the app knows of it.
fn copy(app: &App, mime: &str, data: &[u8]) {
    if mime != TEXT {
        // So that the last copy is not taken for this one.
        copy(app, TEXT, b"137");
    }
    app.copy(mime, data);
    app.wait("the clipboard", || (ed(app)["pastes_files"] == (mime != TEXT)).then_some(()));
}

fn uri(path: &std::path::Path) -> String {
    format!("file://{}", path.display()).replace(' ', "%20").replace('[', "%5B").replace(']', "%5D")
}

#[test]
fn copied_files_are_pasted_as_links() {
    let (app, uuid) = writing(SOURCE);
    let (notes, picture) = (app.root().join("My [plan].txt"), app.root().join("a.png"));
    std::fs::write(&notes, "137").unwrap();
    std::fs::write(&picture, png(20, 20)).unwrap();
    third_line(&app);
    copy(&app, "text/uri-list", format!("{}\r\n{}\r\n", uri(&notes), uri(&picture)).as_bytes());
    app.key("ctrl+v");
    let all = wait_links(&app, 2);
    let (first, second) = (&all[0].1, &all[1].1);
    let wanted =
        SOURCE.replace("here\n", &format!("here[My \\[plan\\].txt](cerbo:///{first})\n![a.png](cerbo:///{second})\n"));
    wait_text(&app, &wanted);
    wait_file(&app, &uuid, &wanted);
    assert_eq!(stored(&app, first, "My [plan].txt"), b"137");
    assert_eq!(stored(&app, second, "a.png"), png(20, 20));
    app.get("page-image");
    // Both are one step.
    app.key("ctrl+z");
    wait_text(&app, SOURCE);

    // What some file managers offer.
    third_line(&app);
    app.key("shift+Home");
    copy(&app, "x-special/gnome-copied-files", format!("copy\n{}", uri(&picture)).as_bytes());
    app.key("ctrl+v");
    let all = wait_links(&app, 1);
    wait_text(&app, &SOURCE.replace("see here", &format!("![a.png](cerbo:///{})", all[0].1)));
}

#[test]
fn a_copied_picture_is_pasted_and_text_stays_text() {
    let (app, _) = writing(SOURCE);
    third_line(&app);
    app.key("shift+Home");
    copy(&app, "image/png", &png(40, 40));
    app.key("ctrl+v");
    let (name, uuid) = wait_links(&app, 1).remove(0);
    assert!(name.starts_with("pasted-20") && name.ends_with(".png"), "{name}");
    wait_text(&app, &SOURCE.replace("see here", &format!("![{name}](cerbo:///{uuid})")));
    assert!(stored(&app, &uuid, &name).starts_with(b"\x89PNG"));

    let before = objects(&app);
    app.key("ctrl+z");
    wait_text(&app, SOURCE);
    third_line(&app);
    copy(&app, TEXT, b" /etc/hosts and\r\n137");
    app.key("ctrl+v");
    wait_text(&app, &SOURCE.replace("here\n", "here /etc/hosts and\n137\n"));
    assert_eq!(objects(&app), before, "a path in a text is a text");
}

#[test]
fn a_file_that_is_gone_is_named_and_the_others_come() {
    let (app, _) = writing(SOURCE);
    let picture = app.root().join("a.png");
    std::fs::write(&picture, png(20, 20)).unwrap();
    let before = objects(&app);
    third_line(&app);
    copy(&app, "text/uri-list", format!("file:///nowhere/137.txt\r\n{}\r\n", uri(&picture)).as_bytes());
    app.key("ctrl+v");
    wait_said(&app, "Could not attach 137.txt: ");
    let all = wait_links(&app, 1);
    wait_text(&app, &SOURCE.replace("here\n", &format!("here![a.png](cerbo:///{})\n", all[0].1)));
    assert_eq!(objects(&app), before + 1, "nothing half made is left");
}

#[test]
fn files_go_where_they_are_dropped() {
    let (app, uuid) = writing(SOURCE);
    let (notes, picture) = (app.root().join("n.txt"), app.root().join("a.png"));
    std::fs::write(&notes, "137").unwrap();
    std::fs::write(&picture, png(20, 20)).unwrap();
    let list = format!("{}\r\n{}\r\n", uri(&picture), uri(&notes));
    app.key("ctrl+End");
    let at = place(&app, HERE);
    let marked = || app.get("page-editor-scroller").has_class("editor-drop");

    let drag = Drag::new(&app, &[("text/uri-list", list.as_bytes())]);
    drag.over(at);
    app.wait("the mark", || marked().then_some(()));
    shot(&app, "editor-drop");
    drag.leave();
    app.wait("no mark", || (!marked()).then_some(()));
    assert_eq!(text(&app), SOURCE);

    Drag::new(&app, &[("text/uri-list", list.as_bytes()), ("text/plain", b"no")]).drop_at(at);
    let all = wait_links(&app, 2);
    let new = format!("![a.png](cerbo:///{})\n[n.txt](cerbo:///{})", all[0].1, all[1].1);
    let dropped = text(&app);
    let at = dropped.find("![a.png]").unwrap();
    assert!((HERE - 1..=HERE + 1).contains(&at), "at {at}, not at the caret");
    let mut wanted = SOURCE.to_owned();
    wanted.insert_str(at, &new);
    assert_eq!(dropped, wanted);
    assert!(!marked());
    wait_file(&app, &uuid, &wanted);
    app.key("ctrl+z");
    wait_text(&app, SOURCE);
}

#[test]
fn data_of_other_programs_is_stored_as_a_file() {
    let (app, _) = writing(SOURCE);
    app.key("ctrl+End");
    let offers: [(&[(&str, &[u8])], &str, &[u8]); 3] = [
        (&[("text/html", b"<p>hi <b>137</b></p>"), ("text/plain", b"hi 137")], ".html", b"<p>hi <b>137</b></p>"),
        (&[("text/plain", b"only words 137")], ".txt", b"only words 137"),
        (&[("image/png", &png(30, 30))], ".png", &png(30, 30)),
    ];
    for (offer, ending, bytes) in offers {
        Drag::new(&app, offer).drop_at(place(&app, HERE));
        let (name, uuid) = wait_links(&app, 1).remove(0);
        assert!(name.starts_with("dropped-20") && name.ends_with(ending), "{name}");
        assert_eq!(stored(&app, &uuid, &name), bytes);
        assert_eq!(text(&app).contains("![dropped"), ending == ".png");
        app.key("ctrl+z");
        wait_text(&app, SOURCE);
        app.key("ctrl+End");
    }
}

/// Serves one picture, each time only after the sender said so.
fn slow_server() -> (String, Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (go, wait) = channel::<()>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let lines = BufReader::new(&stream).lines().map_while(Result::ok);
            lines.take_while(|l| !l.is_empty()).for_each(drop);
            if wait.recv().is_err() {
                return;
            }
            let body = png(40, 40);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = (&stream).write_all(&[head.into_bytes(), body].concat());
        }
    });
    (format!("http://{address}/river"), go)
}

#[test]
fn a_picture_from_the_web_comes_while_one_types() {
    let (app, _) = whole(SOURCE);
    write(&app);
    let (address, go) = slow_server();
    app.key("ctrl+End");
    let html = format!("<img src=\"{address}\">");
    Drag::new(&app, &[("text/uri-list", address.as_bytes()), ("text/html", html.as_bytes())])
        .drop_at(place(&app, HERE));
    // Text above moves the place, and saving does not wait.
    app.key("ctrl+Home");
    app.key("End");
    app.type_text(" two");
    let words = SOURCE.replace("Trip", "Trip two");
    wait_text(&app, &words);
    app.wait_state("unsaved", &json!(false));
    app.get("notices-editor-storing");
    go.send(()).unwrap();
    let (name, uuid) = wait_links(&app, 1).remove(0);
    assert_eq!(name, "river.png");
    assert_eq!(text(&app).replace(&format!("![river.png](cerbo:///{uuid})"), ""), words);
    assert!(text(&app).starts_with("# Trip two\n\nsee "));
    assert_eq!(stored(&app, &uuid, "river.png"), png(40, 40));
    app.gone("notices-editor-storing");
}

#[test]
fn a_file_that_comes_too_late_is_kept_and_said() {
    let (app, uuid) = whole(SOURCE);
    write(&app);
    let (address, go) = slow_server();
    let before = objects(&app);
    app.key("ctrl+End");
    Drag::new(&app, &[("text/uri-list", address.as_bytes())]).drop_at(place(&app, HERE));
    app.get("notices-editor-storing");
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    let other = file(&app, TEST_PAGE);
    wait_text(&app, &other);
    go.send(()).unwrap();
    wait_said(&app, "Stored 1 attachment, but the page changed before it could be linked");
    assert_eq!(objects(&app), before + 1);
    assert_eq!((file(&app, &uuid), text(&app)), (SOURCE.to_owned(), other));
}

#[test]
fn words_dragged_in_the_page_move() {
    let source = "# Trip\n\nalpha beta gamma\n\nend\n";
    let (app, _) = writing(source);
    let before = objects(&app);
    let beta = source.find("beta").unwrap();
    let at = place(&app, beta + 2);
    app.move_to(at.0, at.1);
    for _ in 0..2 {
        app.button(1, true);
        app.button(1, false);
    }
    app.wait("the word", || (ed(&app)["selection"] == json!([beta, beta + 4])).then_some(()));
    // Let the double click pass, or the next press makes three.
    std::thread::sleep(Duration::from_millis(450));
    let to = place(&app, source.find("end").unwrap());
    app.drag((at.0 + 3.0, at.1), to);
    app.wait("the word at its new place", || {
        let now = text(&app);
        (now.starts_with("# Trip\n\nalpha  gamma\n") && now.contains("beta")).then_some(())
    });
    assert_eq!(objects(&app), before, "nothing is stored");
}
