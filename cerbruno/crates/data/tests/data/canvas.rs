use cerbo_core::canvas::{Canvas, Edge, Node};
use cerbruno_shell::{MarkdownSpec, Mode, Plugin};
use cerbruno_testkit::covers;
use rune::{Cx, El, MagnifyEvent, PhysicalInput, TouchPhase, Tx};
use rune_kit::{KitCx, Markdown};
use serde_json::json;

use super::*;

const FILE: &str = "canvas.json";
const BOARD: &str = "data-canvas";

const UUID: &str = "ca000137-0000-4000-8000-000000000138";

/// Markdown with links that open. Another crate draws it in the app; without
/// that one its links are only words.
static READS: Plugin = Plugin {
    name: "reads",
    init: |s| s.services_mut().markdown = markdown,
    ..Plugin::EMPTY
};

fn markdown(_: &Shell, spec: &MarkdownSpec, cx: &mut Cx<Shell>) -> El {
    Markdown::new(spec.text.to_owned())
        .key(spec.key.to_owned())
        .selectable(true)
        .on_link_tx(|_: &mut Shell, url, tx| tx.open_url(url).expect("a web address"))
        .build(&cx.kit())
}

/// The board of the test vault, opened in `mode`.
fn board(mode: Mode) -> App {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let object = vault.board().canvas;
    start(home, vault, object, mode)
}

/// A canvas "Mine" with this in its file.
fn mine(text: &str, mode: Mode) -> App {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.board();
    let meta = "a cerbo:Canvas ;\n\tschema:name \"Mine\"";
    vault.write_object(UUID, meta, &[(FILE, text.as_bytes())]);
    start(home, vault, UUID, mode)
}

fn start(home: TestHome, vault: TestVault, object: &str, mode: Mode) -> App {
    let ui = Ui::open(&home, &vault, &[&PLUGIN, &READS, &COMMANDS]);
    let mut app = App::with(ui, home, vault, object);
    app.set_mode(mode);
    app.open_object(object);
    app
}

/// Two cards side by side and one far below, without a group.
fn three(mode: Mode) -> App {
    let text = |id: &str, x: i32, y: i32| json!({"id": id, "type": "text", "x": x, "y": y, "width": 200, "height": 100, "text": id});
    let board = json!({
        "nodes": [text("a", 0, 0), text("b", 400, 0), text("c", 0, 400)],
        "edges": [{"id": "ab", "fromNode": "a", "toNode": "b"}, {"id": "bc", "fromNode": "b", "toNode": "c"}],
    });
    mine(&board.to_string(), mode)
}

impl App {
    fn set_mode(&mut self, mode: Mode) {
        self.ui.rt.update(move |s, tx| s.set_mode(mode, tx));
        self.ui.frame(0.0);
    }

    /// The bars grow for the first finger and move the board: measure after
    /// that.
    fn with_fingers(&mut self) {
        self.ui.rt.set_touch_controls(true);
        self.ui.frame(0.0);
    }

    fn open_object(&mut self, object: &str) {
        let to = Target::object(object);
        self.ui.rt.update(|s, tx| s.open(to, How::Push, tx));
        self.ui.until_shown("list", "Board");
        // Everything is read and laid out.
        self.let_time_pass();
    }

    fn stored(&self) -> Canvas {
        serde_json::from_str(&self.file(FILE)).unwrap()
    }

    /// Another program changes the file.
    fn write_theirs(&self, change: impl FnOnce(&mut Canvas)) {
        let mut theirs = self.stored();
        change(&mut theirs);
        let theirs = serde_json::to_string(&theirs).unwrap();
        std::fs::write(self.path(FILE), theirs).unwrap();
    }

    fn stored_card(&self, id: &str) -> Node {
        let mut cards = self.stored().nodes.into_iter();
        cards.find(|n| n.id == id).unwrap()
    }

    fn stored_edge(&self, id: &str) -> Option<Edge> {
        self.stored().edges.into_iter().find(|e| e.id == id)
    }

    /// Wait until the saved canvas is like this.
    fn until_saved(&mut self, what: &str, is: impl Fn(&Canvas) -> bool) {
        self.until_file(FILE, what, |text| {
            serde_json::from_str(text).is_ok_and(|canvas| is(&canvas))
        });
    }

    /// Where a card is in the window.
    fn place(&self, card: &str) -> [f32; 4] {
        self.ui.look(&format!("data-card-{card}")).rect
    }

    /// A place on a card, in parts of its size.
    fn on(&self, card: &str, part: [f32; 2]) -> (f32, f32) {
        let [x, y, w, h] = self.place(card);
        (x + w * part[0], y + h * part[1])
    }

    fn middle(&self, card: &str) -> (f32, f32) {
        self.on(card, [0.5, 0.5])
    }

    /// The window's points for one of the board.
    fn zoom(&self) -> f32 {
        self.ui.look(BOARD).scale * self.ui.look("cards").scale
    }

    fn click_card(&mut self, card: &str) {
        let (x, y) = self.middle(card);
        self.ui.click_at(x, y);
        // The next click is not a double one.
        self.ui.frame(0.6);
    }

    fn double_click_at(&mut self, (x, y): (f32, f32)) {
        self.ui.click_at(x, y);
        self.ui.click_at(x, y);
        self.ui.frame(0.5);
    }

    /// Drag a card by this much of the board.
    fn drag_card(&mut self, card: &str, [dx, dy]: [f32; 2]) {
        let (x, y) = self.middle(card);
        let zoom = self.zoom();
        self.ui.drag_at((x, y), (x + dx * zoom, y + dy * zoom));
        self.ui.frame(0.6);
    }

    fn hold(&mut self, mods: Mods) {
        self.ui.rt.physical_input(PhysicalInput::Modifiers(mods));
    }

    fn with_ctrl(&mut self, act: impl FnOnce(&mut App)) {
        self.hold(Mods {
            ctrl: true,
            cmd: true,
            ..Mods::NONE
        });
        act(self);
        self.hold(Mods::NONE);
    }

    /// Whether this one is selected, as a screen reader is told.
    fn is_picked(&self, name: &str) -> bool {
        let tree = self.ui.rt.accessibility_tree();
        let mut named = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::ListItem && n.label() == Some(name));
        let (_, node) = named.next().unwrap_or_else(|| panic!("no {name}"));
        node.is_selected() == Some(true)
    }

    fn can(&self, button: &str) -> bool {
        let elements = self.ui.rt.elements().into_iter();
        let mut found = elements.filter(|e| e.role == "button" && !e.disabled);
        found.any(|e| e.accessible_name.as_deref() == Some(button))
    }

    fn has_dialog(&self) -> bool {
        self.ui.shows("data-canvas-dialog-dialog")
    }

    /// Press the button of the dialog, which then goes away.
    fn finish(&mut self, button: &str) {
        self.ui.click("button", button);
        self.ui.frame(0.5);
        assert!(!self.has_dialog(), "the dialog stays");
    }

    fn ask(&mut self, button: &str) {
        self.ui.click("button", button);
        self.ui.frame(0.5);
        assert!(self.has_dialog());
    }

    fn ctrl_wheel(&mut self, (x, y): (f32, f32), ticks: f32) {
        self.with_ctrl(|app| {
            app.ui.rt.pointer_move(x, y);
            app.ui.rt.pinch_wheel(x, y, ticks * 40.0, Some(ticks));
            app.ui.frame(0.0);
        });
    }
}

/// Something that is not the person closes every dialog.
fn close_dialogs(app: &mut App) {
    app.close_dialogs();
    assert!(!app.has_dialog());
}

/// Something saves everything, such as the start of a sync.
fn save_everything(app: &mut App) {
    app.ui
        .rt
        .update(|s: &mut Shell, tx: &mut Tx| s.after_flush(|_, _| {}, tx));
}

fn close_to(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}

fn all_close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| close_to(*a, b))
}

// Looking.

#[test]
fn a_canvas_opens_whole_and_for_reading() {
    covers!("viewers-36");
    let mut app = board(Mode::Read);
    let before = app.file(FILE);
    let [bx, by, bw, bh] = app.ui.look(BOARD).rect;
    for card in ["t1", "f1", "f2", "g1"] {
        let [x, y, w, h] = app.place(card);
        assert!(
            x > bx && y > by && x + w < bx + bw && y + h < by + bh,
            "{card}"
        );
    }
    // Places and sizes are those of the file.
    let (zoom, [gx, gy, gw, _], [x, y, w, h]) = (app.zoom(), app.place("g1"), app.place("f1"));
    assert!(
        close_to(gw, 800.0 * zoom)
            && all_close(
                [x, y, w, h],
                [
                    gx + 440.0 * zoom,
                    gy + 60.0 * zoom,
                    320.0 * zoom,
                    200.0 * zoom
                ],
            )
    );
    for words in ["Plan", "about", "part of"] {
        assert!(app.ui.says(words), "{words}");
    }

    // Nothing here can be changed.
    assert!(app.ui.has("toolbar", "Canvas") && app.can("Zoom in"));
    for button in ["Add text", "Add object", "Add link", "Edit", "Delete"] {
        assert!(!app.ui.has("button", button), "{button}");
    }
    let (from, to) = (app.place("t1"), app.place("f1"));
    app.drag_card("t1", [0.0, 60.0]);
    let moved = 60.0 * zoom;
    assert!(close_to(app.place("t1")[1], from[1] + moved));
    assert!(
        close_to(app.place("f1")[1], to[1] + moved),
        "the whole board went"
    );
    let at = app.middle("t1");
    app.double_click_at(at);
    app.ui.keys("delete");
    assert!(!app.has_dialog() && !app.is_picked("Text: **Start** here"));

    // Edit mode has the tools, and reading takes them away again.
    app.set_mode(Mode::Write);
    assert!(app.can("Add text") && app.can("Add object") && app.can("Add link"));
    app.click_card("t1");
    assert!(app.is_picked("Text: **Start** here") && app.can("Delete"));
    app.set_mode(Mode::Read);
    assert!(!app.ui.has("button", "Add text") && app.ui.shows("data-card-t1"));
    assert!(!app.is_picked("Text: **Start** here"));
    app.let_time_pass();
    assert_eq!(app.file(FILE), before);
}

#[test]
fn colours_are_drawn_as_stored() {
    covers!("viewers-36", "viewers-44");
    let card = |id: &str, y: i32, color: &str| json!({"id": id, "type": "text", "x": 0, "y": y, "width": 200, "height": 60, "text": id, "color": color});
    let cards = [
        card("one", 0, "4"),
        card("two", 100, "#8b5cf6"),
        card("three", 200, "blue"),
    ];
    let app = mine(
        &json!({"nodes": cards, "edges": []}).to_string(),
        Mode::Read,
    );
    let border = |card: &str| {
        let elements = app.ui.rt.elements();
        let at = elements
            .iter()
            .position(|e| e.key.as_deref() == Some(&format!("data-card-{card}")));
        let frame = elements
            .iter()
            .find(|e| e.parent == at && e.key.as_deref() == Some("frame"));
        frame.unwrap().border_color.unwrap()
    };
    let green = if app.ui.shell().is_dark() {
        0x4ade80
    } else {
        0x22c55e
    };
    assert_eq!(border("one"), Color::srgb(green));
    assert_eq!(border("two"), Color::srgb(0x8b5cf6));
    assert!(![border("one"), border("two")].contains(&border("three")));
}

#[test]
fn an_empty_canvas_says_what_to_do() {
    covers!("viewers-36");
    let mut app = mine("{\"nodes\":[],\"edges\":[]}", Mode::Read);
    let elements = app.ui.rt.elements();
    let has = |words: &str| elements.iter().any(|e| e.text.as_deref() == Some(words));
    assert!(has("An empty canvas."));
    app.set_mode(Mode::Write);
    let more = "An empty canvas. Add a text, an object or a link card from the toolbar.";
    assert!(app.ui.says(more));
}

#[test]
fn a_damaged_canvas_is_an_error_and_stays_as_it_is() {
    covers!("viewers-36");
    let app = mine("{\"nodes\": 137}", Mode::Write);
    let alert = app.ui.rt.elements().into_iter().find(|e| e.role == "alert");
    let why = alert.unwrap().label.unwrap();
    assert!(why.contains(FILE) || why.contains("nodes"), "{why}");
    assert!(!app.ui.has("button", "Add text"));
    assert_eq!(app.file(FILE), "{\"nodes\": 137}");
}

#[test]
fn a_damaged_canvas_cannot_be_edited_until_it_is_repaired() {
    covers!("viewers-36");
    let mut app = mine("{\"nodes\": 137}", Mode::Read);
    assert!(!app.ui.shell().can_edit());
    std::fs::write(app.path(FILE), "{\"nodes\":[],\"edges\":[]}").unwrap();
    app.ui.until("the canvas can be edited", |s| s.can_edit());
    app.ui.until_said("An empty canvas.");
}

#[test]
fn the_error_of_a_damaged_canvas_is_read_to_its_end() {
    covers!("viewers-36");
    let mut app = mine("{\"nodes\": 137}", Mode::Read);
    app.ui.resize(700.0, 700.0);
    app.ui.frame(0.5);
    let alert = app.ui.rt.elements().into_iter().find(|e| e.role == "alert");
    let [x, _, w, h] = alert.unwrap().rect;
    let [mx, _, mw, _] = app.ui.look("main").rect;
    assert!(x + w <= mx + mw, "{x} {w}");
    assert!(h > 30.0, "it has several lines: {h}");
}

#[test]
fn cards_show_what_they_are_about() {
    covers!("viewers-37");
    let site = "https://example.org/137";
    let board = json!({
        "nodes": [
            {"id": "g", "type": "group", "x": -50, "y": -50, "width": 900, "height": 700, "label": "Everything"},
            {"id": "t", "type": "text", "x": 0, "y": 0, "width": 300, "height": 100, "text": "**Bold** and [site](https://example.org/in-text)"},
            {"id": "o", "type": "file", "x": 0, "y": 150, "width": 320, "height": 120, "file": "cerbo:///ca000137-0000-4000-8000-000000000002"},
            {"id": "m", "type": "file", "x": 0, "y": 300, "width": 320, "height": 80, "file": "cerbo:///ca000137-0000-4000-8000-000000000137"},
            {"id": "p", "type": "file", "x": 0, "y": 400, "width": 320, "height": 80, "file": "Notes/Ann.md"},
            {"id": "l", "type": "link", "x": 0, "y": 500, "width": 320, "height": 100, "url": site},
        ],
        "edges": [],
    });
    let mut app = mine(&board.to_string(), Mode::Read);
    app.ui.until_said("A town by the river.");
    let elements = app.ui.rt.elements();
    let has = |words: &str| elements.iter().any(|e| e.text.as_deref() == Some(words));
    // The first heading of the note is its title, so it is not repeated.
    assert!(has("Dashin") && has("A town by the river."));
    assert!(has("Everything") && has("example.org") && has(site));
    assert!(has("This object is missing from the vault."));
    assert!(has("Not an object of this vault: Notes/Ann.md"));
    assert!(app.ui.says("Bold and site") && !app.ui.says("**"));

    app.ui.click("link", &format!("Open {site}"));
    assert_eq!(app.ui.outside().addresses, [site]);
    // A link in a text is followed too, although the board takes drags.
    let in_text = "https://example.org/in-text";
    app.ui.frame(1.0);
    let links = app.ui.rt.links(in_text);
    let [x, y, w, h] = links.first().expect("a link in reach").lines[0];
    app.ui.click_at(x + w / 2.0, y + h / 2.0);
    assert_eq!(app.ui.outside().addresses, [site, in_text]);

    app.ui.click("link", "Open Dashin");
    let dashin = "ca000137-0000-4000-8000-000000000002";
    app.ui
        .until("the note opens", |s| s.target().uuid() == Some(dashin));
}

#[test]
fn a_link_card_with_an_object_opens_it() {
    covers!("viewers-37");
    let dashin = "ca000137-0000-4000-8000-000000000002";
    let url = format!("cerbo:///{dashin}");
    let card =
        json!({"id": "l", "type": "link", "x": 0, "y": 0, "width": 400, "height": 100, "url": url});
    let board = json!({"nodes": [card], "edges": []});
    let mut app = mine(&board.to_string(), Mode::Read);
    app.ui.click("link", &format!("Open {url}"));
    app.ui
        .until("the note opens", |s| s.target().uuid() == Some(dashin));
    assert!(app.ui.outside().addresses.is_empty());
}

#[test]
fn a_changed_note_changes_its_card() {
    covers!("viewers-37");
    let mut app = board(Mode::Read);
    app.ui.until_said("A town by the river.");
    let dashin = app.vault.object("ca000137-0000-4000-8000-000000000002");
    std::fs::write(dashin.join("page.md"), "# Dashin\n\nA village by now.\n").unwrap();
    app.ui.until_said("A village by now.");
}

// Moving around.

#[test]
fn the_board_is_moved_and_zoomed() {
    covers!("viewers-42", "tree-60");
    let mut app = three(Mode::Write);
    let before = app.file(FILE);
    let fitted = app.place("a");
    let [bx, by, bw, bh] = app.ui.look(BOARD).rect;
    let middle = (bx + bw / 2.0, by + bh / 2.0);

    // Dragging the empty board, then the wheel both ways.
    app.ui.drag_at(middle, (middle.0 + 60.0, middle.1 + 30.0));
    let [x, y, w, h] = fitted;
    assert!(all_close(app.place("a"), [x + 60.0, y + 30.0, w, h]));
    app.ui.rt.pointer_move(middle.0, middle.1);
    app.ui.rt.wheel_xy(middle.0, middle.1, -20.0, -30.0);
    app.ui.frame(0.0);
    assert!(all_close(app.place("a"), [x + 40.0, y, w, h]));
    app.ui.click("button", "Fit view");
    assert!(
        all_close(app.place("a"), fitted),
        "{:?} {fitted:?}",
        app.place("a")
    );

    // The buttons zoom around the middle of the board.
    let from_middle = |app: &App| {
        let [x, y, ..] = app.place("a");
        [x - middle.0, y - middle.1]
    };
    let start = from_middle(&app);
    app.ui.click("button", "Zoom in");
    let near = from_middle(&app);
    assert!(close_to(app.place("a")[2], w * 1.2));
    assert!(close_to(near[0], start[0] * 1.2) && close_to(near[1], start[1] * 1.2));
    app.ui.click("button", "Zoom out");
    assert!(all_close(app.place("a"), fitted));

    // Not nearer than 4 and not further than 0.05.
    for _ in 0..20 {
        app.ui.click("button", "Zoom in");
    }
    assert!((app.zoom() - 4.0).abs() < 0.001, "{}", app.zoom());
    for _ in 0..40 {
        app.ui.click("button", "Zoom out");
    }
    assert!((app.zoom() - 0.05).abs() < 0.001, "{}", app.zoom());
    app.ui.click("button", "Fit view");
    app.ui.frame(0.6);

    app.double_click_at(middle);
    assert!(
        all_close(app.place("a"), fitted),
        "a double click does not zoom"
    );
    app.let_time_pass();
    assert_eq!(app.file(FILE), before, "looking around saves nothing");
}

#[test]
fn ctrl_and_the_wheel_zoom_the_board_only() {
    covers!("viewers-43");
    let mut app = board(Mode::Read);
    let toolbar = app.ui.look("data-canvas-toolbar").rect;
    let title = app.ui.look("title").rect;
    // Over a card, and toward the pointer.
    let at = app.on("f1", [0.25, 0.75]);
    let [_, _, w, _] = app.place("f1");
    app.ctrl_wheel(at, 1.0);
    let nearer = 2f32.powf(0.2);
    assert!(
        close_to(app.place("f1")[2], w * nearer),
        "{:?}",
        app.place("f1")
    );
    let now = app.on("f1", [0.25, 0.75]);
    assert!(
        close_to(now.0, at.0) && close_to(now.1, at.1),
        "{now:?} {at:?}"
    );
    assert!(app.ui.look("title").rect[2] > title[2]);
    app.ctrl_wheel(at, -1.0);
    assert!(close_to(app.place("f1")[2], w));

    // Two fingers.
    app.ui
        .rt
        .magnify_event(MagnifyEvent::new(0.5).at(at.0, at.1));
    app.ui.frame(0.0);
    assert!(close_to(app.place("f1")[2], w * 1.5));
    assert_eq!(app.ui.look("data-canvas-toolbar").rect, toolbar);
    // Also above the board.
    let (x, y) = (toolbar[0] + toolbar[2] / 2.0, toolbar[1] + toolbar[3] / 2.0);
    app.ctrl_wheel((x, y), -1.0);
    assert!(close_to(app.place("f1")[2], w * 1.5 / nearer));
    assert_eq!(app.ui.look("data-canvas-toolbar").rect, toolbar);
}

#[test]
fn the_board_ends_with_the_window() {
    covers!("viewers-42");
    let mut app = three(Mode::Write);
    app.ui.click("button", "Fit view");
    let bottom = app.bottom(BOARD);
    assert!(close_to(bottom, app.bottom("main")), "{bottom}");
    // As much is free above the highest card as below the lowest one.
    let above = app.place("a")[1] - app.ui.look(BOARD).rect[1];
    let below = bottom - app.bottom("data-card-c");
    assert!(above > 0.0 && close_to(above, below), "{above} {below}");
}

// Changing cards.

#[test]
fn cards_are_dragged() {
    covers!("viewers-39");
    let mut app = three(Mode::Write);
    app.drag_card("a", [30.0, 80.0]);
    app.until_saved("a moved", |c| (c.nodes[0].x, c.nodes[0].y) == (30.0, 80.0));
    assert_eq!(
        (app.stored_card("b").x, app.stored_card("c").y),
        (400.0, 400.0)
    );

    // Several together, by any of them.
    app.click_card("a");
    app.with_ctrl(|app| app.click_card("c"));
    assert!(app.is_picked("Text: a") && app.is_picked("Text: c") && !app.is_picked("Text: b"));
    app.drag_card("c", [100.0, -40.0]);
    app.until_saved("both moved", |c| {
        let places: Vec<_> = c.nodes.iter().map(|n| (n.x, n.y)).collect();
        places == [(130.0, 40.0), (400.0, 0.0), (100.0, 360.0)]
    });

    // Escape puts back what is being dragged.
    let from = app.middle("b");
    app.ui.rt.pointer_move(from.0, from.1);
    app.ui.rt.pointer_down(from.0, from.1);
    app.ui.rt.pointer_move(from.0 + 60.0, from.1 + 60.0);
    app.ui.frame(0.0);
    assert!(close_to(app.middle("b").0, from.0 + 60.0));
    app.ui.keys("escape");
    app.ui.rt.pointer_up(from.0 + 60.0, from.1 + 60.0);
    app.ui.frame(0.0);
    assert!(close_to(app.middle("b").0, from.0));
    app.let_time_pass();
    assert_eq!(app.stored_card("b").x, 400.0);
}

#[test]
fn a_box_and_the_keys_choose_and_move_cards() {
    covers!("viewers-39");
    let mut app = three(Mode::Write);
    let [x, y, ..] = app.place("a");
    let to = app.middle("b");
    app.hold(Mods {
        shift: true,
        ..Mods::NONE
    });
    app.ui.drag_at((x - 10.0, y - 10.0), to);
    app.hold(Mods::NONE);
    assert!(app.is_picked("Text: a") && app.is_picked("Text: b") && !app.is_picked("Text: c"));
    app.ui.keys("right");
    app.ui.keys("shift+down");
    app.until_saved("both moved", |c| {
        let places: Vec<_> = c.nodes.iter().map(|n| (n.x, n.y)).collect();
        places == [(5.0, 20.0), (405.0, 20.0), (0.0, 400.0)]
    });
    app.ui.keys("escape");
    assert!(!app.is_picked("Text: a") && !app.can("Delete"));
}

#[test]
fn a_group_takes_its_cards_along() {
    covers!("viewers-39", "viewers-44");
    let mut app = board(Mode::Write);
    let (x, y) = app.on("g1", [0.5, 0.9]);
    let zoom = app.zoom();
    app.ui.drag_at((x, y), (x + 50.0 * zoom, y + 20.0 * zoom));
    app.until_saved("the group and its cards moved", |c| {
        let places: Vec<_> = c.nodes.iter().map(|n| (n.x, n.y)).collect();
        places == [(10.0, -40.0), (50.0, 20.0), (450.0, 20.0), (0.0, 420.0)]
    });
    // A card that was dragged out of the group stays when the group goes on.
    app.ui.frame(0.6);
    app.drag_card("t1", [0.0, 330.0]);
    app.until_saved("the card left", |c| c.nodes[1].y == 350.0);
    let (x, y) = app.on("g1", [0.5, 0.9]);
    app.ui.drag_at((x, y), (x + 30.0 * zoom, y));
    app.until_saved("the group moved on", |c| c.nodes[0].x == 40.0);
    let (left, inside) = (app.stored_card("t1"), app.stored_card("f1"));
    assert_eq!((left.x, inside.x), (50.0, 480.0));
    let group = app.stored_card("g1");
    assert_eq!(
        (group.color.as_deref(), group.label.as_deref()),
        (Some("1"), Some("Plan"))
    );
}

#[test]
fn cards_are_resized_at_their_corners() {
    covers!("viewers-39");
    let mut app = board(Mode::Write);
    let zoom = app.zoom();
    assert!(!app.ui.has("image", "Resize at the bottom-right"));
    app.click_card("t1");
    let (x, y) = app.on("t1", [1.0, 1.0]);
    app.ui.drag_at((x, y), (x + 50.0 * zoom, y + 40.0 * zoom));
    app.until_saved("the card grew", |c| {
        (c.nodes[1].width, c.nodes[1].height) == (300.0, 100.0)
    });
    assert_eq!(
        (app.stored_card("t1").x, app.stored_card("t1").y),
        (0.0, 0.0)
    );
    app.ui.frame(0.6);
    // From the other corner, further than it may.
    let (x, y) = app.on("t1", [0.0, 0.0]);
    app.ui.drag_at((x, y), (x + 900.0 * zoom, y + 900.0 * zoom));
    app.until_saved("the card is as small as it may be", |c| {
        let n = &c.nodes[1];
        [n.x, n.y, n.width, n.height] == [260.0, 70.0, 40.0, 30.0]
    });
    // Its right and lower side stayed where they were; now a group.
    app.ui.frame(0.6);
    let (x, y) = app.on("g1", [0.5, 0.9]);
    app.ui.click_at(x, y);
    app.ui.frame(0.6);
    let (x, y) = app.on("g1", [1.0, 1.0]);
    app.ui.drag_at((x, y), (x - 900.0 * zoom, y - 900.0 * zoom));
    app.until_saved("the group is small", |c| {
        (c.nodes[0].width, c.nodes[0].height) == (80.0, 60.0)
    });
    assert_eq!(
        app.stored_card("f1").x,
        400.0,
        "resizing a group moves nothing"
    );
}

#[test]
fn a_double_click_edits_the_text_of_a_card() {
    covers!("viewers-39");
    let mut app = board(Mode::Write);
    let at = app.middle("t1");
    app.double_click_at(at);
    assert!(app.has_dialog() && app.ui.says("Edit text"));
    app.rewrite("A *new*\n\nstart");
    app.ui.keys("ctrl+enter");
    app.ui.frame(0.5);
    assert!(!app.has_dialog());
    app.until_saved("the text", |c| {
        c.nodes[1].text.as_deref() == Some("A *new*\n\nstart")
    });
    assert!(app.ui.says("A new"));

    // Edit of the toolbar does the same, and Cancel changes nothing.
    app.click_card("t1");
    app.ask("Edit");
    app.rewrite("never");
    app.finish("Cancel");
    app.ask("Edit");
    app.rewrite("");
    app.finish("Save");
    app.until_saved("no text", |c| c.nodes[1].text.as_deref() == Some(""));
    // Other cards have no text to edit.
    let (x, y) = app.on("f1", [0.5, 0.8]);
    app.double_click_at((x, y));
    assert!(!app.has_dialog() && !app.can("Edit") && app.can("Delete"));
}

#[test]
fn cards_are_deleted_with_their_edges() {
    covers!("viewers-39");
    let mut app = board(Mode::Write);
    app.click_card("t1");
    app.ui.keys("delete");
    app.until_saved("the card and its edge are gone", |c| {
        c.nodes.iter().all(|n| n.id != "t1") && c.edges.iter().all(|e| e.id != "e1")
    });
    assert!(app.stored_edge("e2").is_some() && !app.ui.shows("data-card-t1"));
    // A group leaves its cards.
    let (x, y) = app.on("g1", [0.2, 0.9]);
    app.ui.click_at(x, y);
    app.ui.click("button", "Delete");
    app.until_saved("the group is gone", |c| {
        c.nodes.len() == 2 && c.edges.is_empty()
    });
    assert!(app.ui.shows("data-card-f1") && app.stored_card("f1").x == 400.0);
    app.ui.frame(0.6);
    app.click_card("f2");
    app.ui.keys("backspace");
    app.until_saved("one is left", |c| c.nodes.len() == 1);
    // Nothing is selected any more.
    app.ui.keys("backspace");
    app.let_time_pass();
    assert_eq!(app.stored().nodes.len(), 1);
}

#[test]
fn the_keys_are_about_the_selected_card_and_not_the_canvas() {
    covers!("viewers-39");
    let mut app = board(Mode::Write);
    app.click_card("t1");
    for _ in 0..3 {
        app.ui.keys("right");
    }
    app.until_saved("the card moved", |c| c.nodes[1].x == 15.0);
    // Also when the focus went away meanwhile.
    app.lose_focus();
    app.ui.keys("left");
    app.until_saved("the card moved back", |c| c.nodes[1].x == 10.0);
    app.ui.keys("delete");
    app.until_saved("the card is gone", |c| c.nodes.len() == 3);

    // An edge that was selected by its label.
    app.ui.click("listitem", "part of");
    app.ui.frame(0.6);
    app.ui.keys("delete");
    app.until_saved("the edge is gone", |c| c.edges.is_empty());
    app.click_card("f2");
    app.ui.keys("backspace");
    app.until_saved("the other card is gone", |c| c.nodes.len() == 2);
    assert!(app.commands().is_empty(), "{:?}", app.commands());

    // With nothing selected the key is about the canvas again.
    app.ui.keys("delete");
    assert_eq!(app.commands(), ["page.delete"]);
    app.set_mode(Mode::Read);
    let (x, y) = app.on("f1", [0.9, 0.9]);
    app.ui.click_at(x, y);
    app.ui.keys("backspace");
    assert_eq!(app.commands().len(), 2);
    assert_eq!(app.stored().nodes.len(), 2);
}

#[test]
fn delete_in_a_drag_does_nothing() {
    covers!("viewers-39");
    let mut app = three(Mode::Write);
    let from = app.middle("b");
    app.ui.rt.pointer_move(from.0, from.1);
    app.ui.rt.pointer_down(from.0, from.1);
    app.ui.rt.pointer_move(from.0 + 60.0, from.1);
    app.ui.frame(0.0);
    app.ui.keys("delete");
    app.ui.rt.pointer_up(from.0 + 60.0, from.1);
    app.ui.frame(0.0);
    app.until_saved("the card moved", |c| c.nodes[1].x > 400.0);
    assert_eq!(app.stored().nodes.len(), 3);
    assert!(app.commands().is_empty());
}

#[test]
fn a_selected_card_stays_under_the_others() {
    covers!("viewers-39");
    let text = |id: &str, x: i32| json!({"id": id, "type": "text", "x": x, "y": 0, "width": 300, "height": 200, "text": id});
    let board = json!({"nodes": [text("low", 0), text("high", 150)], "edges": []});
    let mut app = mine(&board.to_string(), Mode::Write);
    let (x, y) = app.on("low", [0.2, 0.5]);
    app.ui.click_at(x, y);
    app.ui.frame(0.6);
    assert!(app.is_picked("Text: low"));
    let (x, y) = app.on("low", [0.8, 0.5]);
    app.ui.click_at(x, y);
    assert!(app.is_picked("Text: high") && !app.is_picked("Text: low"));
}

// Adding cards.

#[test]
fn text_cards_are_added() {
    covers!("viewers-40");
    let mut app = board(Mode::Write);
    app.ask("Add text");
    assert!(app.ui.says("Text of the card (Markdown)"));
    assert!(!app.can("Add"), "nothing is typed yet");
    app.write("  ");
    app.ui.keys("ctrl+enter");
    assert!(app.has_dialog() && !app.can("Add"));
    app.rewrite("one\ntwo\nthree\nfour");
    app.finish("Add");
    app.until_saved("the card", |c| c.nodes.len() == 5);
    let card = app.stored().nodes.pop().unwrap();
    assert_eq!(card.text.as_deref(), Some("one\ntwo\nthree\nfour"));
    assert_eq!((card.width, card.height), (250.0, 132.0));
    assert!(card.id.len() == 16 && card.id.bytes().all(|b| b.is_ascii_hexdigit()));
    // In the middle of what is seen, and selected alone.
    let [bx, by, bw, bh] = app.ui.look(BOARD).rect;
    let (x, y) = app.middle(&card.id);
    assert!(close_to(x, bx + bw / 2.0) && close_to(y, by + bh / 2.0));
    assert!(app.is_picked("Text: one"));
    app.ui.keys("delete");
    app.until_saved("only the new one was selected", |c| c.nodes.len() == 4);
}

#[test]
fn a_new_card_does_not_hide_the_one_before() {
    covers!("viewers-40");
    let mut app = three(Mode::Write);
    // The third one is higher than the others.
    for text in ["one", "two", "1\n2\n3\n4"] {
        app.ask("Add text");
        app.write(text);
        app.finish("Add");
    }
    app.until_saved("the cards", |c| c.nodes.len() == 6);
    let cards = app.stored().nodes.split_off(3);
    let middle = |n: &Node| (n.x + n.width / 2.0, n.y + n.height / 2.0);
    let (x, y) = middle(&cards[0]);
    assert_eq!(middle(&cards[1]), (x + 24.0, y + 24.0));
    assert_eq!(middle(&cards[2]), (x + 48.0, y + 48.0));
}

#[test]
fn object_cards_are_added() {
    covers!("viewers-40");
    let mut app = board(Mode::Write);
    app.ask("Add object");
    assert!(app.ui.says("Add an object"));
    assert!(app.ui.says("Choose the note or object the card shows."));
    // Not the canvas itself, though its title has this too.
    assert_eq!(app.choices().len(), 2, "{:?}", app.choices());
    app.write("board");
    assert!(app.choices().is_empty() && app.ui.says("Nothing matches."));
    app.rewrite("an");
    assert!(app.choices()[0].starts_with("Ann"));
    app.ui.keys("enter");
    app.ui.frame(0.5);
    assert!(!app.has_dialog());
    app.until_saved("the card", |c| c.nodes.len() == 5);
    let card = app.stored().nodes.pop().unwrap();
    let ann = "cerbo:///ca000137-0000-4000-8000-000000000003";
    assert_eq!(card.file.as_deref(), Some(ann));
    assert_eq!((card.width, card.height), (320.0, 200.0));
    app.ui.until_said("Ann writes the plan.");
    app.ask("Add object");
    app.finish("Cancel");
    assert_eq!(app.stored().nodes.len(), 5);
}

#[test]
fn the_search_for_an_object_is_like_that_of_links() {
    covers!("viewers-40");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let object = vault.board().canvas;
    for i in 0..60 {
        let uuid = format!("0b000137-0000-4000-8000-0000000{:05}", i);
        let meta = format!("a schema:NoteDigitalDocument ;\n\tschema:name \"Note {i:02}\"");
        vault.write_object(&uuid, &meta, &[("page.md", b"")]);
    }
    let meta = "a schema:NoteDigitalDocument ;\n\tschema:name \"A plan\" ;\n\tcerbo:virtualPath \"Work/Plans\"";
    vault.write_object(
        "0b000137-0000-4000-8000-000000000137",
        meta,
        &[("page.md", b"")],
    );
    let view = "a schema:ItemList ;\n\tschema:name \"Plan view\"";
    vault.write_object("0b000137-0000-4000-8000-000000000138", view, &[]);
    let meta = "a schema:NoteDigitalDocument ;\n\tschema:name \"Planet\"";
    vault.write_object(
        "0b000137-0000-4000-8000-000000000139",
        meta,
        &[("page.md", b"")],
    );
    let mut app = start(home, vault, object, Mode::Write);
    app.ask("Add object");
    app.write("plan");
    let found = app.choices();
    assert_eq!(found.len(), 2, "no views: {found:?}");
    assert!(
        found[0].starts_with("Planet") && found[1].starts_with("A plan"),
        "{found:?}"
    );
    assert!(app.ui.says("Work/Plans"));
    app.rewrite("note");
    app.ui.keys("end");
    let list = app
        .ui
        .rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "option");
    assert!(list.count() <= 50);
}

#[test]
fn link_cards_are_added() {
    covers!("viewers-40");
    let mut app = board(Mode::Write);
    app.ask("Add link");
    app.write("two words");
    app.ui.click("button", "Add");
    let why = "Type a web address, such as example.org.";
    assert!(app.has_dialog() && app.ui.has("alert", why));
    app.rewrite("example.org/137");
    app.ui.keys("enter");
    app.ui.frame(0.5);
    assert!(!app.has_dialog());
    app.until_saved("the card", |c| c.nodes.len() == 5);
    let card = app.stored().nodes.pop().unwrap();
    assert_eq!(card.url.as_deref(), Some("https://example.org/137"));
    assert_eq!((card.width, card.height), (320.0, 100.0));
    assert!(app.is_picked("Link: https://example.org/137"));
}

#[test]
fn a_narrow_window_has_the_same_tools() {
    covers!("viewers-40");
    let mut app = board(Mode::Write);
    app.ui.resize(400.0, 700.0);
    app.ui.frame(0.5);
    for button in ["Add text", "Add object", "Add link", "Fit view"] {
        assert!(app.can(button), "{button}");
        let button = app.ui.rt.find_all_by_role("button", button).remove(0);
        assert_eq!(button.visible[2], button.rect[2], "all of it is on screen");
    }
    app.ask("Add text");
    app.write("Idea");
    app.finish("Add");
    app.until_stored(FILE, "Idea");
}

// Edges.

#[test]
fn an_edge_is_drawn_from_side_to_side() {
    covers!("viewers-41");
    let mut app = three(Mode::Write);
    assert!(!app.ui.has("image", "Connect from the right"));
    let a = app.middle("a");
    app.ui.rt.pointer_move(a.0, a.1);
    app.ui.frame(0.0);
    assert!(
        app.ui.has("image", "Connect from the right"),
        "under the pointer"
    );

    let start = app.on("a", [0.5, 1.0]);
    let end = app.on("c", [0.5, 0.1]);
    app.ui.drag_at(start, end);
    app.until_saved("the edge", |c| c.edges.len() == 3);
    let edge = app.stored().edges.pop().unwrap();
    assert_eq!((&*edge.from_node, &*edge.to_node), ("a", "c"));
    assert_eq!(edge.from_side.as_deref(), Some("bottom"));
    assert_eq!(edge.to_side.as_deref(), Some("top"));
    assert_eq!(
        (edge.from_end, edge.to_end, edge.id.len()),
        (None, None, 16)
    );
    assert_eq!(app.stored_card("a").y, 0.0, "the card did not move");

    // The same again is no second edge, and one let go on nothing is none.
    app.ui.frame(0.6);
    app.ui.drag_at(start, end);
    let nowhere = app.middle("b");
    app.ui.drag_at(start, (nowhere.0, end.1));
    app.let_time_pass();
    assert_eq!(app.stored().edges.len(), 3);
}

#[test]
fn the_label_of_an_edge_is_edited() {
    covers!("viewers-41");
    let mut app = board(Mode::Write);
    app.ui.double_click("listitem", "about");
    app.ui.frame(0.5);
    assert!(app.has_dialog() && app.ui.says("Edge label"));
    let about =
        "A known prefixed name such as schema:author also links the two objects in the graph.";
    assert!(app.ui.says(about));
    app.rewrite("  schema:author ");
    app.ui.keys("enter");
    app.until_saved("the label", |c| {
        c.edges[0].label.as_deref() == Some("schema:author")
    });
    let look = |app: &App, label: &str| {
        let chip = app.ui.rt.find_all_by_role("listitem", label).remove(0);
        let elements = app.ui.rt.elements().into_iter();
        let mut words = elements.filter(|e| e.text.as_deref() == Some(label));
        (chip.help, words.next().unwrap().text_color)
    };
    // It is the name of a property now.
    app.ui.until_shown("listitem", "schema:author");
    let (help, typed) = look(&app, "schema:author");
    assert_eq!(help.as_deref(), Some("https://schema.org/author"));
    let (help, plain) = look(&app, "part of");
    assert!(help.is_none() && plain != typed);

    app.ui.frame(0.6);
    app.ask("Edit");
    app.rewrite("");
    app.finish("Save");
    app.until_saved("no label", |c| c.edges[0].label.is_none());
    assert!(!app.ui.says("schema:author") && app.stored_edge("e1").is_some());
    assert!(app.stored_edge("e1").unwrap().from_side.as_deref() == Some("right"));
}

#[test]
fn an_edge_is_found_by_its_line() {
    covers!("viewers-41");
    let mut app = three(Mode::Write);
    // Between the facing sides of the two cards, as the file names none.
    let (from, to) = (app.on("a", [1.0, 0.5]), app.on("b", [0.0, 0.5]));
    let on_line = ((from.0 + to.0) / 2.0, from.1);
    app.double_click_at(on_line);
    assert!(app.has_dialog());
    app.write("next");
    app.finish("Save");
    app.until_saved("the label", |c| c.edges[0].label.as_deref() == Some("next"));
    app.ui.frame(0.6);
    app.ui.click_at(on_line.0 - 30.0, on_line.1);
    assert!(app.is_picked("next"));
    app.ui.keys("delete");
    app.until_saved("the edge is gone", |c| {
        c.edges.len() == 1 && c.edges[0].id == "bc"
    });
    assert_eq!(app.stored().nodes.len(), 3);
}

// Saving.

#[test]
fn a_change_is_saved_soon_but_not_in_a_drag() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    let before = app.file(FILE);
    let (x, y) = app.middle("a");
    app.ui.rt.pointer_move(x, y);
    app.ui.rt.pointer_down(x, y);
    app.ui.rt.pointer_move(x + 40.0, y);
    app.ui.frame(0.0);
    app.let_time_pass();
    assert_eq!(app.file(FILE), before, "still dragging");
    app.ui.rt.pointer_up(x + 40.0, y);
    app.ui.frame(0.0);
    app.ui.frame(0.3);
    std::thread::sleep(Duration::from_millis(50));
    app.ui.frame(0.0);
    assert_eq!(app.file(FILE), before, "another change may follow");
    app.until_saved("the card moved", |c| c.nodes[0].x > 0.0);
    assert!(!app.ui.has("button", "Save") && !app.ui.shows("data-canvas-message"));
}

#[test]
fn a_canvas_changed_elsewhere_gets_our_change_too() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    let (x, y) = app.middle("a");
    app.ui.drag_at((x, y), (x, y + 60.0));
    // Somebody else saves before we do.
    app.write_theirs(|c| c.nodes[1].text = Some("theirs".into()));
    // The pause before a save is over.
    app.ui.frame(0.6);
    app.until_saved("both changes", |c| {
        c.nodes[0].y > 0.0 && c.nodes[1].text.as_deref() == Some("theirs")
    });
    app.ui.until_said("theirs");
    let (a, b) = (app.place("a"), app.place("b"));
    assert!(a[1] > b[1] + 1.5, "the card is where it was let go");
    app.let_time_pass();
    assert!(!app.ui.shows("data-canvas-message"));
}

#[test]
fn cards_added_during_a_sync_are_all_saved() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    let hold = app.ui.rt.state.hold_saves("a test");
    for text in ["one", "two"] {
        app.ask("Add text");
        app.write(text);
        app.finish("Add");
    }
    app.let_time_pass();
    assert_eq!(app.stored().nodes.len(), 3, "saves are held");
    // What the sync brings.
    app.write_theirs(|c| c.nodes[1].text = Some("theirs".into()));
    drop(hold);
    app.until_saved("the new cards", |c| c.nodes.len() == 5);
    let texts: Vec<_> = app.stored().nodes.into_iter().map(|n| n.text).collect();
    let wanted = ["a", "theirs", "c", "one", "two"].map(|t| Some(t.to_owned()));
    assert_eq!(texts, wanted);
    app.ui.until_said("theirs");
    assert!(app.ui.says("one") && app.ui.says("two"));
}

#[test]
fn a_text_replaced_by_ours_is_told() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("a");
    app.ask("Edit");
    app.rewrite("ours");
    app.write_theirs(|c| c.nodes[0].text = Some("theirs".into()));
    app.finish("Save");
    app.until_saved("our text", |c| c.nodes[0].text.as_deref() == Some("ours"));
    app.ui.until_said("Your text replaced this one: theirs");
}

#[test]
fn a_text_from_elsewhere_outlives_a_deletion() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("a");
    app.ui.keys("delete");
    app.write_theirs(|c| c.nodes[0].text = Some("theirs".into()));
    app.ui.frame(0.6);
    app.ui.until_said("so it stays: theirs");
    app.let_time_pass();
    assert_eq!(app.stored_card("a").text.as_deref(), Some("theirs"));
    assert!(app.stored_edge("ab").is_some() && app.ui.shows("data-card-a"));
}

#[test]
fn a_long_reason_stays_beside_its_buttons() {
    covers!("viewers-38");
    use std::os::unix::fs::PermissionsExt;
    let home = TestHome::new();
    let part = "a-folder-with-a-rather-long-name-137-".repeat(2);
    let folder = home.path().join(&part).join(&part).join(&part);
    let vault = home.vault_in(&folder, "notes");
    let object = vault.board().canvas;
    let mut app = start(home, vault, object, Mode::Write);
    let folder = app.vault.object(object);
    let allow = |mode| std::fs::set_permissions(&folder, PermissionsExt::from_mode(mode)).unwrap();
    allow(0o555);
    app.click_card("t1");
    app.ui.keys("right");
    // The pause before a save is over.
    app.ui.frame(0.6);
    app.ui.until_shown("button", "Try again");
    assert!(app.ui.says(&part), "the reason has the path");
    for width in [1100.0, 700.0, 400.0] {
        app.ui.resize(width, 760.0);
        app.ui.frame(1.0);
        let mut elements = app.ui.rt.elements().into_iter();
        let is_reason = |t: &String| t.starts_with("Not saved: ");
        let reason = elements.find(|e| e.text.as_ref().is_some_and(is_reason));
        let reason = reason.unwrap();
        let ([x, y, ..], [w, h]) = (reason.rect, reason.text_size.unwrap());
        let [mx, _, mw, _] = app.ui.look("data-canvas-message").rect;
        assert!(x + w <= mx + mw, "it ends in the bar at {width}");
        for key in ["data-canvas-again", "data-canvas-discard"] {
            let [bx, by, bw, bh] = app.ui.look(key).rect;
            let apart = x + w <= bx || bx + bw <= x || y + h <= by || by + bh <= y;
            assert!(apart, "{key} at {width}");
            assert!(bx + bw <= mx + mw, "{key} at {width}");
        }
    }
    allow(0o755);
}

#[test]
fn a_save_that_fails_keeps_the_change() {
    covers!("viewers-38");
    use std::os::unix::fs::PermissionsExt;
    let mut app = three(Mode::Write);
    let folder = app.vault.object(UUID);
    let allow = |mode| std::fs::set_permissions(&folder, PermissionsExt::from_mode(mode)).unwrap();
    let is_moved = |app: &App| app.place("a")[1] > app.place("b")[1] + 1.5;
    allow(0o555);
    app.drag_card("a", [0.0, 60.0]);
    app.ui.until_said("Not saved: ");
    assert!(is_moved(&app), "the board is as the person left it");
    // Nobody leaves it by accident.
    let ann = "ca000137-0000-4000-8000-000000000003";
    let go = |s: &mut Shell, tx: &mut Tx| s.open(Target::object(ann), How::Push, tx);
    app.ui.rt.update(go);
    app.ui.until_said("Not everything is saved");
    assert_eq!(app.ui.shell().target().uuid(), Some(UUID));
    allow(0o755);
    app.ui.until_shown("button", "Try again");
    app.ui.click("button", "Try again");
    app.until_saved("the card moved", |c| c.nodes[0].y == 60.0);
    app.let_time_pass();
    assert!(!app.ui.shows("data-canvas-message"));

    // The person can also give it up.
    let before = app.file(FILE);
    app.click_card("c");
    allow(0o555);
    app.ui.keys("delete");
    app.ui.frame(0.6);
    app.ui.until_shown("button", "Discard");
    assert!(!app.ui.shows("data-card-c"));
    allow(0o755);
    app.ui.click("button", "Discard");
    assert!(app.ui.shows("data-card-c") && !app.ui.shows("data-canvas-message"));
    app.let_time_pass();
    assert_eq!(app.file(FILE), before);
    app.ui.rt.update(go);
    app.ui
        .until("the note is open", |s| s.target().uuid() == Some(ann));
}

#[test]
fn an_outside_change_waits_for_the_person() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("b");
    let mut theirs = app.stored();
    theirs.nodes[0].text = Some("theirs".into());
    std::fs::write(app.path(FILE), serde_json::to_string(&theirs).unwrap()).unwrap();
    app.ui.until_said("theirs");
    assert!(app.is_picked("Text: b"), "the selection stays");

    // Not while a dialog is open.
    app.ask("Edit");
    theirs.nodes[0].text = Some("later".into());
    std::fs::write(app.path(FILE), serde_json::to_string(&theirs).unwrap()).unwrap();
    app.let_time_pass();
    assert!(!app.ui.says("later"));
    app.finish("Cancel");
    app.ui.until_said("later");
}

#[test]
fn leaving_the_canvas_saves_at_once() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("a");
    app.ui.keys("right");
    let ann = "ca000137-0000-4000-8000-000000000003";
    app.ui
        .rt
        .update(|s: &mut Shell, tx| s.open(Target::object(ann), How::Push, tx));
    app.ui
        .until("the note is open", |s| s.target().uuid() == Some(ann));
    assert_eq!(app.stored_card("a").x, 5.0);
    // And it is there when the canvas is opened again.
    app.open_object(UUID);
    let [ax, _, w, _] = app.place("a");
    assert!(close_to(app.place("b")[0] - ax, 395.0 * w / 200.0));
}

#[test]
fn closing_the_window_saves_the_canvas() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("a");
    app.ui.keys("right");
    app.close_window();
    // It is there when the window is gone, not some time after.
    assert_eq!(app.stored_card("a").x, 5.0);
}

#[test]
fn a_change_is_told_to_the_others() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    assert!(!app.told_of_a_write());
    app.drag_card("a", [0.0, 60.0]);
    app.until_saved("the card moved", |c| c.nodes[0].y == 60.0);
    app.let_time_pass();
    assert!(app.told_of_a_write());
}

#[test]
fn a_change_without_a_place_stops_leaving_once() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("a");
    app.ui.keys("right");
    app.write_theirs(|c| {
        c.nodes.remove(0);
        c.edges.remove(0);
    });
    let ann = "ca000137-0000-4000-8000-000000000003";
    let go = |s: &mut Shell, tx: &mut Tx| s.open(Target::object(ann), How::Push, tx);
    app.ui.rt.update(go);
    app.ui.until_said("A card you changed was deleted: a");
    assert_eq!(app.ui.shell().target().uuid(), Some(UUID));
    app.ui.rt.update(go);
    app.ui
        .until("the note is open", |s| s.target().uuid() == Some(ann));
    assert_eq!(app.stored().nodes.len(), 2);
}

#[test]
fn what_nobody_waits_for_any_more_is_told_at_once() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("a");
    app.ui.keys("right");
    app.write_theirs(|c| {
        c.nodes.remove(0);
        c.edges.remove(0);
    });
    app.ask_once();
    app.ui.until_said("A card you changed was deleted: a");
    // It does not stop who leaves later.
    let ann = "ca000137-0000-4000-8000-000000000003";
    app.leave_for(ann);
    app.ui
        .until("the note is open", |s| s.target().uuid() == Some(ann));
}

#[test]
fn leaving_tries_again_after_a_save_that_failed() {
    covers!("viewers-38");
    use std::os::unix::fs::PermissionsExt;
    let mut app = three(Mode::Write);
    let folder = app.vault.object(UUID);
    let allow = |mode| std::fs::set_permissions(&folder, PermissionsExt::from_mode(mode)).unwrap();
    allow(0o555);
    app.click_card("a");
    app.ui.keys("right");
    app.ask_once();
    app.ui.until_said("Not saved: ");
    app.let_time_pass();
    allow(0o755);
    let ann = "ca000137-0000-4000-8000-000000000003";
    app.leave_for(ann);
    app.ui
        .until("the note is open", |s| s.target().uuid() == Some(ann));
    assert_eq!(app.stored_card("a").x, 5.0);
}

// A dialog that somebody else closes.

#[test]
fn what_is_typed_outlives_its_dialog() {
    covers!("viewers-39", "viewers-40");
    let mut app = three(Mode::Write);
    app.ask("Add text");
    app.write("Idea");
    close_dialogs(&mut app);
    app.until_saved("the new card", |c| c.nodes.len() == 4);
    assert_eq!(app.stored().nodes[3].text.as_deref(), Some("Idea"));
    app.click_card("a");
    app.ask("Edit");
    app.rewrite("More");
    close_dialogs(&mut app);
    app.until_saved("the text", |c| c.nodes[0].text.as_deref() == Some("More"));
    // Nothing is made of nothing.
    app.ask("Add text");
    close_dialogs(&mut app);
    app.let_time_pass();
    assert_eq!(app.stored().nodes.len(), 4);
    // What is no address is at least shown again.
    app.ask("Add link");
    app.write("two words");
    close_dialogs(&mut app);
    app.ui.until_said("two words");
}

#[test]
fn closing_the_window_saves_an_open_dialog() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.click_card("a");
    app.ask("Edit");
    app.rewrite("More");
    app.close_window();
    assert_eq!(app.stored_card("a").text.as_deref(), Some("More"));
}

#[test]
fn the_window_does_not_close_over_a_refused_address() {
    covers!("viewers-40");
    let mut app = three(Mode::Write);
    app.ask("Add link");
    app.write("two words");
    assert!(!app.ui.close());
    app.ui.until_said("Quit without saving?");
    assert!(app.ui.says("\"two words\" is still in the open dialog."));
    app.answer(false);
    assert!(app.has_dialog());
    app.ui.click_key("data-canvas-field");
    app.rewrite("example.org");
    app.close_window();
    let card = app.stored().nodes.pop().unwrap();
    assert_eq!(card.url.as_deref(), Some("https://example.org"));
}

#[test]
fn a_save_in_between_leaves_the_dialog_to_the_person() {
    covers!("viewers-38");
    let mut app = three(Mode::Write);
    app.ask("Add text");
    app.write("Id");
    save_everything(&mut app);
    app.until_saved("what is typed so far", |c| c.nodes.len() == 4);
    assert!(app.has_dialog());
    app.write("ea");
    app.finish("Add");
    app.until_saved("the whole text", |c| {
        c.nodes[3].text.as_deref() == Some("Idea")
    });
    assert_eq!(app.stored().nodes.len(), 4, "one card, not two");

    // Cancel takes back what was saved meanwhile.
    app.click_card("b");
    app.ask("Edit");
    app.rewrite("never");
    save_everything(&mut app);
    app.until_saved("the text", |c| c.nodes[1].text.as_deref() == Some("never"));
    app.finish("Cancel");
    app.until_saved("the old text", |c| c.nodes[1].text.as_deref() == Some("b"));
    app.ask("Add text");
    app.write("never");
    save_everything(&mut app);
    app.until_saved("a card", |c| c.nodes.len() == 5);
    app.finish("Cancel");
    app.until_saved("no card", |c| c.nodes.len() == 4);
}

#[test]
fn what_the_app_does_not_know_is_kept() {
    covers!("viewers-44");
    let text = r##"{
"nodes": [
{"id":"g","type":"group","x":-50.5,"y":-50,"width":600,"height":300,"color":"#8b5cf6","label":"Mine","background":"bg.png","backgroundStyle":"cover","own":{"a":[1,2]}},
{"id":"a","type":"text","x":0,"y":0,"width":200,"height":100,"text":"a","color":"3","own":137},
{"id":"b","type":"file","x":300,"y":0,"width":200,"height":100,"file":"Notes/Ann.md","subpath":"#Plan"}
],
"edges": [
{"id":"ab","fromNode":"a","fromEnd":"arrow","toNode":"b","toEnd":"none","color":"5","own":"x"}
],
"own": {"zoom": 2}
}"##;
    let mut app = mine(text, Mode::Write);
    let mut wanted = app.stored();
    app.drag_card("a", [10.0, 90.0]);
    app.until_saved("the card moved", |c| c.nodes[1].x == 10.0);
    (wanted.nodes[1].x, wanted.nodes[1].y) = (10.0, 90.0);
    assert_eq!(app.stored(), wanted);
    assert!(wanted.extra.contains_key("own") && wanted.nodes[0].extra.contains_key("own"));

    // Nothing here makes a group or changes a colour.
    let inside = app.ui.look("data-canvas-toolbar").rect;
    let elements = app
        .ui
        .rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "button");
    let tools = elements.filter(|e| e.rect[1] >= inside[1] && e.rect[1] < inside[1] + inside[3]);
    let names: Vec<_> = tools.filter_map(|e| e.accessible_name).collect();
    let known = [
        "Add text",
        "Add object",
        "Add link",
        "Edit",
        "Delete",
        "Zoom in",
        "Zoom out",
        "Fit view",
    ];
    assert_eq!(names, known);
}

#[test]
fn a_new_canvas_is_named_and_filled() {
    covers!("viewers-45");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = Ui::open(&home, &vault, &[&PLUGIN]);
    let object = new_object(&mut ui, ObjectType::Canvas, "Untitled canvas");
    // Its title is being edited, with an empty board under it.
    ui.rt.ime(Ime::Commit("Trip".into()));
    ui.keys("enter");
    ui.until_shown("list", "Board");
    ui.until_said("An empty canvas.");
    let meta = vault.object(&object).join("meta.ttl");
    ui.until("the title is saved", |_| {
        let meta = std::fs::read_to_string(&meta).unwrap();
        meta.contains("\"Trip\"") && !meta.contains("Untitled")
    });
    let mut app = App {
        ui,
        object,
        vault,
        home,
    };
    app.set_mode(Mode::Write);
    app.ask("Add text");
    app.write("Pack");
    app.finish("Add");
    app.until_saved("the card", |c| c.nodes.len() == 1);
    assert!(!app.ui.says("An empty canvas."));
}

// Fingers and phone-sized windows.

/// The place on the board that is drawn at this one, seen from card `a`.
fn from_a(app: &App, (x, y): (f32, f32)) -> [f32; 2] {
    let [ax, ay, ..] = app.place("a");
    [(x - ax) / app.zoom(), (y - ay) / app.zoom()]
}

/// [`three`] from farther away, so that all of it stays on screen in a pinch.
fn far(mode: Mode) -> App {
    let mut app = three(mode);
    for _ in 0..3 {
        app.ui.click("button", "Zoom out");
    }
    app.ui.frame(0.6);
    app
}

/// Empty board between the cards of [`three`].
fn nowhere(app: &App) -> (f32, f32) {
    (app.middle("b").0, app.middle("c").1)
}

#[test]
fn a_finger_moves_the_board() {
    let mut app = three(Mode::Read);
    for mode in [Mode::Read, Mode::Write] {
        app.set_mode(mode);
        app.with_fingers();
        let before = app.file(FILE);
        let (from, a) = (nowhere(&app), app.place("a"));
        app.ui.swipe(from, (from.0 - 60.0, from.1 - 90.0));
        let moved = app.place("a");
        assert!(all_close(moved, [a[0] - 60.0, a[1] - 90.0, a[2], a[3]]));
        app.let_time_pass();
        assert_eq!(app.file(FILE), before);
        app.ui.click("button", "Fit view");
    }
}

#[test]
fn a_finger_moves_a_card_but_not_while_reading() {
    let mut app = three(Mode::Write);
    app.with_fingers();
    let (from, zoom) = (app.middle("a"), app.zoom());
    app.ui.swipe(from, (from.0, from.1 + 100.0 * zoom));
    app.until_saved("the move", |c| c.nodes[0].y != 0.0);
    let card = app.stored_card("a");
    assert!((card.y - 100.0).abs() <= 1.0 && card.x == 0.0, "{card:?}");

    app.set_mode(Mode::Read);
    let (from, before) = (app.middle("a"), app.file(FILE));
    app.ui.swipe(from, (from.0 + 50.0, from.1));
    app.let_time_pass();
    assert!(
        close_to(app.middle("a").0, from.0 + 50.0),
        "the board moves"
    );
    assert_eq!(app.file(FILE), before);
}

#[test]
fn taps_select_and_edit() {
    let mut app = three(Mode::Write);
    app.with_fingers();
    app.ui.tap_at(app.middle("a"));
    assert!(app.is_picked("Text: a") && app.can("Delete"));
    app.ui.frame(0.6);
    app.ui.tap_at(nowhere(&app));
    assert!(!app.is_picked("Text: a"));
    app.ui.frame(0.6);

    // The second tap is never at the same place.
    let (x, y) = app.middle("b");
    app.ui.tap_at((x, y));
    app.ui.tap_at((x + 7.0, y + 6.0));
    app.ui.frame(0.5);
    assert!(app.has_dialog());
}

#[test]
fn a_tap_on_a_title_opens_the_object() {
    let mut app = board(Mode::Read);
    app.with_fingers();
    let title = app.ui.rt.elements().into_iter();
    let mut title = title.filter(|e| e.role == "link" && e.key.as_deref() == Some("title"));
    let [x, y, w, h] = title.next().expect("a card of an object").rect;
    let canvas = app.object.clone();
    app.ui.tap_at((x + w / 2.0, y + h / 2.0));
    app.ui.until("the object is open", |s| {
        s.target().uuid().is_some_and(|u| u != canvas)
    });
}

#[test]
fn two_fingers_zoom_and_move_the_board() {
    let mut app = far(Mode::Read);
    app.with_fingers();
    let (x, y) = nowhere(&app);
    let (left, right) = ((x - 50.0, y), (x + 50.0, y));
    let (held, zoom) = (from_a(&app, (x, y)), app.zoom());
    app.ui.finger(1, TouchPhase::Started, left);
    app.ui.finger(2, TouchPhase::Started, right);
    // Apart, and both of them down.
    let (to_left, to_right) = ((x - 100.0, y + 40.0), (x + 100.0, y + 40.0));
    app.ui
        .move_fingers(&[(1, left, to_left), (2, right, to_right)]);
    app.ui.finger(1, TouchPhase::Ended, to_left);
    app.ui.finger(2, TouchPhase::Ended, to_right);
    let by = app.zoom() / zoom;
    assert!((1.5..=2.1).contains(&by), "zoomed by {by}");
    // What was between the fingers still is, but for where they began.
    let now = from_a(&app, (x, y + 40.0));
    let off = (now[0] - held[0]).hypot(now[1] - held[1]) * app.zoom();
    assert!(off < 20.0, "{off} points away");
}

#[test]
fn a_second_finger_goes_on_where_the_board_is() {
    let mut app = far(Mode::Read);
    for mode in [Mode::Read, Mode::Write] {
        app.set_mode(mode);
        app.with_fingers();
        let from = nowhere(&app);
        let to = (from.0 - 80.0, from.1 - 60.0);
        let zoom = app.zoom();
        app.ui.finger(1, TouchPhase::Started, from);
        app.ui.move_fingers(&[(1, from, to)]);
        let moved = app.place("a");
        let second = (to.0 + 80.0, to.1);
        app.ui.finger(2, TouchPhase::Started, second);
        assert!(all_close(app.place("a"), moved), "the board jumped");
        let apart = (second.0 + 80.0, second.1);
        app.ui.move_fingers(&[(1, to, to), (2, second, apart)]);
        app.ui.finger(2, TouchPhase::Ended, apart);
        app.ui.finger(1, TouchPhase::Ended, to);
        assert!(app.zoom() > zoom * 1.3);
        app.ui.click("button", "Fit view");
        for _ in 0..3 {
            app.ui.click("button", "Zoom out");
        }
    }
}

#[test]
fn a_pinch_on_a_card_leaves_it_alone() {
    let mut app = far(Mode::Write);
    app.click_card("b");
    app.with_fingers();
    let (before, zoom) = (app.file(FILE), app.zoom());
    let (x, y) = app.middle("a");
    // The first finger even drags the card a little.
    let (one, dragged) = ((x - 20.0, y), (x - 20.0, y + 15.0));
    app.ui.finger(1, TouchPhase::Started, one);
    app.ui.move_fingers(&[(1, one, dragged)]);
    let (two, apart) = ((x + 20.0, y), (x + 120.0, y));
    app.ui.finger(2, TouchPhase::Started, two);
    app.ui
        .move_fingers(&[(1, dragged, dragged), (2, two, apart)]);
    app.ui.finger(1, TouchPhase::Ended, dragged);
    app.ui.finger(2, TouchPhase::Ended, apart);
    assert!(app.zoom() > zoom * 1.3);
    assert!(!app.is_picked("Text: a") && app.is_picked("Text: b"));
    app.let_time_pass();
    assert_eq!(app.file(FILE), before);
}

#[test]
fn a_finger_catches_handles_and_corners_from_beside_them() {
    let mut app = three(Mode::Write);
    app.with_fingers();
    app.ui.tap_at(app.middle("a"));
    app.ui.frame(0.6);
    // Farther away than a mouse may be.
    let (x, y) = app.on("a", [1.0, 0.5]);
    let to = app.middle("c");
    app.ui.swipe((x + 15.0, y), to);
    app.until_saved("the edge", |c| c.edges.len() == 3);
    let edge = app.stored().edges.pop().unwrap();
    assert_eq!((&*edge.from_node, &*edge.to_node), ("a", "c"));
    assert_eq!(edge.from_side.as_deref(), Some("right"));

    app.ui.frame(0.6);
    let ((x, y), zoom) = (app.on("a", [1.0, 1.0]), app.zoom());
    let corner = (x + 12.0, y + 12.0);
    let pulled = (corner.0 + 50.0 * zoom, corner.1 + 40.0 * zoom);
    app.ui.swipe(corner, pulled);
    app.until_saved("the size", |c| c.nodes[0].width != 200.0);
    let card = app.stored_card("a");
    let sized = (card.width - 250.0).abs() <= 1.0 && (card.height - 140.0).abs() <= 1.0;
    assert!(sized, "{card:?}");
}

#[test]
fn the_middle_of_a_small_card_moves_it() {
    let mut app = three(Mode::Write);
    for _ in 0..6 {
        app.ui.click("button", "Zoom out");
    }
    app.with_fingers();
    app.ui.frame(0.6);
    assert!(app.place("a")[3] < 44.0, "smaller than a finger");
    app.ui.tap_at(app.middle("a"));
    app.ui.frame(0.6);
    let (x, y) = app.middle("a");
    app.ui.swipe((x, y), (x, y + 30.0));
    app.until_saved("the move", |c| c.nodes[0].y != 0.0);
    let card = app.stored_card("a");
    assert_eq!((card.width, card.height), (200.0, 100.0));
    assert_eq!(app.stored().edges.len(), 2);
}

const TOOLS: [&str; 8] = [
    "Add text",
    "Add object",
    "Add link",
    "Edit",
    "Delete",
    "Zoom in",
    "Zoom out",
    "Fit view",
];

impl App {
    /// All of these buttons are on screen, and large enough for a finger.
    fn reaches(&self, buttons: &[&str], [width, height]: [f32; 2], least: f32) {
        for name in buttons {
            let mut found = self.ui.rt.find_all_by_role("button", name);
            let button = found.pop().unwrap_or_else(|| panic!("no {name}"));
            let [x, y, w, h] = button.rect;
            let inside = x >= 0.0 && y >= 0.0 && x + w <= width && y + h <= height;
            assert!(
                inside && button.visible == button.rect,
                "{name}: {button:?}"
            );
            assert!(w >= least && h >= least, "{name} is {w} by {h}");
        }
    }
}

#[test]
fn a_phone_sized_window_has_everything() {
    const PHONE: [f32; 2] = [360.0, 640.0];
    let mut app = three(Mode::Write);
    app.ui.resize(PHONE[0], PHONE[1]);
    app.ui.frame(0.5);
    app.reaches(&TOOLS, PHONE, 36.0);
    let [x, _, w, h] = app.ui.look(BOARD).rect;
    assert!(
        x == 0.0 && w == PHONE[0] && h > PHONE[1] / 2.0,
        "{w} by {h}"
    );

    app.ui.tap("button", "Add text");
    app.ui.frame(0.5);
    app.write("Idea");
    app.reaches(&["Cancel", "Add"], PHONE, 0.0);
    app.ui.tap("button", "Add");
    app.ui.frame(0.5);
    assert!(!app.has_dialog() && app.is_picked("Text: Idea"));
    app.until_stored(FILE, "Idea");
    // By now it was touched.
    app.reaches(&TOOLS, PHONE, 40.0);
}

#[test]
fn every_dialog_is_reached_in_a_low_window() {
    const LOW: [f32; 2] = [360.0, 300.0];
    let mut app = three(Mode::Write);
    app.ui.resize(360.0, 640.0);
    app.ui.frame(0.5);
    app.ui.tap("button", "Fit view");
    app.ui.frame(0.6);
    // For the two that change what is there, a double tap opens the dialog.
    let text = app.middle("a");
    let other = app.middle("b");
    let edge = ((text.0 + other.0) / 2.0, text.1);
    for at in [text, edge] {
        app.ui.tap_at(at);
        app.ui.tap_at(at);
        app.ui.frame(0.5);
        assert!(app.has_dialog(), "{at:?}");
        app.ui.resize(LOW[0], LOW[1]);
        app.ui.frame(0.5);
        app.reaches(&["Cancel", "Save"], LOW, 0.0);
        app.ui.tap("button", "Cancel");
        app.ui.frame(0.5);
        app.ui.resize(360.0, 640.0);
        app.ui.frame(0.6);
    }
    let dialogs: [(&str, &[&str]); 3] = [
        ("Add text", &["Cancel", "Add"]),
        ("Add object", &["Cancel"]),
        ("Add link", &["Cancel", "Add"]),
    ];
    for (tool, buttons) in dialogs {
        app.ui.tap("button", tool);
        app.ui.frame(0.5);
        assert!(app.has_dialog(), "{tool}");
        // A keyboard on screen leaves as much.
        app.ui.resize(LOW[0], LOW[1]);
        app.ui.frame(0.5);
        app.reaches(buttons, LOW, 0.0);
        app.ui.tap("button", "Cancel");
        app.ui.frame(0.5);
        assert!(!app.has_dialog(), "{tool}");
        app.ui.resize(360.0, 640.0);
        app.ui.frame(0.5);
    }
}

#[test]
fn tools_and_dialogs_are_large_enough_for_fingers() {
    let mut app = three(Mode::Write);
    app.ui.phone();
    app.ui.tap("button", "Fit view");
    app.ui.frame(0.6);
    app.ui.fits_fingers("the canvas");
    for tool in ["Add text", "Add object", "Add link"] {
        app.ui.tap("button", tool);
        app.ui.frame(0.5);
        assert!(app.has_dialog(), "{tool}");
        app.ui.fits_fingers(tool);
        app.ui.tap("button", "Cancel");
        app.ui.frame(0.5);
    }
    // The button does what a double tap does.
    app.ui.tap_at(app.middle("a"));
    app.ui.frame(0.6);
    app.ui.tap("button", "Edit");
    app.ui.frame(0.5);
    assert!(app.has_dialog());
    app.ui.fits_fingers("the text of a card");
}
