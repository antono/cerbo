//! The window: the object tree, the open page and its editor.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use cerbo_core::tree::TreeNode;
use rune::{
    App, AppSpec, CloseResponse, Cx, El, LineFill, ScrollSpec, Span, TextEdit, TextStyle, Tx, col,
    row, text, text_input,
};
use rune_kit::{Button, ButtonVariant, Kit, Tree, TreeItem, TreeModel};

use crate::preview::{self, Block, Look, Preview};
use crate::vault::Saved;
use crate::worker::{Reply, Request, Worker};

/// How long typing pauses before the page is saved, in seconds.
const SAVE_AFTER: f64 = 0.6;
/// How long quitting waits for the last save.
const LAST_SAVE: Duration = Duration::from_secs(5);

const BODY: f32 = 15.0;
const LINE: f32 = 24.0;
const PAGE_WIDTH: f32 = 720.0;
const HEADINGS: [f32; 6] = [28.0, 22.0, 18.0, 16.0, 15.0, 15.0];

pub struct Node {
    title: String,
    kind: Kind,
}

enum Kind {
    Folder,
    Page,
    /// An object with no page, with the name of its type.
    Object(&'static str),
}

pub struct State {
    worker: Worker,
    vault: Option<String>,
    tree: TreeModel<Node>,
    open: Open,
    /// What waits until the open page is saved.
    next: Option<Next>,
    /// The page to open once the vault is read.
    first: Option<String>,
}

enum Open {
    Nothing,
    /// Why there is no vault, or no page.
    Failed(String),
    Object {
        title: String,
        kind: &'static str,
    },
    Page(Box<Page>),
}

pub struct Page {
    uuid: String,
    title: String,
    edit: TextEdit,
    /// The text known to be on disk.
    saved: String,
    saving: bool,
    /// When to save, on the window's clock.
    due: Option<f64>,
    problem: Option<Problem>,
    preview: RefCell<Parsed>,
}

enum Problem {
    ChangedElsewhere,
    NotSaved(String),
}

#[derive(Default)]
struct Parsed {
    text: String,
    preview: Rc<Preview>,
}

enum Next {
    Open(String),
    Close,
}

impl State {
    pub fn new(vault: Option<PathBuf>, first: Option<String>) -> State {
        State {
            worker: Worker::start(vault),
            vault: None,
            tree: TreeModel::new().key("tree"),
            open: Open::Nothing,
            next: None,
            first,
        }
    }

    /// Wait until the vault, and the page to start with, are read. For
    /// snapshots, which draw one frame and exit.
    pub fn loaded(mut self) -> State {
        while self.vault.is_none() && !matches!(self.open, Open::Failed(_)) || self.next.is_some() {
            let Some(reply) = self.worker.wait_reply(Duration::from_secs(30)) else {
                break;
            };
            self.receive(reply);
        }
        self
    }

    pub fn page(&self) -> Option<&Page> {
        match &self.open {
            Open::Page(page) => Some(page),
            _ => None,
        }
    }

    fn page_mut(&mut self) -> Option<&mut Page> {
        match &mut self.open {
            Open::Page(page) => Some(page),
            _ => None,
        }
    }

    /// Handle a reply. Returns true when the window should now close.
    fn receive(&mut self, reply: Reply) -> bool {
        match reply {
            Reply::Vault(Ok((name, nodes))) => {
                fill(&mut self.tree, None, nodes);
                self.vault = Some(name);
                if let Some(first) = self.first.take() {
                    self.tree.expand_to(&first);
                    self.tree.select(&first);
                    self.go(Next::Open(first));
                }
            }
            Reply::Vault(Err(e)) => self.open = Open::Failed(e),
            Reply::Read { uuid, text } => {
                // Only the page asked for last is shown.
                if !matches!(&self.next, Some(Next::Open(id)) if *id == uuid) {
                    return false;
                }
                self.next = None;
                let title = self
                    .tree
                    .get(&uuid)
                    .map_or(String::new(), |n| n.title.clone());
                self.open = match text {
                    Ok(text) => Open::Page(Box::new(Page::new(uuid, title, text))),
                    Err(e) => Open::Failed(e),
                };
            }
            Reply::Saved { uuid, text, result } => {
                let Some(page) = self.page_mut().filter(|p| p.uuid == uuid) else {
                    return false;
                };
                page.saving = false;
                page.problem = match result {
                    Ok(Saved::Yes) => {
                        page.saved = text;
                        None
                    }
                    Ok(Saved::ChangedElsewhere) => Some(Problem::ChangedElsewhere),
                    Err(e) => Some(Problem::NotSaved(e)),
                };
                let failed = page.problem.is_some();
                // Its time came while this save was running.
                let overdue = page.due.is_none();
                if failed {
                    // Stay on the page: leaving it would lose the text.
                    page.due = None;
                    self.next = None;
                } else if let Some(next) = self.next.take() {
                    return self.go(next);
                } else if overdue {
                    self.save();
                }
            }
        }
        false
    }

    /// Do `next` now, or after the open page is saved. Returns true when the
    /// window can close at once.
    fn go(&mut self, next: Next) -> bool {
        if self.page().is_some_and(|p| p.saving || p.is_edited()) {
            self.save();
            self.next = Some(next);
            return false;
        }
        match next {
            Next::Close => return true,
            Next::Open(id) => match self.tree.get(&id) {
                Some(Node {
                    title,
                    kind: Kind::Object(kind),
                }) => {
                    self.open = Open::Object {
                        title: title.clone(),
                        kind,
                    };
                    self.next = None;
                }
                Some(Node {
                    kind: Kind::Folder, ..
                }) => {}
                _ => {
                    self.worker.send(Request::Read(id.clone()));
                    self.next = Some(Next::Open(id));
                }
            },
        }
        false
    }

    /// Send the open page to be saved, if it was edited. One save at a time;
    /// the reply starts the next one when more was typed meanwhile.
    fn save(&mut self) {
        let Open::Page(page) = &mut self.open else {
            return;
        };
        page.due = None;
        if page.is_edited() && !page.saving {
            page.saving = true;
            self.worker.send(Request::Save {
                uuid: page.uuid.clone(),
                text: page.edit.text.clone(),
            });
        }
    }

    fn keep_mine(&mut self) {
        let Open::Page(page) = &mut self.open else {
            return;
        };
        page.saving = true;
        page.problem = None;
        self.worker.send(Request::Overwrite {
            uuid: page.uuid.clone(),
            text: page.edit.text.clone(),
        });
    }

    fn load_theirs(&mut self) {
        let Some(id) = self.page().map(|p| p.uuid.clone()) else {
            return;
        };
        self.worker.send(Request::Read(id.clone()));
        self.next = Some(Next::Open(id));
    }
}

impl Page {
    fn new(uuid: String, title: String, text: String) -> Page {
        let mut edit = TextEdit::new(text.clone());
        edit.set_caret(0);
        Page {
            uuid,
            title,
            edit,
            saved: text,
            saving: false,
            due: None,
            problem: None,
            preview: RefCell::default(),
        }
    }

    pub fn edit(&self) -> &TextEdit {
        &self.edit
    }

    pub fn is_edited(&self) -> bool {
        self.edit.text != self.saved
    }

    pub fn is_changed_elsewhere(&self) -> bool {
        matches!(self.problem, Some(Problem::ChangedElsewhere))
    }

    fn preview(&self) -> Rc<Preview> {
        let mut parsed = self.preview.borrow_mut();
        if parsed.text != self.edit.text {
            parsed.text.clone_from(&self.edit.text);
            parsed.preview = Rc::new(Preview::parse(&parsed.text));
        }
        parsed.preview.clone()
    }
}

fn fill(tree: &mut TreeModel<Node>, parent: Option<&str>, nodes: Vec<TreeNode>) {
    for node in nodes {
        match node {
            TreeNode::Folder {
                name,
                path,
                children,
                ..
            } => {
                // No uuid ends with a slash, so a folder cannot take a page's id.
                let id = format!("{path}/");
                tree.insert_branch(
                    parent,
                    id.clone(),
                    Node {
                        title: name,
                        kind: Kind::Folder,
                    },
                );
                fill(tree, Some(&id), children);
            }
            TreeNode::Page { uuid, title } => {
                tree.insert(
                    parent,
                    uuid,
                    Node {
                        title,
                        kind: Kind::Page,
                    },
                );
            }
            TreeNode::Object {
                uuid,
                title,
                object_type,
            } => {
                tree.insert(
                    parent,
                    uuid,
                    Node {
                        title,
                        kind: Kind::Object(object_type.as_str()),
                    },
                );
            }
        }
    }
}

fn poll(s: &mut State, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Some(reply) = s.worker.try_reply() {
        changed = true;
        if s.receive(reply) {
            tx.close_window();
        }
    }
    if s.page()
        .is_some_and(|p| p.due.is_some_and(|due| clock >= due))
    {
        s.save();
        changed = true;
    }
    changed
}

fn typed(s: &mut State, tx: &mut Tx) {
    let due = tx.clock() + SAVE_AFTER;
    if let Some(page) = s.page_mut()
        && !page.is_changed_elsewhere()
    {
        page.due = Some(due);
        tx.wake_at(due);
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let main = match &s.open {
        Open::Page(page) => editor(page, &k),
        Open::Nothing if s.vault.is_none() => message(&k, "Opening the vault…", ""),
        Open::Nothing => message(&k, "Choose a page", ""),
        Open::Failed(e) => message(&k, "Cannot open", e),
        Open::Object { title, kind } => message(
            &k,
            title,
            &format!("{kind}: cerbruno cannot show this yet."),
        ),
    };
    row()
        .w_full()
        .h_full()
        .fill(k.c.page)
        .child(sidebar(s, &k))
        .child(col().key("main").grow(1.0).min_w(0.0).h_full().child(main))
}

fn sidebar(s: &State, k: &Kit) -> El {
    let faint = k.c.text_faint;
    let tree = Tree::new(
        |s: &State| &s.tree,
        |s: &mut State| &mut s.tree,
        |n: &Node| &n.title,
    )
    .name("Pages")
    .row(move |n, _| match n.kind {
        Kind::Object(kind) => TreeItem::new(n.title.clone()).badge(kind),
        Kind::Page if n.title.is_empty() => TreeItem::new("Untitled").label_color(faint),
        _ => TreeItem::new(n.title.clone()),
    })
    .scroll_bar(true)
    .open_on_click(true)
    .on_open(|s: &mut State, id, _| {
        s.go(Next::Open(id.to_owned()));
    })
    .build(s, k)
    .grow(1.0)
    .min_h(0.0);
    col()
        .key("sidebar")
        .w(280.0)
        .h_full()
        .padding(8.0)
        .gap(8.0)
        .fill(k.c.bg_base)
        .child(
            text(s.vault.clone().unwrap_or_default())
                .font(k.ty.ui_medium)
                .color(k.c.text_muted)
                .truncate()
                .px(8.0),
        )
        .child(tree)
}

fn message(k: &Kit, title: &str, detail: &str) -> El {
    col()
        .key("message")
        .w_full()
        .h_full()
        .center()
        .gap(6.0)
        .padding(32.0)
        .child(
            text(title.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            text(detail.to_owned())
                .font(k.ty.text_small)
                .color(k.c.text_muted),
        )
}

fn editor(page: &Page, k: &Kit) -> El {
    let preview = page.preview();
    let edit = &page.edit;
    let (hidden, replaced) = preview.hidden(edit.focused.then(|| edit.range()));
    let strikes = preview
        .looks
        .iter()
        .filter(|(_, l)| l.has(preview::STRIKE))
        .map(|(r, _)| (r.start, r.end, None));
    let fills = preview.blocks.iter().map(|(range, block)| {
        let fill = LineFill::new(range.start, range.end);
        match block {
            Block::Code => fill.bg(k.c.layer_02).outset(10.0, 4.0),
            Block::Quote => fill.left_bar(3.0, k.c.border_base).outset(14.0, 0.0),
        }
    });
    let field = text_input(edit, TextStyle::new(BODY, 400.0).lh(LINE))
        .key("editor")
        .label(format!("Text of {}", page.title))
        .w_full()
        .color(k.c.text_base)
        .spans(
            preview
                .looks
                .iter()
                .map(|(range, look)| span(range.start, range.end, *look, k))
                .collect::<Vec<_>>(),
        )
        .strikes(strikes.collect::<Vec<_>>())
        .line_fills(fills.collect::<Vec<_>>())
        .conceal(hidden)
        .replace_ranges(replaced)
        .return_inserts_newline(true)
        .on_edit_opt(|s: &mut State| s.page_mut().map(|p| &mut p.edit))
        .on_input_change(typed);
    col()
        .w_full()
        .h_full()
        .children(page.problem.as_ref().map(|p| notice(p, k)))
        .child(
            col()
                // A key per page, so each opens at its top.
                .key(format!("page-{}", page.uuid))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .center()
                        .px(32.0)
                        .py(32.0)
                        .child(col().w_full().max_w(PAGE_WIDTH).child(field)),
                ),
        )
}

fn notice(problem: &Problem, k: &Kit) -> El {
    let bar = row()
        .key("notice")
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.layer_03);
    let say = |s: String| text(s).font(k.ty.text_small).color(k.c.text_base).grow(1.0);
    let button = |key: &str, label: &str, act: fn(&mut State)| {
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .on_press(act)
            .build(k)
            .key(key.to_owned())
    };
    match problem {
        Problem::ChangedElsewhere => bar
            .child(say(
                "This page changed elsewhere. Your text is not saved.".into()
            ))
            .child(button(
                "load-theirs",
                "Load the other version",
                State::load_theirs,
            ))
            .child(button("keep-mine", "Keep mine", State::keep_mine)),
        Problem::NotSaved(e) => bar.child(say(format!("Not saved: {e}"))).child(button(
            "retry",
            "Try again",
            State::save,
        )),
    }
}

fn span(start: usize, end: usize, look: Look, k: &Kit) -> Span {
    let mut span = Span::new(start, end);
    if look.heading > 0 {
        span = span.size(HEADINGS[look.heading as usize - 1]).bold();
    }
    if look.has(preview::STRONG) {
        span = span.bold();
    }
    if look.has(preview::EMPHASIS) {
        span = span.italic();
    }
    if look.has(preview::MONO | preview::CODE) {
        span = span.mono();
        if look.heading == 0 {
            span = span.size(13.0);
        }
    }
    if look.has(preview::CODE) {
        span = span.bg(k.c.layer_02, 2.0);
    }
    if look.has(preview::LINK) {
        span = span.color(k.c.text_accent);
    }
    if look.has(preview::MENTION) {
        span = span.underline(k.c.text_faint);
    }
    if look.has(preview::SYNTAX) {
        span = span.color(k.c.text_faint);
    }
    span
}

/// The app around `state`, for a window or a headless test.
pub fn app(state: State) -> App<State> {
    rune::text::add_static_font(include_bytes!("../assets/IBMPlexMono-Regular.ttf"));
    let spec = AppSpec {
        setup: Some(|s: &mut State, wake| s.worker.on_reply(wake)),
        poll: Some(poll),
        // Bundled, so code looks the same on every system; Inter comes with Rune.
        families: ("Inter", "IBM Plex Mono"),
        ..AppSpec::without_init("cerbruno", (1100.0, 760.0), view)
    };
    spec.with_state(state)
        .on_close_request(|s, _| {
            // Asked again with a problem on screen: the person means it.
            let decided = s.page().is_some_and(|p| p.problem.is_some());
            if decided || s.go(Next::Close) {
                CloseResponse::Close
            } else {
                CloseResponse::Defer
            }
        })
        .on_quit(|s, _| {
            // A quit that did not ask first (the session ending) still saves.
            if s.page().is_some_and(|p| p.problem.is_none()) {
                s.save();
                while s.page().is_some_and(|p| p.saving) {
                    let Some(reply) = s.worker.wait_reply(LAST_SAVE) else {
                        break;
                    };
                    s.receive(reply);
                }
            }
        })
}
