//! Colours, sizes and states of the shared look, in both themes.

use std::cell::Cell;
use std::time::Duration;

use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_shell::{
    Action, Colors, Confirm, Plugin, Shell, Tab, ToolbarSpot, Viewer, icons, widgets,
};
use cerbruno_testkit::{TestHome, Ui, covers};
use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::{KitCx, Markdown, RadioItem, Switch, Tree, TreeItem, TreeModel};

/// What the plugin below shows.
#[derive(Default)]
struct Look {
    tree: Option<TreeModel<&'static str>>,
    dialog: bool,
}

const ACTION: Action = Action {
    id: "look.new",
    label: |_| "New thing".to_owned(),
    place: Some(ToolbarSpot::NewMenu(1)),
    ..Action::EMPTY
};

static LOOK: Plugin = Plugin {
    name: "look",
    init: |s| {
        let mut tree = TreeModel::new().key("look-tree");
        tree.insert(None, "one", "One");
        tree.insert(None, "two", "Two");
        tree.select("one");
        s.insert(Look {
            tree: Some(tree),
            dialog: false,
        });
    },
    actions: &[ACTION],
    viewers: &[Viewer {
        id: "look",
        fits: |_, _| Some(1),
        view: |s, cx, _| {
            let k = cx.kit();
            let line = |key: &str, selected| {
                widgets::Row::new(&icons::NOTE, "Row")
                    .selected(selected)
                    .build(&k)
                    .key(key.to_owned())
            };
            let tree = Tree::new(
                |s: &Shell| s.get::<Look>().tree.as_ref().unwrap(),
                |s: &mut Shell| s.get_mut::<Look>().tree.as_mut().unwrap(),
                |name: &&str| name,
            )
            .name("Things")
            .row(|name, _| TreeItem::new(*name).icon(&icons::NOTE))
            .style(widgets::tree_style(&k))
            .build(s, &k)
            .size(300.0, 100.0);
            col()
                .child(text("Words").key("look-text").font(k.ty.body))
                .child(
                    widgets::Row::new(&icons::TRASH2, "Delete")
                        .danger(true)
                        .build(&k)
                        .key("look-danger"),
                )
                .child(line("look-selected", true))
                .child(line("look-row", false))
                .child(tree)
                .child(widgets::primary("Save").build(&k).key("look-primary"))
                .child(
                    // Room for the ring, which is drawn outside.
                    row().key("look-around").padding(8.0).child(
                        widgets::secondary("Not now")
                            .on_press(|_: &mut Shell, _: &mut Tx| {})
                            .build(&k)
                            .key("look-secondary"),
                    ),
                )
                .child(
                    row()
                        .key("look-knobs")
                        .gap(8.0)
                        .child(Switch::new(false).label("Off").build(&k))
                        .child(Switch::new(true).label("On").build(&k))
                        .child(RadioItem::new("Chosen", true).build(&k)),
                )
                .child(
                    el().key("look-colors")
                        .size(1.0, 1.0)
                        .fill(k.ext::<Colors>().editor)
                        .border(1.0, k.ext::<Colors>().link),
                )
        },
        header: None,
        tabs: &["links"],
    }],
    tabs: &[Tab {
        id: "links",
        title: "Links",
        icon: &icons::LINK,
        order: 1,
        badge: |_| None,
        view: |_, _, _| el(),
    }],
    overlay: Some(|s, cx, layer| {
        if s.get::<Look>().dialog {
            let k = cx.kit();
            let buttons: [El; 2] = [
                widgets::secondary("Cancel").build(&k).key("look-cancel"),
                widgets::primary("Create").build(&k).key("look-create"),
            ];
            widgets::dialog("look-dialog", "Create a thing")
                .child(text("Fields").key("look-body"))
                .footer(widgets::footer(&k, "Enter creates it", buttons))
                .on_close(|s: &mut Shell| s.get_mut::<Look>().dialog = false)
                .build(&k, layer);
        }
    }),
    ..Plugin::EMPTY
};

fn open(home: &TestHome, vault: &cerbruno_testkit::TestVault, theme: &str) -> Ui {
    let settings = UiSettings {
        theme: Some(theme.to_owned()),
        ..UiSettings::default()
    };
    save_ui_settings(home.dirs(), &settings).unwrap();
    Ui::open(home, vault, &[&LOOK])
}

/// Run `check` in the light and in the dark theme with a function that takes
/// the colour of the theme at hand from such a pair.
fn in_both(check: impl Fn(&mut Ui, &dyn Fn(u32, u32) -> Color)) {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Page", "");
    for dark in [false, true] {
        let mut ui = open(&home, &vault, if dark { "dark" } else { "light" });
        assert_eq!(ui.shell().is_dark(), dark);
        check(&mut ui, &|light, in_dark| {
            Color::srgb(if dark { in_dark } else { light })
        });
    }
}

/// The colours of the icons and texts in the element with this key.
fn inks(ui: &Ui, key: &str) -> Vec<Option<Color>> {
    let elements = ui.rt.elements();
    let of = elements.iter().position(|e| e.key.as_deref() == Some(key));
    let inside = elements.iter().filter(|e| e.parent == of);
    inside.filter_map(|e| e.text_color).map(Some).collect()
}

fn hover(ui: &mut Ui, key: &str) {
    let [x, y, w, h] = ui.look(key).rect;
    ui.rt.pointer_move(x + w / 2.0, y + h / 2.0);
    ui.frame(0.0);
    ui.frame(1.0);
}

/// The colour of the element `key` in `look-knobs`, near its top and its bottom,
/// as it is drawn; one pair for each element with this key.
fn knobs(ui: &mut Ui, key: &str) -> Vec<(Color, [[u8; 4]; 2])> {
    let around = ui.look("look-knobs").rect;
    let elements = ui.rt.elements().into_iter();
    let found: Vec<_> = elements.filter(|e| e.key.as_deref() == Some(key)).collect();
    let pixels = ui.rt.capture_subtree_pixels("look-knobs").expect("pixels");
    let (width, bytes) = (pixels.size().0 as usize, pixels.rgba());
    let drawn = |x: f32, y: f32| {
        let at = (y - around[1]) as usize * width + (x - around[0]) as usize;
        <[u8; 4]>::try_from(&bytes[at * 4..at * 4 + 4]).unwrap()
    };
    let look = |e: &rune::ElementInfo| {
        let [x, y, w, h] = e.rect;
        let middle = x + w / 2.0;
        (e.fill, [drawn(middle, y + 1.5), drawn(middle, y + h - 1.5)])
    };
    found.iter().map(look).collect()
}

/// How many points wide the blue ring at the left of `key` is, which is drawn
/// inside the element `around`: 0 without one.
fn ring(ui: &mut Ui, around: &str, key: &str) -> usize {
    let (outer, inner) = (ui.look(around).rect, ui.look(key).rect);
    let pixels = ui.rt.capture_subtree_pixels(around).expect("pixels");
    let (width, bytes) = (pixels.size().0 as usize, pixels.rgba());
    let x = (inner[0] - outer[0]) as usize;
    let y = (inner[1] - outer[1] + inner[3] / 2.0) as usize;
    let is_blue = |out: &usize| {
        let at = (y * width + x - out) * 4;
        let [red, _, blue, alpha] = bytes[at..at + 4] else {
            unreachable!()
        };
        alpha > 60 && blue > red.saturating_add(20)
    };
    (1..=5).take_while(is_blue).count()
}

/// The outlines of the two buttons of a question.
fn outlines(ui: &mut Ui) -> [usize; 2] {
    ["confirm-no", "confirm-yes"].map(|button| ring(ui, "confirm-dialog", button))
}

fn ask(ui: &mut Ui, danger: bool) {
    ui.rt.update(move |s, _| {
        let ask = Confirm {
            title: "Sure?".into(),
            text: "There is no way back.".into(),
            yes: "Do it".into(),
            danger,
        };
        s.confirm(ask, |_, _| {});
    });
    ui.frame(0.0);
    ui.frame(1.0);
}

#[test]
fn surfaces_and_text_have_the_colours_of_the_theme() {
    covers!("shell-133", "shell-135", "shell-139");
    in_both(|ui, pick| {
        let sidebar = pick(0xf8fafc, 0x161b22);
        for key in ["toolbar", "sidebar", "right-panel"] {
            assert_eq!(ui.look(key).fill, sidebar, "{key}");
        }
        let words = ui.look("look-text");
        let window = &ui.rt.elements()[1];
        assert_eq!(window.fill, pick(0xffffff, 0x0f1117));
        assert_eq!(words.text_color, Some(pick(0x1a1a1a, 0xe8eaed)));
        assert_eq!(ui.look("resize-tree").fill, pick(0xe2e8f0, 0x2d3748));
        let colors = ui.look("look-colors");
        assert_eq!(colors.fill, pick(0xffffff, 0x000000), "the editor");
        assert_eq!(colors.border_color, Some(pick(0x2563eb, 0x93c5fd)));
        let primary = ui.look("look-primary");
        assert_eq!(primary.fill, pick(0x3b82f6, 0x60a5fa));
    });
}

#[test]
fn knobs_are_plain_and_have_the_colours_of_the_theme() {
    in_both(|ui, pick| {
        let on = pick(0xffffff, 0x0f1117);
        let mut found = knobs(ui, "thumb");
        found.extend(knobs(ui, "dot"));
        let fills: Vec<_> = found.iter().map(|(fill, _)| *fill).collect();
        assert_eq!(fills, [pick(0xffffff, 0xe8eaed), on, on]);
        for (fill, [top, bottom]) in found {
            assert_eq!(top, bottom, "{fill:?} from top to bottom");
        }
    });
}

#[test]
fn icons_take_the_colour_around_them() {
    covers!("tree-07");
    in_both(|ui, pick| {
        let red = pick(0xdc2626, 0xf87171);
        assert_eq!(inks(ui, "look-danger"), [Some(red); 2]);
        let words = pick(0x1a1a1a, 0xe8eaed);
        assert_eq!(inks(ui, "toggle-tree"), [Some(words)]);
    });
}

#[test]
fn a_question_has_one_red_button_and_cancel() {
    covers!(
        "shell-110",
        "shell-139",
        "shell-140",
        "shell-141",
        "shell-145"
    );
    in_both(|ui, pick| {
        ask(ui, true);
        let frame = ui.look("confirm-dialog");
        assert_eq!(frame.rect[2], 400.0);
        assert_eq!(frame.radius, 12.0);
        assert_eq!(frame.fill, pick(0xffffff, 0x0f1117));
        assert!(ui.says("!"));
        // The outline shows which button Enter presses.
        assert_eq!(outlines(ui), [2, 0]);
        ui.keys("right");
        ui.frame(1.0);
        assert_eq!(outlines(ui), [0, 2], "chosen with an arrow");
        let (no, yes) = (ui.look("confirm-no"), ui.look("confirm-yes"));
        assert_eq!(yes.fill, Color::srgb(0xef4444));
        assert_eq!(no.fill.a, 0.0, "only an outline");
        assert_eq!((no.rect[3], yes.rect[3]), (32.0, 32.0));
        let [x, y, w, h] = frame.rect;
        assert_eq!(no.rect[0] - x, 20.0);
        assert_eq!(x + w - yes.rect[0] - yes.rect[2], 20.0);
        assert_eq!(y + h - no.rect[1] - no.rect[3], 20.0);
        ui.keys("escape");
        ui.frame(1.0);
        ask(ui, false);
        assert_eq!(ui.look("confirm-yes").fill, pick(0x3b82f6, 0x60a5fa));
    });
}

#[test]
fn a_dialog_has_one_filled_button_and_little_room_around() {
    covers!("shell-143", "shell-145", "shell-146");
    in_both(|ui, pick| {
        ui.rt.update(|s, _| s.get_mut::<Look>().dialog = true);
        ui.frame(0.0);
        ui.frame(1.0);
        let frame = ui.look("look-dialog-dialog");
        assert_eq!(frame.radius, 12.0);
        let primary = pick(0x3b82f6, 0x60a5fa);
        let (cancel, create) = (ui.look("look-cancel"), ui.look("look-create"));
        assert_eq!(create.fill, primary);
        assert_ne!(cancel.fill, primary);
        assert_eq!((cancel.rect[3], create.rect[3]), (32.0, 32.0));
        assert_eq!(ui.look("look-body").rect[0] - frame.rect[0], 20.0);
        let [x, _, w, _] = frame.rect;
        assert_eq!(x + w - create.rect[0] - create.rect[2], 20.0);
        assert_eq!(ui.look("toggle-tree").rect[2..], [28.0, 28.0]);
    });
}

#[test]
fn every_list_has_the_same_highlight() {
    covers!("shell-142", "shell-147");
    in_both(|ui, pick| {
        let accent = pick(0xf1f5f9, 0x1e2535);
        assert_eq!(ui.look("look-selected").fill, accent);
        assert_eq!(ui.look("one").fill, accent, "in a tree");
        assert_eq!(ui.look("tab-links").fill, accent);
        for key in ["look-row", "two", "vault-button"] {
            hover(ui, key);
            assert_eq!(ui.look(key).effective_fill, Some(accent), "{key}");
        }
        ui.click("button", "New");
        ui.frame(1.0);
        hover(ui, "action-look.new");
        let item = ui.look("action-look.new").effective_fill;
        assert_eq!(item, Some(accent), "in a menu");
    });
}

#[test]
fn the_button_that_quits_turns_red_and_is_as_wide_as_the_old_one() {
    covers!("shell-36");
    in_both(|ui, _| {
        let quit = ui.look("quit-button");
        assert_eq!(quit.rect[2], 44.0);
        assert_eq!(quit.rect[0] + 44.0, 1100.0);
        assert_eq!(quit.help.as_deref(), Some("Quit Cerbo (Ctrl+Q)"));
        assert!(quit.focusable);
        hover(ui, "quit-button");
        let red = Some(Color::srgb(0xef4444));
        assert_eq!(ui.look("quit-button").effective_fill, red);
        for name in ["Minimize", "Maximize", "Restore"] {
            assert!(!ui.has("button", name));
        }
    });
}

#[test]
fn the_focus_ring_moves_nothing() {
    covers!("shell-144");
    in_both(|ui, _| {
        const BUTTON: &str = "look-secondary";
        let place = ui.look(BUTTON).rect;
        ui.click_key(BUTTON);
        ui.frame(1.0);
        assert!(ui.look(BUTTON).focused);
        assert_eq!(ring(ui, "look-around", BUTTON), 0, "not for the pointer");
        ui.keys("tab");
        assert!(!ui.look(BUTTON).focused);
        ui.keys("shift+tab");
        ui.frame(1.0);
        assert!(ui.look(BUTTON).focused);
        assert_eq!(ring(ui, "look-around", BUTTON), 2);
        assert_eq!(ui.look(BUTTON).rect, place);
    });
}

#[test]
fn a_quiet_button_has_no_fill() {
    covers!("shell-147");
    in_both(|ui, pick| {
        assert_eq!(ui.look("quit-button").fill.a, 0.0);
        assert_eq!(ui.look("look-secondary").fill.a, 0.0);
        hover(ui, "look-secondary");
        let accent = pick(0xf1f5f9, 0x1e2535);
        assert_eq!(ui.look("look-secondary").effective_fill, Some(accent));
    });
}

/// Whether there is a formula to show, and how often the page was drawn.
#[derive(Default)]
struct Formula {
    shown: bool,
    draws: Cell<usize>,
}

static FORMULA: Plugin = Plugin {
    name: "formula",
    init: |s| s.insert(Formula::default()),
    viewers: &[Viewer {
        id: "formula",
        fits: |_, _| Some(1),
        view: |s, cx, _| {
            let formula = s.get::<Formula>();
            formula.draws.set(formula.draws.get() + 1);
            if formula.shown {
                Markdown::new("```math\nx^{137}\n```\n").build(&cx.kit())
            } else {
                el()
            }
        },
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

#[test]
fn a_formula_draws_the_window_anew_when_it_is_ready() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Page", "");
    let mut ui = Ui::open(&home, &vault, &[&FORMULA]);
    // Whatever else is new at the start.
    for _ in 0..50 {
        ui.frame(0.1);
        std::thread::sleep(Duration::from_millis(5));
    }
    ui.rt.update(|s, _| s.get_mut::<Formula>().shown = true);
    ui.frame(0.0);
    let draws = ui.shell().get::<Formula>().draws.get();
    // Nobody touches anything. The computer of a test may be too slow for the
    // formula itself, but the window hears of that too.
    ui.until_at_once("the page is drawn again", |s| {
        s.get::<Formula>().draws.get() > draws
    });
}
