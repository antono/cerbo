//! Parts of Rune the features count on, tried with the real root state. What
//! came out is in `parity/rune.md` of the change
//! `port-desktop-features-to-cerbruno`, section "Tried"; a new version of Rune
//! must still pass.

use cerbruno_shell::{Plugin, Shell, Viewer};
use cerbruno_testkit::{TestHome, Ui};
use rune::{
    Cx, Drag, DragPayload, El, Key, LineWidgetHeight, Phase, TextEdit, TextStyle, col, el,
    text_input,
};
use rune_kit::headless::tree::{DEFAULT_TREE_DROP_EDGE_FRACTION, resolve_tree_drop};
use rune_kit::{
    EditableGrid, GraphNode, GridColumn, GridEditState, KitCx, Markdown, NodeGraph,
    NodeGraphChange, NodeGraphState, PopupItem, PopupList, PortSide, PortSpec, Tree, TreeModel,
};

type Draw = fn(&Shell, &mut Cx<Shell>, &mut Vec<El>) -> El;

struct Tried {
    draw: Draw,
    edit: TextEdit,
    graph: NodeGraphState,
    grid: GridEditState,
    cells: Vec<[String; 2]>,
    rows: TreeModel<&'static str>,
    log: Vec<String>,
}

impl Default for Tried {
    fn default() -> Tried {
        Tried {
            draw: |_, _, _| el(),
            edit: TextEdit::default(),
            graph: NodeGraphState::new(),
            grid: GridEditState::new().key("tried-grid"),
            cells: Vec::new(),
            rows: TreeModel::new().key("tried-tree"),
            log: Vec::new(),
        }
    }
}

static PLUGIN: Plugin = Plugin {
    name: "tried",
    init: |s| s.insert(Tried::default()),
    viewers: &[Viewer {
        id: "tried",
        fits: |_, _| Some(200),
        view: |s, cx, layer| (s.get::<Tried>().draw)(s, cx, layer),
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

fn start(home: &TestHome, fill: impl FnOnce(&mut Tried)) -> Ui {
    let vault = home.vault("notes");
    let mut ui = Ui::open(home, &vault, &[&PLUGIN]);
    fill(ui.rt.state.get_mut());
    ui.rt.update(|_, _| {});
    ui.frame(0.0);
    ui.frame(0.0);
    ui
}

fn tried(ui: &Ui) -> &Tried {
    ui.shell().get()
}

fn note(s: &mut Shell, what: impl Into<String>) {
    s.get_mut::<Tried>().log.push(what.into());
}

fn rect(ui: &Ui, key: &str) -> [f32; 4] {
    let mut all = ui.rt.elements().into_iter();
    let found = all.find(|e| e.key.as_deref() == Some(key) && !e.exiting);
    found.unwrap_or_else(|| panic!("no {key}")).rect
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

const STYLE: TextStyle = TextStyle::new(15.0, 400.0).lh(24.0);

fn field(edit: &TextEdit) -> El {
    text_input(edit, STYLE)
        .key("tried-field")
        .w(400.0)
        .return_inserts_newline(true)
        .on_edit(|s: &mut Shell| &mut s.get_mut::<Tried>().edit)
}

/// A table of three lines between two paragraphs. While the caret is outside,
/// the table is drawn instead of its lines.
const TABLE: &str = "before\n| a |\n|---|\n| b |\nafter";
const LINES: std::ops::Range<usize> = 7..24;

fn block(s: &Shell, _: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let edit = &s.get::<Tried>().edit;
    let (from, to) = edit.range();
    let inside = from <= LINES.end && to >= LINES.start;
    let field = field(edit);
    if inside {
        field
    } else {
        let table = el().key("tried-table").w_full().h(100.0);
        // The line break before the block goes too, or an empty line stays.
        field
            .conceal(std::iter::once(LINES.start - 1..LINES.end))
            .line_widgets([(0, LineWidgetHeight::Auto, table)])
    }
}

/// The same, and Down on the line before opens the block instead of jumping
/// over it.
fn block_with_keys(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    block(s, cx, layer).on_input_key(|s: &mut Shell, ev, _| {
        let edit = &mut s.get_mut::<Tried>().edit;
        let enter = ev.key == Key::Down && edit.range().0 < LINES.start;
        if enter {
            edit.set_caret(LINES.start);
        }
        enter
    })
}

fn block_ui(home: &TestHome) -> Ui {
    let mut ui = start(home, |t| {
        t.draw = block;
        t.edit = TextEdit::new(TABLE);
        t.edit.set_caret(0);
    });
    ui.rt.update(|_, tx| tx.focus("tried-field", true));
    ui.frame(0.0);
    ui
}

#[test]
fn a_block_of_several_lines_can_be_drawn_instead_of_its_text() {
    let home = TestHome::new();
    let ui = block_ui(&home);
    let before = ui.rt.text_line("tried-field", 0).unwrap();
    let after = ui.rt.text_line("tried-field", LINES.end + 1).unwrap();
    let table = rect(&ui, "tried-table");
    assert_eq!(before.next, Some(LINES.end + 1), "no line of it is left");
    assert_eq!(table[1], before.rect[1] + before.rect[3]);
    assert_eq!(after.rect[1], table[1] + table[3]);
}

#[test]
fn the_caret_jumps_over_a_drawn_block() {
    let home = TestHome::new();
    let mut ui = block_ui(&home);
    ui.keys("down");
    let caret = tried(&ui).edit.range().0;
    assert!(caret > LINES.end, "at {caret}");
    assert!(ui.shows("tried-table"), "so it never opens by itself");
    ui.keys("up");
    assert!(tried(&ui).edit.range().0 < LINES.start);
}

#[test]
fn a_block_opens_when_the_caret_is_put_into_it() {
    let home = TestHome::new();
    let mut ui = block_ui(&home);
    let x = rect(&ui, "tried-field")[0];
    ui.rt
        .update(|s, _| s.get_mut::<Tried>().edit.set_caret(LINES.start + 2));
    ui.frame(0.0);
    assert!(!ui.shows("tried-table"));
    let first = ui.rt.text_line("tried-field", LINES.start).unwrap();
    assert_eq!(first.start, LINES.start, "its text is back");
    assert_eq!(first.rect[0], x);
    ui.keys("up");
    ui.frame(0.0);
    assert!(ui.shows("tried-table"), "it closes behind the caret");
}

#[test]
fn a_key_can_open_a_block_instead_of_jumping_over_it() {
    let home = TestHome::new();
    let mut ui = block_ui(&home);
    ui.rt
        .update(|s, _| s.get_mut::<Tried>().draw = block_with_keys);
    ui.frame(0.0);
    ui.keys("down");
    ui.frame(0.0);
    assert_eq!(tried(&ui).edit.range(), (LINES.start, LINES.start));
    assert!(!ui.shows("tried-table"));
    ui.keys("down");
    assert_eq!(
        tried(&ui).edit.range().0,
        LINES.start + 6,
        "its second line"
    );
}

/// A card with a handle at its lower right corner, and ports on every side: one
/// to start an edge from, over one to end it at.
fn card(id: &str, x: f32) -> GraphNode {
    let sides = [
        ("left", PortSide::Left),
        ("right", PortSide::Right),
        ("top", PortSide::Top),
        ("bottom", PortSide::Bottom),
    ];
    let ports = sides.into_iter().flat_map(|(name, side)| {
        let end = PortSpec::input(format!("to-{name}"), "")
            .side(side)
            .offset(0.5);
        let start = PortSpec::output(name, "").side(side).offset(0.5);
        [end, start]
    });
    GraphNode::new(id, id, [x, -60.0])
        .size(160.0, 120.0)
        .ports(ports)
}

fn board(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let tried = s.get::<Tried>();
    let graph = NodeGraph::new(|s: &mut Shell| &mut s.get_mut::<Tried>().graph)
        .key("tried-board")
        .node_view(|node, _, _| {
            let id = node.id.clone();
            let grip = el()
                .key(format!("tried-grip-{id}"))
                .size(12.0, 12.0)
                .on_drag(move |s: &mut Shell, d: &mut Drag, _| {
                    let graph = &mut s.get_mut::<Tried>().graph;
                    let scale = graph.scale();
                    let node = graph.node_mut(&id).expect("it is drawn");
                    if d.phase == Phase::Down {
                        d.data_xy = node.size;
                    }
                    let [w, h] = d.data_xy;
                    node.size = [w + d.dx / scale, h + d.dy / scale];
                    if d.phase == Phase::Up {
                        note(s, "resized");
                    }
                });
            col()
                .w_full()
                .h_full()
                .items_end()
                .child(el().grow(1.0))
                .child(grip)
        })
        .on_change(|s, change, _| match change {
            NodeGraphChange::Connect { edge } => {
                let (from, to) = (edge.from, edge.to);
                note(
                    s,
                    format!("{}.{} {}.{}", from.node, from.port, to.node, to.port),
                );
            }
            NodeGraphChange::MoveNodes { .. } => note(s, "moved"),
            _ => {}
        });
    col()
        .size(700.0, 500.0)
        .child(graph.build(&tried.graph, [700.0, 500.0], &k))
}

fn board_ui(home: &TestHome) -> Ui {
    start(home, |t| {
        t.draw = board;
        t.graph.set_allow_cycles(true);
        t.graph.add_node(card("one", -240.0));
        t.graph.add_node(card("two", 80.0));
    })
}

/// Where a point of the board is in the window.
fn on_board(ui: &Ui, world: [f32; 2]) -> (f32, f32) {
    let [x, y, ..] = rect(ui, "tried-board");
    let [dx, dy] = tried(ui).graph.world_to_screen(world);
    (x + dx, y + dy)
}

#[test]
fn a_card_is_resized_by_a_handle_of_ours() {
    let home = TestHome::new();
    let mut ui = board_ui(&home);
    ui.rt.update(|s, tx| {
        let camera = s.get_mut::<Tried>().graph.camera_mut();
        camera.zoom_at(0.5, [350.0, 250.0], tx);
    });
    ui.frame(0.0);
    let scale = tried(&ui).graph.scale();
    let (x, y) = middle(rect(&ui, "tried-grip-one"));
    ui.drag_at((x, y), (x + 40.0, y + 20.0));
    let tried = tried(&ui);
    let node = tried.graph.node(&"one".into()).unwrap();
    assert_eq!(node.size, [160.0 + 40.0 / scale, 120.0 + 20.0 / scale]);
    assert_eq!(node.position, [-240.0, -60.0], "the card stays");
    assert_eq!(tried.log, ["resized"]);
}

#[test]
fn edges_join_any_two_sides_and_keep_their_direction() {
    let home = TestHome::new();
    let mut ui = board_ui(&home);
    // From the right of "two" up to the top of "one", and back again.
    let (right_of_two, top_of_one) = ([240.0, 0.0], [-160.0, -60.0]);
    let (from, to) = (on_board(&ui, right_of_two), on_board(&ui, top_of_one));
    ui.drag_at(from, to);
    assert_eq!(tried(&ui).log, ["two.right one.to-top"]);
    ui.drag_at(to, from);
    assert_eq!(
        tried(&ui).log,
        ["two.right one.to-top", "one.top two.to-right"]
    );
}

fn grid(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let grid = EditableGrid::new(
        |s: &Shell| &s.get::<Tried>().grid,
        |s: &mut Shell| &mut s.get_mut::<Tried>().grid,
        |s: &Shell| s.get::<Tried>().cells.len(),
        |_, row| row.to_string().into(),
    )
    .name("Cells")
    .columns([
        GridColumn::new("0", "Name").width(150.0),
        GridColumn::new("1", "Size").width(150.0),
    ])
    .cell_text(|s, row, column| s.get::<Tried>().cells[row][usize::from(column == "1")].clone())
    .on_commit_batch(|s, edits, kind, _| {
        note(s, format!("{kind:?}"));
        for edit in edits {
            s.get_mut::<Tried>().cells[edit.coord.row][edit.coord.col] = edit.value;
        }
    });
    grid.build(s, &k).size(400.0, 300.0)
}

#[test]
fn a_grid_edits_and_pastes_cells_of_a_feature() {
    let home = TestHome::new();
    let mut ui = start(&home, |t| {
        t.draw = grid;
        let cells = [["a", "1"], ["b", "2"], ["c", "3"]];
        t.cells = cells.map(|row| row.map(str::to_owned)).into();
    });
    ui.click("gridcell", "b");
    ui.keys("enter");
    ui.keys("ctrl+a");
    ui.rt.ime(rune::Ime::Commit("new".into()));
    ui.keys("enter");
    ui.frame(0.0);
    assert_eq!(tried(&ui).cells[1][0], "new");
    ui.clipboard().set_text("x\t10\ny\t20");
    ui.click("gridcell", "a");
    ui.keys("ctrl+v");
    ui.frame(0.0);
    let tried = tried(&ui);
    assert_eq!(tried.cells[0], ["x", "10"]);
    assert_eq!(tried.cells[1], ["y", "20"]);
    assert_eq!(tried.log, ["Edit", "Paste"], "one call for all cells");
}

struct Dragged(String);

fn tree(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let tree = Tree::new(
        |s: &Shell| &s.get::<Tried>().rows,
        |s: &mut Shell| &mut s.get_mut::<Tried>().rows,
        |name: &&'static str| *name,
    )
    .name("Rows")
    .on_drag_payload(|_, id| Some(DragPayload::new(Dragged(id.to_owned()))))
    .row_el(|_, _, row, line| {
        let (id, branch, depth) = (row.id.to_owned(), row.is_branch(), row.depth);
        line.on_payload_drop_as(move |s: &mut Shell, dragged: &Dragged, at, _| {
            let drop = resolve_tree_drop(
                id.as_str(),
                depth,
                branch,
                at.y,
                0.0,
                at.h,
                DEFAULT_TREE_DROP_EDGE_FRACTION,
            );
            note(s, format!("{} {:?} {id}", dragged.0, drop.position));
        })
    });
    tree.build(s, &k).size(300.0, 300.0)
}

#[test]
fn a_row_of_the_tree_can_be_dropped_into_and_beside_others() {
    let home = TestHome::new();
    let mut ui = start(&home, |t| {
        t.draw = tree;
        t.rows.insert_branch(None, "folder", "Folder");
        t.rows.insert(None, "page", "Page");
        t.rows.insert(None, "last", "Last");
    });
    let place = |ui: &Ui, name: &str| {
        let found = ui.rt.find_all_by_role("treeitem", name);
        found[0].rect
    };
    let from = middle(place(&ui, "Last"));
    let folder = place(&ui, "Folder");
    ui.drag_at(from, middle(folder));
    ui.drag_at(from, (from.0, folder[1] + 2.0));
    let page = place(&ui, "Page");
    ui.drag_at(from, (from.0, page[1] + page[3] - 2.0));
    assert_eq!(
        tried(&ui).log,
        ["last Into folder", "last Before folder", "last After page"]
    );
}

fn popup(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = cx.kit();
    let tried = s.get::<Tried>();
    if let Some(caret) = cx
        .caret("tried-field")
        .filter(|_| tried.edit.text.contains("[["))
    {
        PopupList::new("tried-popup", "")
            .anchor_rect(caret)
            .open(true)
            .width(200.0)
            .active(Some(0))
            .items([
                PopupItem::new("one", "First"),
                PopupItem::new("two", "Second"),
            ])
            .on_choose(|s: &mut Shell, row, _| note(s, row))
            .build(&k, layer);
    }
    let field = field(&tried.edit).on_input_key(|s: &mut Shell, ev, _| {
        let open = s.get::<Tried>().edit.text.contains("[[");
        let take = open && ev.key == Key::Enter;
        if take {
            note(s, "enter");
        }
        take
    });
    col().child(field)
}

#[test]
fn a_list_opens_at_the_caret_and_takes_keys_and_clicks() {
    let home = TestHome::new();
    let mut ui = start(&home, |t| t.draw = popup);
    ui.type_text("tried-field", "see [[");
    ui.frame(1.0);
    let caret = ui.rt.text_line("tried-field", 6).unwrap().rect;
    let list = rect(&ui, "tried-popup-content");
    assert!(list[1] >= caret[1] + caret[3], "it is below the line");
    ui.keys("enter");
    assert_eq!(
        tried(&ui).edit.text,
        "see [[",
        "the field never saw the key"
    );
    ui.click("option", "Second");
    assert_eq!(tried(&ui).log, ["enter", "two"]);
    assert!(tried(&ui).edit.focused, "typing goes on");
}

fn pressed(s: &Shell, _: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let field = field(&s.get::<Tried>().edit)
        .on_input_press(|s: &mut Shell, press, _| {
            let on_box = press.glyph_offset().is_some_and(|at| at < 5);
            if on_box {
                note(s, "box");
            }
            on_box
        })
        .on_drop_files(|_: &mut Shell, files, tx| {
            let Some(at) = tx.drop_point() else { return };
            let files = files.len();
            tx.text_offset_at(
                "tried-field",
                at.window().x,
                at.window().y,
                move |s, at, _| {
                    note(s, format!("{files} at {at:?}"));
                },
            );
        });
    col().child(field)
}

#[test]
fn a_press_and_a_drop_know_the_place_in_the_text() {
    let home = TestHome::new();
    let mut ui = start(&home, |t| {
        t.draw = pressed;
        t.edit = TextEdit::new("- [ ] task\nsecond line");
    });
    let line = ui.rt.text_line("tried-field", 0).unwrap().rect;
    ui.click_at(line[0] + 15.0, line[1] + 12.0);
    assert_eq!(tried(&ui).log, ["box"]);
    let second = ui.rt.text_line("tried-field", 11).unwrap().rect;
    ui.click_at(second[0] + 1.0, second[1] + 12.0);
    assert_eq!(
        tried(&ui).edit.range(),
        (11, 11),
        "other presses set the caret"
    );
    let at = Some((second[0] + 1.0, second[1] + 12.0));
    ui.rt.drag_files(vec!["a.png".into()], at);
    ui.rt.drop_files(vec!["a.png".into()], at);
    ui.frame(0.0);
    ui.frame(0.0);
    assert_eq!(tried(&ui).log, ["box", "1 at Some(11)"]);
}

fn reading(_: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let page = Markdown::new("[Page](cerbo:137)\n\n- [ ] task\n")
        .on_link_tx(|s: &mut Shell, url, _| note(s, url))
        .on_task(|s: &mut Shell, _, at, on| note(s, format!("{at} {on}")));
    col().w(400.0).child(page.build(&k))
}

#[test]
fn links_and_task_boxes_of_the_preview_reach_a_feature() {
    let home = TestHome::new();
    let mut ui = start(&home, |t| t.draw = reading);
    ui.click("link", "Page");
    ui.click("checkbox", "task");
    assert_eq!(tried(&ui).log, ["cerbo:137", "21 true"]);
}
