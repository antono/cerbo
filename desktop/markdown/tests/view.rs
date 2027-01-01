//! The rendered view on a display of its own.
//!
//! ```text
//! cargo test -p cerbo-ui-markdown --test view                      the tests
//! cargo test -p cerbo-ui-markdown --test view -- NAME              those with NAME in their name
//! cargo test -p cerbo-ui-markdown --test view -- --shots DIR       pictures to look at
//! cargo test --release -p cerbo-ui-markdown --test view -- --measure
//! ```

use adw::prelude::*;
use cerbo_core::vault::VaultObject;
use cerbo_ui_markdown::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

const VAULT: &str = "b2c3bff2-312f-4636-b26b-ff2d8352b55c";
const NOTE: &str = "97f85146-9978-4718-83fe-ee13324ce92b";
const PICTURE: &str = "00000000-0000-4000-8000-000000000137";
const MISSING: &str = "00000000-0000-4000-8000-000000000138";

/// A private X server; it ends with the program.
struct Display {
    server: Child,
    /// The person's home for this run.
    _home: tempfile::TempDir,
}

impl Display {
    fn start() -> Self {
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "1400x1000x24", "-nolisten", "tcp"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb, from the dev shell");
        let mut number = String::new();
        BufReader::new(server.stdout.take().unwrap()).read_line(&mut number).unwrap();
        let home = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let path = home.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            path.into_os_string()
        };
        // SAFETY: no other thread runs yet.
        unsafe {
            for (key, value) in [
                ("DISPLAY", format!(":{}", number.trim())),
                ("GDK_BACKEND", "x11".into()),
                ("GSK_RENDERER", "cairo".into()),
                ("GSETTINGS_BACKEND", "memory".into()),
                ("GDK_DEBUG", "no-portals".into()),
                ("GTK_A11Y", "none".into()),
                ("DBUS_SESSION_BUS_ADDRESS", "disabled:".into()),
            ] {
                std::env::set_var(key, value);
            }
            std::env::remove_var("WAYLAND_DISPLAY");
            for key in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"] {
                std::env::set_var(key, folder(key));
            }
        }
        Self { server, _home: home }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn turn(time: Duration) {
    let (done, end) = (Rc::new(Cell::new(false)), glib::MainContext::default());
    let d = done.clone();
    glib::timeout_add_local_once(time, move || d.set(true));
    while !done.get() {
        end.iteration(true);
    }
}

#[track_caller]
fn wait(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(20), "waited for {what}");
        turn(Duration::from_millis(5));
    }
}

struct Page {
    window: adw::Window,
    view: MarkdownView,
    events: Rc<RefCell<Vec<ViewEvent>>>,
    _dir: tempfile::TempDir,
}

fn context(dir: &std::path::Path) -> Context {
    let file = dir.join("dot.svg");
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="137"><rect width="320" height="137" rx="12" fill="#3584e4"/></svg>"##;
    std::fs::write(&file, svg).unwrap();
    let object = |uuid: &str, title: &str, kind: &str, file: Option<String>, not_downloaded| VaultObject {
        uuid: uuid.into(),
        title: title.into(),
        object_type: kind.into(),
        file,
        not_downloaded,
    };
    let mut cx = Context::new(
        VAULT,
        &[
            object(NOTE, "Berlin", "Note", None, false),
            object(PICTURE, "dot.svg", "Attachment", Some(file.display().to_string()), false),
            object(MISSING, "far.png", "Attachment", None, true),
        ],
    );
    cx.prefixes = Some([("schema".to_string(), "https://schema.org/".to_string())].into());
    cx
}

impl Page {
    fn sized(text: &str, kind: ViewKind, width: i32, height: i32) -> Self {
        let events = Rc::new(RefCell::new(Vec::new()));
        let told = events.clone();
        let view = MarkdownView::new("page-preview", kind, move |e| told.borrow_mut().push(e));
        let dir = tempfile::tempdir().unwrap();
        view.set_context(Rc::new(context(dir.path())));
        view.open(text);
        let content: gtk::Widget = if kind == ViewKind::Page {
            view.widget().clone()
        } else {
            let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
            column.append(view.widget());
            gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&column).build().upcast()
        };
        content.add_css_class("view");
        let window = adw::Window::builder().default_width(width).default_height(height).content(&content).build();
        window.present();
        let page = Self { window, view, events, _dir: dir };
        page.settle();
        page
    }

    fn new(text: &str) -> Self {
        Self::sized(text, ViewKind::Page, 900, 700)
    }

    /// Everything laid out and drawn, the slow pictures too.
    #[track_caller]
    fn settle(&self) {
        wait("the first frame", || self.view.widget().width() > 0);
        wait("the page to fill", || self.view.is_filled());
        turn(Duration::from_millis(60));
        wait("the spinners to go", || self.find(|w| w.is::<adw::Spinner>()).is_empty());
        turn(Duration::from_millis(60));
    }

    fn find(&self, wanted: impl Fn(&gtk::Widget) -> bool) -> Vec<gtk::Widget> {
        fn walk(w: &gtk::Widget, wanted: &dyn Fn(&gtk::Widget) -> bool, found: &mut Vec<gtk::Widget>) {
            if wanted(w) {
                found.push(w.clone());
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                walk(&c, wanted, found);
                child = c.next_sibling();
            }
        }
        let mut found = Vec::new();
        walk(self.view.widget(), &wanted, &mut found);
        found
    }

    fn named(&self, name: &str) -> Vec<gtk::Widget> {
        self.find(|w| w.widget_name() == name)
    }

    fn text(&self) -> String {
        let buffer = self.view.text_view().buffer();
        buffer.slice(&buffer.start_iter(), &buffer.end_iter(), true).replace('\u{FFFC}', "@")
    }

    fn take(&self) -> Vec<ViewEvent> {
        self.events
            .take()
            .into_iter()
            .filter(|e| !matches!(e, ViewEvent::Heading(_) | ViewEvent::SelectionChanged))
            .collect()
    }

    fn iter(&self, word: &str) -> gtk::TextIter {
        let (mut iter, _) = self
            .view
            .text_view()
            .buffer()
            .start_iter()
            .forward_search(word, gtk::TextSearchFlags::empty(), None)
            .unwrap_or_else(|| panic!("no {word}"));
        iter.forward_char();
        iter
    }

    /// A click on a word, as the click gesture reports it.
    fn click(&self, word: &str, presses: i32) {
        let view = self.view.text_view();
        let place = view.iter_location(&self.iter(word));
        let (x, y) =
            view.buffer_to_window_coords(gtk::TextWindowType::Widget, place.x() + 2, place.y() + place.height() / 2);
        let controllers = view.observe_controllers();
        let gesture = (0..controllers.n_items())
            .filter_map(|i| controllers.item(i).and_downcast::<gtk::GestureClick>())
            .find(|g| g.propagation_phase() == gtk::PropagationPhase::Capture && g.button() == 1)
            .expect("the view's click gesture");
        for n in 1..=presses {
            gesture.emit_by_name::<()>("pressed", &[&n, &(x as f64), &(y as f64)]);
            gesture.emit_by_name::<()>("released", &[&n, &(x as f64), &(y as f64)]);
        }
    }

    fn select(&self, from: &str, to: &str) {
        let mut a = self.iter(from);
        a.backward_char();
        let mut b = self.iter(to);
        b.forward_chars(to.chars().count() as i32 - 1);
        self.view.text_view().buffer().select_range(&a, &b);
    }

    fn scroll(&self) -> gtk::Adjustment {
        self.view.scroller().unwrap().vadjustment()
    }

    /// The word at the top of what is visible, and how far it is from there.
    fn y_of(&self, word: &str) -> i32 {
        let view = self.view.text_view();
        let place = view.iter_location(&self.iter(word));
        view.buffer_to_window_coords(gtk::TextWindowType::Widget, place.x(), place.y()).1
    }

    fn shot(&self, path: &str) {
        let paintable = gtk::WidgetPaintable::new(Some(&self.window));
        let snapshot = gtk::Snapshot::new();
        let (w, h) = (self.window.width() as f64, self.window.height() as f64);
        paintable.snapshot(&snapshot, w, h);
        let node = snapshot.to_node().unwrap();
        let texture = self.window.renderer().unwrap().render_texture(node, None);
        texture.save_to_png(path).unwrap();
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.window.destroy();
        turn(Duration::from_millis(10));
    }
}

fn is_drawn(w: &gtk::Widget) -> bool {
    w.is_mapped() && w.width() > 1 && w.height() > 1
}

// ── Tests ──────────────────────────────────────────────────────────────────

fn blocks_become_text_and_widgets() {
    let page = Page::new(
        "# Title\n\nSome **bold** text\nwith `code`.\n\n- a\n- [ ] do\n\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n\
         ```ts\nconst a = 137;\n```\n\n```mermaid\ngraph TD\nA --> B\n```\n",
    );
    assert_eq!(page.text(), "Title\nSome bold text with code.\n\u{2022}\ta\n@\tdo\n@\n@\n@\n@");
    for name in ["task-box", "markdown-table", "markdown-code", "mermaid-diagram"] {
        let found = page.named(name);
        assert!(found.len() == 1 && is_drawn(&found[0]), "{name}: {found:?}");
    }
    let code = page.find(|w| w.has_css_class("markdown-code-text"));
    wait("the colours", || code[0].downcast_ref::<gtk::Label>().unwrap().attributes().is_some());
}

fn links_and_annotations_act() {
    let page = Page::new(&format!(
        "See [Berlin](cerbo:///{NOTE}) and [[Nowhere]] and https://x.test/a now. [City]{{schema:Place}} [x](#end)\n\n## End\n"
    ));
    page.click("Berlin", 1);
    page.click("Nowhere", 1);
    page.click("https://x", 1);
    page.click("City", 1);
    page.click("now", 1);
    assert_eq!(
        page.take(),
        [
            ViewEvent::Link(LinkTarget::Object { uuid: NOTE.into(), not_downloaded: false }),
            ViewEvent::Link(LinkTarget::Web("https://x.test/a".into())),
        ]
    );
}

fn a_double_click_opens_a_link_once() {
    let page = Page::new("# One\n\nfirst **words** here\n\n[link](https://x.test)\n");
    page.click("words", 2);
    assert_eq!(page.take(), []);
    page.click("link", 2);
    assert_eq!(page.take(), [ViewEvent::Link(LinkTarget::Web("https://x.test".into()))]);
}

fn a_task_box_follows_the_text() {
    let text = "```\n- [ ] no\n```\n\n- [ ] one\n- [x] two\n";
    let page = Page::new(text);
    let boxes = page.named("task-box");
    let check = boxes[0].downcast_ref::<gtk::CheckButton>().unwrap();
    check.activate();
    let events = page.take();
    let [ViewEvent::Task(task)] = events[..] else { panic!("{events:?}") };
    // Not before the text says so.
    assert!(!check.is_active());
    let new = toggle_task(text, task).unwrap();
    assert_eq!(new, "```\n- [ ] no\n```\n\n- [x] one\n- [x] two\n");
    page.view.set_text(&new);
    assert!(check.is_active() && page.named("task-box")[0] == boxes[0], "the same box");
    assert!(page.take().is_empty());
    // The box knows its place after text before it changed.
    page.view.set_text(&format!("more\n\n{new}"));
    page.settle();
    page.named("task-box")[1].downcast_ref::<gtk::CheckButton>().unwrap().activate();
    let [ViewEvent::Task(task)] = page.take()[..] else { panic!("a task") };
    assert!(toggle_task(&format!("more\n\n{new}"), task).unwrap().ends_with("- [x] one\n- [ ] two\n"));
}

fn the_agents_messages_have_no_page() {
    let page = Page::sized("[[a]] and [b]{schema:Place}\n\n- [ ] do\n\n```sh\nls\n```\n", ViewKind::Chat, 420, 500);
    assert!(page.text().starts_with("[[a]] and [b]{schema:Place}"));
    assert!(!page.named("task-box")[0].is_sensitive());
    let copy = page.named("agent-code-copy")[0].clone().downcast::<gtk::Button>().unwrap();
    copy.emit_clicked();
    assert_eq!(copy.tooltip_text().as_deref(), Some("Copied"));
    wait("the button to change back", || copy.tooltip_text().as_deref() == Some("Copy Code"));
}

fn a_message_that_comes_at_once_has_its_height() {
    let page = Page::sized("The first.", ViewKind::Chat, 420, 700);
    let one = page.view.widget().height();
    assert!(one > 10, "{one}");
    // Into a chat that is on the screen, with nothing after it that would lay
    // it out once more.
    let column = page.view.widget().parent().and_downcast::<gtk::Box>().unwrap();
    let late = MarkdownView::new("late", ViewKind::Chat, |_| {});
    late.set_text("The second.");
    column.append(late.widget());
    wait("the height of the second", || late.widget().height() == one);
}

fn text_that_grows_keeps_what_is_there() {
    let page = Page::sized("", ViewKind::Chat, 420, 700);
    let whole = "Here is **a list**:\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```ts\nconst a = 1;\nconst b = 2;\n```\n\nThe end.\n";
    let mut code = None;
    let mut table = None;
    for end in (1..=whole.len()).filter(|e| whole.is_char_boundary(*e)) {
        page.view.set_text(&whole[..end]);
        turn(Duration::from_millis(1));
        if whole[..end].contains("const") {
            if code.is_none() {
                wait("the card", || page.named("markdown-code").len() == 1);
            }
            let now = page.named("markdown-code");
            assert_eq!(now.len(), 1, "at {end}");
            assert_eq!(code.get_or_insert(now[0].clone()), &now[0], "the same card at {end}");
        }
        if whole[..end].contains("| 1 | 2 |\n") {
            wait("the table", || page.named("markdown-table").len() == 1);
            let now = page.named("markdown-table");
            assert_eq!(table.get_or_insert(now[0].clone()), &now[0], "the same table at {end}");
        }
    }
    page.settle();
    let grown = page.text();
    let fresh = Page::sized(whole, ViewKind::Chat, 420, 700);
    assert_eq!(grown, fresh.text());
    assert_eq!(page.view.stats().widgets, fresh.view.stats().widgets);
    let (a, b) = (page.view.widget().height(), fresh.view.widget().height());
    assert!((a - b).abs() <= 2 && a > 200, "{a} and {b}");
}

fn every_update_gives_the_page_a_fresh_view_would() {
    let texts = [
        "# A\n\none\n\ntwo\n\n- a\n- b\n",
        "# A\n\none\n\n- a\n- b\n",
        "new\n\n# A\n\none\n\n- a\n- c\n- b\n",
        "```\nx\n```\n",
        "",
        "> q\n\n| a |\n|---|\n| 1 |\n",
        "> q\n",
        "| a |\n|---|\n| 1 |\n\n> q\n",
        "one\n\n| a |\n|---|\n| 1 |\n\n> q\n",
    ];
    let page = Page::new("");
    let tags = |page: &Page| {
        // The margin and size of every character: what a wrong tag would change.
        let view = page.view.text_view();
        let buffer = view.buffer();
        let mut at = buffer.start_iter();
        let mut all = Vec::new();
        loop {
            let mut of: Vec<_> = at
                .tags()
                .iter()
                .map(|t| (t.left_margin(), t.pixels_above_lines(), t.weight(), t.indent(), t.pixels_below_lines()))
                .collect();
            of.sort();
            all.push(of);
            if !at.forward_char() {
                return all;
            }
        }
    };
    for from in 0..texts.len() {
        for to in 0..texts.len() {
            page.view.set_text(texts[from]);
            page.view.set_text(texts[to]);
            page.settle();
            let fresh = Page::new(texts[to]);
            assert_eq!(page.text(), fresh.text(), "{from} to {to}");
            assert_eq!(tags(&page), tags(&fresh), "{from} to {to}");
            assert_eq!(page.view.stats(), fresh.view.stats(), "{from} to {to}");
        }
    }
}

fn copied_text_and_markdown() {
    let text =
        "# Head\n\nSome **bold words** here\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```\nlet x;\n```\n\nlast *one* end\n";
    let page = Page::new(text);
    page.select("words", "here");
    assert_eq!(page.view.selected_text(), "words here");
    assert_eq!(page.view.selected_markdown(), "**words** here");
    page.select("Head", "one");
    assert_eq!(page.view.selected_text(), "Head\nSome bold words here\na\tb\n1\t2\nlet x;\nlast one");
    assert_eq!(page.view.selected_markdown(), text.trim_end().strip_suffix(" end").unwrap());
    assert!(page.view.selection_rect().is_some());
    page.view.text_view().emit_copy_clipboard();
    let read = glib::MainContext::default().block_on(page.view.widget().clipboard().read_text_future()).unwrap();
    assert!(read.unwrap().contains("a\tb\n1\t2"));
}

fn a_jump_to_a_heading() {
    let page = Page::new(&large_page());
    assert!(page.view.scroll_to_heading("section-100"));
    page.settle();
    turn(Duration::from_millis(300));
    let y = page.y_of("Section 100");
    assert!((0..=60).contains(&y), "at {y}");
    let index = page.view.headings().iter().position(|h| h.slug == "section-100");
    let last = page.events.borrow().iter().rev().find_map(|e| match e {
        ViewEvent::Heading(h) => Some(*h),
        _ => None,
    });
    assert_eq!(last, Some(index));
    assert!(!page.view.scroll_to_heading("nowhere"));
    // The last one cannot get to the top and is current all the same.
    let last_slug = page.view.headings().last().unwrap().slug.clone();
    page.view.scroll_to_heading(&last_slug);
    page.settle();
    let count = page.view.headings().len();
    assert!(page.events.borrow().iter().any(|e| *e == ViewEvent::Heading(Some(count - 1))));
}

fn a_jump_right_after_opening() {
    let page = Page::new("x");
    page.view.open(&large_page());
    assert!(!page.view.is_filled());
    assert!(page.view.scroll_to_heading("section-90"));
    page.settle();
    turn(Duration::from_millis(300));
    let y = page.y_of("Section 90");
    assert!((0..=60).contains(&y), "at {y}");
}

fn the_place_stays_when_text_changes() {
    let text = large_page();
    let page = Page::new(&text);
    page.view.scroll_to_heading("section-50");
    page.settle();
    turn(Duration::from_millis(200));
    let before = page.y_of("Section 50");
    page.view.set_text(&text.replacen("# Large Page\n", "# Large Page\n\nA new paragraph.\n\nAnd one more.\n", 1));
    page.settle();
    let after = page.y_of("Section 50");
    assert!((before - after).abs() <= 3, "{before} and {after}");
    let at = page.view.source_at_top();
    let place = page.view.source().find("## Section 50\n").unwrap();
    assert!(at.abs_diff(place) < 137, "{at} and {place}");
    page.view.scroll_to_source(page.view.source().find("## Section 60\n").unwrap());
    page.settle();
    turn(Duration::from_millis(200));
    let y = page.y_of("Section 60");
    assert!((0..=60).contains(&y), "at {y}");
}

fn widgets_are_made_near_the_reader() {
    let page = Page::new(&large_page());
    let first = page.view.stats();
    assert!(first.units > 1000 && first.widgets["table"] < 10, "{first:?}");
    let v = page.scroll();
    for part in 1..=20 {
        v.set_value((v.upper() - v.page_size()) * part as f64 / 20.0);
        turn(Duration::from_millis(30));
        // Nothing on the screen is an empty anchor.
        let view = page.view.text_view();
        let rect = view.visible_rect();
        let (mut at, _) = view.line_at_y(rect.y());
        let (end, _) = view.line_at_y(rect.y() + rect.height());
        while at.offset() < end.offset() {
            if let Some(anchor) = at.child_anchor() {
                assert!(!anchor.widgets().is_empty(), "an empty place at {}", at.offset());
            }
            at.forward_char();
        }
    }
}

fn code_is_coloured_near_the_reader() {
    let text = large_page();
    let page = Page::new(&text);
    let code = |page: &Page| {
        let all = page.find(|w| w.has_css_class("markdown-code-text"));
        all.into_iter().filter_map(|w| w.downcast::<gtk::Label>().ok()).collect::<Vec<_>>()
    };
    let coloured = |page: &Page| code(page).into_iter().filter(|l| l.attributes().is_some()).count();
    wait("the first colours", || coloured(&page) > 0);
    turn(Duration::from_millis(300));
    let blocks = text.matches("```ts\n").count();
    assert!(blocks > 100 && coloured(&page) < 30, "{} of {blocks}", coloured(&page));
    // The last one that is not cut off by the end of the page.
    let last = format!("const answer{} = ", blocks - 1);
    let find = |page: &Page| code(page).into_iter().find(|l| l.text().starts_with(&last));
    assert!(find(&page).is_none(), "nobody is near it");
    let start = Instant::now();
    let v = page.scroll();
    wait("the last colours", || {
        v.set_value(v.upper());
        find(&page).is_some_and(|l| l.attributes().is_some())
    });
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
    assert!(coloured(&page) < 60, "what was passed over stays plain: {}", coloured(&page));
}

fn a_table_sorts_only_its_view() {
    let text = "| name | n |\n|---|--:|\n| b | 9 |\n| a | 137 |\n| c | |\n";
    let page = Page::new(text);
    let order = |page: &Page| {
        let cells = page.find(|w| w.has_css_class("markdown-cell"));
        let grid = cells[0].parent().and_downcast::<gtk::Grid>().unwrap();
        (1..=3)
            .map(|r| grid.child_at(0, r).and_downcast::<gtk::Label>().unwrap().text().to_string())
            .collect::<String>()
    };
    let sort = |n: usize| page.named("table-sort")[n].downcast_ref::<gtk::Button>().unwrap().emit_clicked();
    assert_eq!(order(&page), "bac");
    sort(0);
    assert_eq!(order(&page), "abc");
    sort(0);
    assert_eq!(order(&page), "cba");
    sort(1);
    assert_eq!(order(&page), "bac");
    assert!(page.take().is_empty() && page.view.source() == text);
}

fn a_wide_table_scrolls_in_its_own_box() {
    let head = (0..20).map(|n| format!("| column number {n} ")).collect::<String>();
    let page = Page::sized(&format!("{head}|\n{}|\n{head}|\n", "|---".repeat(20)), ViewKind::Page, 420, 500);
    let table = page.named("markdown-table")[0].clone().downcast::<gtk::ScrolledWindow>().unwrap();
    assert!(table.width() <= 420 && table.hadjustment().upper() > 1000.0, "{}", table.hadjustment().upper());
    let page_width = page.view.text_view().width();
    page.window.set_default_size(360, 500);
    wait("the page to get narrower", || page.view.text_view().width() < page_width);
    page.settle();
    assert!(table.width() <= 360);
}

fn pictures_and_what_stands_for_them() {
    let page = Page::new(&format!(
        "![dot](cerbo:///{PICTURE})\n\n![](cerbo:///{MISSING})\n\n![gone](cerbo:///{VAULT})\n\n![no](x.png)\n\n[![dot](cerbo:///{PICTURE})](https://x.test)\n"
    ));
    let pictures = page.named("page-image");
    assert_eq!(pictures.len(), 2);
    assert!(
        (300..=330).contains(&pictures[0].width()) && (130..=145).contains(&pictures[0].height()),
        "{}",
        pictures[0].width()
    );
    let missing = page.named("attachment-not-downloaded");
    assert!(missing[0].tooltip_text().unwrap().starts_with("Not downloaded"));
    assert_eq!(page.take(), [ViewEvent::UnknownObject(VAULT.into())]);
    for p in &pictures {
        p.downcast_ref::<gtk::Button>().unwrap().emit_clicked();
    }
    assert!(matches!(
        &page.take()[..],
        [ViewEvent::Enlarge(Enlarge::Image { alt, .. }), ViewEvent::Link(LinkTarget::Web(_))] if alt == "dot"
    ));
}

fn a_broken_diagram_shows_its_source() {
    let page = Page::new("```mermaid\nflowchart LR\nA[Open --> \n```\n");
    let error = page.named("mermaid-error")[0].clone().downcast::<gtk::Label>().unwrap();
    assert!(error.text().starts_with("Mermaid: "), "{}", error.text());
    assert_eq!(page.named("markdown-code").len(), 1);
    // One without a source has nothing wrong with it.
    let page = Page::new("```mermaid\n```\n\n```mermaid\n\n```\n");
    assert!(page.named("mermaid-error").is_empty());
    assert_eq!(page.named("markdown-code").len(), 2);
}

fn the_keyboard_reaches_everything() {
    let page = Page::new(&format!(
        "a [one](https://x.test/1) b\n\n- [ ] task\n\n| h |\n|---|\n| [c](https://x.test/c) |\n\n[two](cerbo:///{NOTE})\n"
    ));
    let root = page.window.clone().upcast::<gtk::Widget>();
    let focus =
        || gtk::prelude::GtkWindowExt::focus(&page.window).map(|w| w.widget_name().to_string()).unwrap_or_default();
    let address = page.find(|w| w.widget_name() == "link-href-popover")[0].clone();
    let shown = || {
        address.first_child().and_then(|c| c.first_child()).and_downcast::<gtk::Label>().map(|l| l.text().to_string())
    };
    page.view.text_view().grab_focus();
    let step = |back| {
        root.child_focus(if back { gtk::DirectionType::TabBackward } else { gtk::DirectionType::TabForward });
        turn(Duration::from_millis(20));
    };
    step(false);
    assert_eq!(
        (focus().as_str(), address.is_visible(), shown().as_deref()),
        ("page-preview", true, Some("https://x.test/1"))
    );
    step(false);
    assert_eq!((focus().as_str(), address.is_visible()), ("task-box", false));
    step(false);
    assert_eq!(focus(), "table-sort");
    step(false);
    assert!(focus().contains("Label"), "{}", focus());
    step(false);
    assert_eq!((focus().as_str(), shown().unwrap()), ("page-preview", format!("cerbo:///{NOTE}")));
    step(true);
    step(true);
    step(true);
    assert_eq!(focus(), "task-box");
    step(true);
    assert_eq!((focus().as_str(), address.is_visible()), ("page-preview", true));
}

fn links_in_tables_show_their_address() {
    let page = Page::new(
        "| h |\n|---|\n| [c](https://x.test/c) |\n| [d](#) |\n| [f](https://x.test/f) or [g](https://x.test/g) |\n| see [e](https://x.test/e \"Title\") |\n\nend\n",
    );
    let address = page.named("link-href-popover")[0].clone();
    let shown = || {
        let label = address.first_child().and_then(|c| c.first_child()).and_downcast::<gtk::Label>();
        label.filter(|_| address.is_visible()).map(|l| l.text().to_string())
    };
    let root = page.window.clone().upcast::<gtk::Widget>();
    let step = |back| {
        root.child_focus(if back { gtk::DirectionType::TabBackward } else { gtk::DirectionType::TabForward });
        // A few frames, in which the table scrolls to the link.
        turn(Duration::from_millis(150));
    };
    let focus = || gtk::prelude::GtkWindowExt::focus(&page.window).and_downcast::<gtk::Label>().map(|l| l.text());
    page.view.text_view().grab_focus();
    step(false);
    assert_eq!((focus(), shown()), (None, None), "the head comes first");
    let stops = [
        ("c", Some("https://x.test/c")),
        ("d", None),
        ("f or g", Some("https://x.test/f")),
        ("f or g", Some("https://x.test/g")),
        ("see e", Some("https://x.test/e\nTitle")),
    ];
    for (text, wanted) in stops {
        step(false);
        assert_eq!((focus().as_deref(), shown().as_deref()), (Some(text), wanted));
    }
    // Below its link, inside the cell.
    let popover = address.downcast_ref::<gtk::Popover>().unwrap();
    let place = popover.pointing_to().1;
    let label = gtk::prelude::GtkWindowExt::focus(&page.window).unwrap();
    let cell = label.compute_bounds(page.view.text_view()).unwrap();
    assert!(place.x() as f32 > cell.x() + 10.0 && place.width() < 40, "{place:?} in {cell:?}");
    assert!((place.y() as f32) >= cell.y() && (place.y() as f32) < cell.y() + cell.height());
    for wanted in [Some("https://x.test/g"), Some("https://x.test/f"), None, Some("https://x.test/c")] {
        step(true);
        assert_eq!(shown().as_deref(), wanted);
    }
    step(true);
    assert_eq!((focus(), shown()), (None, None));
}

fn lists_that_change_look_different_at_once() {
    let page = Page::new("[Town]{nope:Thing} and [[Oslo]]");
    let look = |word: &str| {
        page.iter(word).tags().iter().filter_map(|t| t.foreground_rgba()).next_back().map(|c| c.to_string())
    };
    let unknown = look("Town");
    assert_eq!(look("Oslo"), None, "double brackets are text");
    let mut context = Context::new(VAULT, &[]);
    context.prefixes = Some([("nope".to_string(), "https://example.org/".to_string())].into_iter().collect());
    page.view.set_context(Rc::new(context));
    page.settle();
    assert_ne!(look("Town"), unknown);
}

fn overlays_for_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let cx = context(dir.path());
    let text = format!("![dot](cerbo:///{PICTURE})\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nend\n");
    let live = Live::new(&text, &cx);
    let end = text.len()..text.len();
    let overlays = Overlays::new(|_| {});
    overlays.set_room(200, 1.0);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let mut keep = Vec::new();
    for overlay in live.overlays(&end, &(0..text.len())) {
        match &overlay.what {
            OverlayKind::Image { source, alt, .. } => list.append(&overlays.picture(source, alt)),
            OverlayKind::Table(tokens) => {
                let (widget, table) = overlays.table(&live.table(tokens, &cx));
                list.append(&widget);
                keep.push(table);
            }
            _ => {}
        }
    }
    let height = |w: Option<gtk::Widget>| w.map_or(0, |w| w.measure(gtk::Orientation::Vertical, -1).1);
    wait("the picture", || (80..=90).contains(&height(list.first_child())));
    assert!(keep.len() == 1 && height(list.last_child()) > 50);
}

fn zoom_scales_everything() {
    let long = "- text\n\n".repeat(200);
    let text = format!("1. one\n\n![dot](cerbo:///{PICTURE})\n\n- [ ] do\n\n{long}| a |\n|---|\n| 1 |\n\nend\n");
    let page = Page::sized(&text, ViewKind::Page, 1300, 700);
    let sizes = |page: &Page| {
        let x = page.view.text_view().iter_location(&page.iter("one")).x();
        (page.named("page-image")[0].width(), page.named("task-box")[0].width(), x)
    };
    let before = sizes(&page);
    let scale = cerbo_ui::Scale::new();
    scale.set_zoom(1.5);
    page.settle();
    turn(Duration::from_millis(200));
    let after = sizes(&page);
    assert!((before.0 * 3 / 2 - after.0).abs() <= 2, "{before:?} {after:?}");
    assert!(after.2 > before.2 + 6, "{before:?} {after:?}");
    // Room that was kept for the table at the old size goes away with it.
    let v = page.scroll();
    v.set_value(v.upper());
    page.settle();
    v.set_value(v.upper());
    page.settle();
    let table = page.named("markdown-table")[0].clone();
    let gap = page.y_of("end") - table.compute_bounds(page.view.text_view()).unwrap().y() as i32 - table.height();
    scale.set_zoom(1.0);
    page.settle();
    assert!((0..60).contains(&gap), "{gap}");
    assert_eq!(sizes(&page), before);
}

fn dark_and_light() {
    let page =
        Page::new("a [link](https://x.test)\n\n```ts\nconst a = 1;\n```\n\n```mermaid\ngraph TD\nA --> B\n```\n");
    let color = || page.iter("link").tags().iter().filter_map(|t| t.foreground_rgba()).next_back().unwrap().to_string();
    let code = page.find(|w| w.has_css_class("markdown-code-text"))[0].clone().downcast::<gtk::Label>().unwrap();
    let paint = || code.attributes().map(|a| a.to_str().to_string());
    wait("the colours", || paint().is_some());
    let (light, light_code) = (color(), paint());
    let diagram = page.named("mermaid-diagram")[0].clone();
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    wait("the dark code", || paint() != light_code);
    wait("the dark link", || color() != light);
    wait("the dark diagram", || page.named("mermaid-diagram").first().is_some_and(|d| *d != diagram));
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    page.settle();
    assert_eq!(color(), light);
}

fn a_closed_view_is_freed() {
    for text in ["text", "[a](https://x.test)\n\n- [ ] do", "```ts\nx\n```", "| a |\n|---|\n| 1 |", &large_page()] {
        let weak = {
            let page = Page::new(text);
            page.view.text_view().downgrade()
        };
        turn(Duration::from_millis(50));
        assert!(weak.upgrade().is_none(), "{}", &text[..text.len().min(20)]);
        // A message of the chat: dropped while it is still shown, then taken
        // out. And one that was never shown.
        let window = adw::Window::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
        window.set_content(Some(&gtk::ScrolledWindow::builder().child(&list).build()));
        let weak = {
            let view = MarkdownView::new("card", ViewKind::Card, |_| {});
            view.set_text(text);
            list.append(view.widget());
            window.present();
            view.text_view().downgrade()
        };
        turn(Duration::from_millis(50));
        assert!(weak.upgrade().is_some_and(|v| v.is_mapped()));
        list.remove(&weak.upgrade().unwrap());
        let unused = MarkdownView::new("card", ViewKind::Card, |_| {}).text_view().downgrade();
        turn(Duration::from_millis(50));
        assert!(unused.upgrade().is_none());
        assert!(weak.upgrade().is_none());
        window.destroy();
    }
}

/// With the animations of the desktop, which the other tests turn off.
fn a_jump_with_animations_comes_to_rest() {
    let settings = gtk::Settings::default().unwrap();
    settings.set_gtk_enable_animations(true);
    let long = format!("{}\n\n", "Проверка длинного текста, a few words more. ".repeat(9));
    let short: String = (0..4).map(|n| format!("## Part {n}\n\n{long}")).collect();
    let mut busy = Vec::new();
    for (text, slug) in [(large_page(), "section-100"), (large_page(), "section-2"), (short.clone(), "part-3"), (short, "part-1")] {
        for height in [500, 701] {
            let page = Page::sized(&text, ViewKind::Page, 900, height);
            page.view.scroll_to_heading(slug);
            turn(Duration::from_millis(1500));
            let layouts = Rc::new(Cell::new(0));
            let heard = layouts.clone();
            page.window.frame_clock().unwrap().connect_layout(move |_| heard.set(heard.get() + 1));
            turn(Duration::from_millis(300));
            if layouts.get() > 2 {
                busy.push((slug, height, layouts.get(), page.scroll().value()));
            }
        }
    }
    settings.set_gtk_enable_animations(false);
    assert!(busy.is_empty(), "{busy:?}");
}

fn copied_russian_text_and_markdown() {
    let text = "Слово **важное слово** и [ссылка на неё](https://x.test) в тексте &amp; `код тут` &copy;ещё\n\n- пункт первый\n- второй\n\n> цитата вся\n\nпо следнее\n";
    let page = Page::new(text);
    let buffer = page.view.text_view().buffer();
    let end = buffer.end_iter().offset();
    for from in 0..end {
        for to in from + 1..=end {
            buffer.select_range(&buffer.iter_at_offset(from), &buffer.iter_at_offset(to));
            page.view.selected_markdown();
        }
    }
}

/// A page that goes out of sight while it still scrolls to its place, as when
/// another object is opened at once.
fn a_hidden_page_asks_for_no_layout() {
    let mut busy = Vec::new();
    for (animations, slug, wait) in
        [(true, "section-100", 0), (true, "section-100", 40), (false, "section-100", 0), (false, "section-100", 40), (true, "section-2", 5), (false, "section-2", 5)]
    {
        gtk::Settings::default().unwrap().set_gtk_enable_animations(animations);
        let page = Page::new("x");
        let stack = gtk::Stack::new();
        let other = gtk::Label::new(Some("other"));
        page.window.set_content(None::<&gtk::Widget>);
        stack.add_named(page.view.widget(), Some("page"));
        stack.add_named(&other, Some("other"));
        page.window.set_content(Some(&stack));
        turn(Duration::from_millis(60));
        page.view.open(&large_page());
        page.view.scroll_to_heading(slug);
        if wait > 0 {
            turn(Duration::from_millis(wait));
        }
        stack.set_visible_child(&other);
        turn(Duration::from_millis(1200));
        let layouts = Rc::new(Cell::new(0));
        let heard = layouts.clone();
        page.window.frame_clock().unwrap().connect_layout(move |_| heard.set(heard.get() + 1));
        other.set_label("another");
        turn(Duration::from_millis(300));
        if layouts.get() > 4 {
            busy.push((animations, slug, wait, layouts.get()));
        }
    }
    gtk::Settings::default().unwrap().set_gtk_enable_animations(false);
    assert!(busy.is_empty(), "{busy:?}");
}

/// Once laid out, nothing may ask for another layout: a view that does keeps
/// the frame clock busy for good, and nothing of lower priority runs any more.
fn a_text_at_rest_asks_for_no_layout() {
    let prose = "Проверка длинного текста: **важно**, `код` и [ссылка](https://x.test). A few words more. ";
    let texts = [
        prose.repeat(3),
        format!("# Заголовок\n\n{}\n\n- один\n- два\n\n> цитата\n\n```sh\nls -la\n```\n", prose.repeat(6)),
        format!("{}\n\n| a | b |\n|---|---|\n| 1 | {} |\n", prose.repeat(2), prose),
        format!("{}\n\n", prose.repeat(9)).repeat(30),
    ];
    let mut busy = Vec::new();
    for zoom in [1.25] {
        let settings = gtk::Settings::default().unwrap();
        let dpi = settings.gtk_xft_dpi();
        settings.set_gtk_xft_dpi((96.0 * 1024.0 * zoom) as i32);
        for (n, text) in texts.iter().enumerate() {
            for width in [333] {
                for kind in [ViewKind::Chat, ViewKind::Card] {
                    let page = Page::sized(text, kind, width, 500);
                    let layouts = Rc::new(Cell::new(0));
                    let count = |page: &Page, what: &str| {
                        turn(Duration::from_millis(80));
                        layouts.set(0);
                        turn(Duration::from_millis(120));
                        if layouts.get() > 2 {
                            eprintln!("text {n} {kind:?} width {width} zoom {zoom} {what}: {}", layouts.get());
                        }
                        let _ = page;
                        layouts.get() > 2
                    };
                    let heard = layouts.clone();
                    let clock = page.window.frame_clock().unwrap();
                    let id = clock.connect_layout(move |_| heard.set(heard.get() + 1));
                    let mut bad = count(&page, "opened");
                    page.window.set_default_size(width + 61, 500);
                    bad |= count(&page, "wider");
                    page.window.set_default_size(width - 23, 500);
                    bad |= count(&page, "narrower");
                    page.view.set_text(&format!("{text} ещё"));
                    bad |= count(&page, "grown");
                    clock.disconnect(id);
                    if bad {
                        busy.push((n, width, kind, zoom));
                    }
                }
            }
        }
        settings.set_gtk_xft_dpi(dpi);
    }
    assert!(busy.is_empty(), "{busy:?}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let _display = Display::start();
    adw::init().expect("GTK on the private display");
    cerbo_ui::init();
    let settings = gtk::Settings::default().unwrap();
    settings.set_gtk_enable_animations(false);
    // The platform's; a display without a desktop has another.
    settings.set_gtk_font_name(Some("Adwaita Sans 11"));
    let after = |flag: &str| args.iter().position(|a| a == flag).map(|i| args.get(i + 1).cloned().unwrap_or_default());
    if after("--measure").is_some() {
        return measure();
    }
    if let Some(dir) = after("--shots") {
        return shots(&dir);
    }
    macro_rules! tests {
        ($($name:ident)*) => { [$((stringify!($name), $name as fn())),*] };
    }
    let tests = tests![
        blocks_become_text_and_widgets
        links_and_annotations_act
        a_double_click_opens_a_link_once
        a_task_box_follows_the_text
        the_agents_messages_have_no_page
        a_message_that_comes_at_once_has_its_height
        text_that_grows_keeps_what_is_there
        every_update_gives_the_page_a_fresh_view_would
        copied_text_and_markdown
        a_jump_to_a_heading
        a_jump_right_after_opening
        the_place_stays_when_text_changes
        widgets_are_made_near_the_reader
        code_is_coloured_near_the_reader
        a_table_sorts_only_its_view
        a_wide_table_scrolls_in_its_own_box
        pictures_and_what_stands_for_them
        a_broken_diagram_shows_its_source
        the_keyboard_reaches_everything
        links_in_tables_show_their_address
        lists_that_change_look_different_at_once
        overlays_for_the_editor
        zoom_scales_everything
        dark_and_light
        a_text_at_rest_asks_for_no_layout
        a_jump_with_animations_comes_to_rest
        copied_russian_text_and_markdown
        a_hidden_page_asks_for_no_layout
        a_closed_view_is_freed
    ];
    let wanted = args.iter().find(|a| !a.starts_with('-'));
    let mut failed = Vec::new();
    for (name, test) in tests {
        if wanted.is_some_and(|w| !name.contains(w.as_str())) {
            continue;
        }
        let ok = std::panic::catch_unwind(test).is_ok();
        println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
        if !ok {
            failed.push(name);
        }
    }
    println!("\nview: {} failed {failed:?}", failed.len());
    drop(_display);
    std::process::exit(!failed.is_empty() as i32);
}

// ── Pictures and numbers ───────────────────────────────────────────────────

/// Everything a page can show, for a look at it.
fn sample() -> String {
    format!(
        "# Everything a page can show\n\nA paragraph with **bold**, *italic*, ~~struck~~ and `inline code`, a [link](https://example.com \"Title\"), \
         an [object](cerbo:///{NOTE}), [[double brackets]], [Berlin]{{schema:Place}}, [Thing]{{nope:Thing}} and \
         [a file](cerbo:///{MISSING}) that is not here yet. It is long enough to run over several lines.\n\n\
         ## Lists\n\n- first\n- second\n  - nested one\n  - nested two\n- [ ] open task with a text that is long enough to wrap in a narrow window\n- [x] done task\n\n\
         1. one\n2. two\n\n> A quote keeps its bar.\n>\n> > And one in it.\n\n## Table\n\n| Name | Count | Note |\n|:--|--:|:-:|\n| Alpha | 137 | **bold** |\n| Beta | 9 | [link](https://x.test) |\n\n\
         ### Code\n\n```ts\n// The answer\nconst answer: number = 137;\nconsole.log(`It is ${{answer}}`);\n```\n\n---\n\n![A picture](cerbo:///{PICTURE})\n\n![](cerbo:///{MISSING})\n\n\
         ```mermaid\nflowchart LR\nA[Write] --> B{{Ready?}}\nB -->|yes| C[Publish]\nB -->|no| A\n```\n\n```mermaid\nflowchart LR\nA[Open -->\n```\n"
    )
}

fn shots(dir: &str) {
    let scheme = adw::StyleManager::default();
    for (theme, dark) in [("light", false), ("dark", true)] {
        scheme.set_color_scheme(if dark { adw::ColorScheme::ForceDark } else { adw::ColorScheme::ForceLight });
        for (size, width) in [("wide", 1100), ("narrow", 360)] {
            let page = Page::sized(&sample(), ViewKind::Page, width, 950);
            for part in 0..3 {
                page.scroll().set_value(part as f64 * 860.0);
                page.settle();
                turn(Duration::from_millis(300));
                page.shot(&format!("{dir}/{theme}-{size}-{part}.png"));
            }
        }
        let page = Page::sized(&sample(), ViewKind::Chat, 400, 950);
        turn(Duration::from_millis(300));
        page.shot(&format!("{dir}/{theme}-chat.png"));
    }
}

/// The e2e suite's page of exactly 137 KB (`e2e/fixtures/large-page.ts`).
fn large_page() -> String {
    let mut text = String::from("# Large Page\n\n");
    let size = 137 * 1024;
    for i in 1.. {
        text += &format!(
            "## Section {i}\n\nParagraph {i} has **bold**, _italic_, `inline code` and a [link](https://example.com/{i}).\n\
             It also points at the [index](cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3) page as well\n\n\
             - item {i}.1\n- item {i}.2\n  - nested {i}.2.1\n\n- [ ] open task {i}\n- [x] done task {i}\n\n\
             > Quote {i}: keep typing fast.\n\n| key | value |\n| --- | ----- |\n| row | {i} |\n\n\
             ```ts\nconst answer{i} = {i} * 137;\nconsole.log(answer{i});\n```\n\n"
        );
        if text.len() >= size {
            break;
        }
    }
    text.truncate(size - 1);
    text + "\n"
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 10_000.0).round() / 10.0
}

fn numbers(mut all: Vec<Duration>) -> String {
    all.sort();
    let at = |p: f64| ms(all[((all.len() - 1) as f64 * p) as usize]);
    format!("median {} ms, p95 {} ms, worst {} ms", at(0.5), at(0.95), at(1.0))
}

/// The longest time the main loop did not come round, since `reset`.
struct Stall(Rc<Cell<Duration>>);

impl Stall {
    fn start() -> Self {
        let worst = Rc::new(Cell::new(Duration::ZERO));
        let (w, last) = (worst.clone(), Cell::new(Instant::now()));
        glib::timeout_add_local_full(Duration::from_millis(1), glib::Priority::HIGH, move || {
            w.set(w.get().max(last.replace(Instant::now()).elapsed()));
            glib::ControlFlow::Continue
        });
        Self(worst)
    }

    fn reset(&self) {
        turn(Duration::from_millis(5));
        self.0.set(Duration::ZERO);
    }
}

fn measure() {
    let text = large_page();
    let page = Page::new("start");
    let clock = page.view.widget().frame_clock().unwrap();
    let painted = Rc::new(Cell::new(None::<Instant>));
    let p = painted.clone();
    clock.connect_after_paint(move |_| {
        if p.get().is_none() {
            p.set(Some(Instant::now()));
        }
    });
    let frame = || {
        painted.set(None);
        let start = Instant::now();
        while painted.get().is_none() {
            assert!(start.elapsed() < Duration::from_secs(5), "no frame");
            glib::MainContext::default().iteration(true);
        }
        painted.get().unwrap()
    };
    let stall = Stall::start();

    let t = Instant::now();
    let doc = parse(&text, true);
    println!("137 KB page, {} bytes, {} headings", text.len(), doc.headings.len());
    println!("parse: {} ms", ms(t.elapsed()));
    let cx = Context::default();
    let t = Instant::now();
    let live = Live::new(&text, &cx);
    println!("editor model, parse: {} ms", ms(t.elapsed()));
    let t = Instant::now();
    let looks = live.looks(live.decorations(&(70_000..70_000), &(0..text.len())));
    println!("editor model, looks of {} lines: {} ms", looks.hashes.len(), ms(t.elapsed()));

    let (mut set, mut first, mut full, mut stalls, mut leave) = (vec![], vec![], vec![], vec![], vec![]);
    for run in 0..20 {
        stall.reset();
        // Not the same text twice, or the caches would answer.
        let text = text.replace("answer", &format!("answer_{run}_"));
        let t = Instant::now();
        page.view.open(&text);
        set.push(t.elapsed());
        first.push(frame() - t);
        assert!(page.view.stats().widgets.contains_key("table"), "the first frame has its widgets");
        while !page.view.is_filled() {
            glib::MainContext::default().iteration(true);
        }
        full.push(t.elapsed());
        turn(Duration::from_millis(300));
        stalls.push(stall.0.get());
        let t = Instant::now();
        page.view.open("another page");
        leave.push(frame() - t);
    }
    // What the page of 137 KB may take, on a release build.
    let budgets = [("the first frame", &first, 300), ("a stall", &stalls, 200), ("leaving", &leave, 100)]
        .map(|(what, all, most)| (what, all.iter().max().copied().unwrap_or_default(), Duration::from_millis(most)));
    println!("open, call returns: {}", numbers(set));
    println!("open, first frame painted: {}", numbers(first));
    println!("open, whole page in the view: {}", numbers(full));
    println!("open, longest stall of the main loop: {}", numbers(stalls));
    println!("leave for another page: {}", numbers(leave));
    for (what, worst, most) in budgets {
        assert!(worst < most, "{what} took {worst:?}, not less than {most:?}");
    }

    page.view.open(&text);
    page.settle();
    let v = page.scroll();
    let (mut scroll, step) = (vec![], 300.0);
    while v.value() + v.page_size() < v.upper() - 1.0 {
        let t = Instant::now();
        v.set_value(v.value() + step);
        scroll.push(frame() - t);
    }
    println!("scroll by {step} px, {} frames, all widgets made on the way: {}", scroll.len(), numbers(scroll));
    println!("widgets now: {:?}", page.view.stats().widgets);
    let mut again = vec![];
    while v.value() > 1.0 {
        let t = Instant::now();
        v.set_value(v.value() - 3000.0);
        again.push(frame() - t);
    }
    println!("scroll back by 3000 px: {}", numbers(again));

    let mut updates = vec![];
    let mut now = text.clone();
    for n in 0..40 {
        now = now.replacen("Paragraph 1 has", &format!("Paragraph 1 has {n}"), 1);
        let t = Instant::now();
        page.view.set_text(&now);
        updates.push(frame() - t);
    }
    println!("one paragraph changed: {}", numbers(updates));
    let t = Instant::now();
    page.view.open("another page");
    println!("leave the page with all its widgets: {} ms", ms(frame() - t));

    let chat = Page::sized("", ViewKind::Chat, 420, 700);
    let answer = &text[..text.char_indices().map(|c| c.0).take_while(|i| *i <= 13_700).last().unwrap()];
    let mut stream = vec![];
    let mut end = 0;
    while end < answer.len() {
        end = (end + 137).min(answer.len());
        let t = Instant::now();
        chat.view.set_text(&answer[..end]);
        stream.push(t.elapsed());
        turn(Duration::from_millis(1));
    }
    println!("agent text of 13.7 KB in pieces of 137 bytes, each: {}", numbers(stream));
    let memory = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    println!("{}", memory.lines().find(|l| l.starts_with("Pss:")).unwrap_or(""));
}
