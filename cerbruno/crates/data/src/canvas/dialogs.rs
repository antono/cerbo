//! The dialogs of the canvas: the text of a card, the object or address of a
//! new one, and the label of an edge.

use cerbo_core::canvas::{Edge, Node, NodeType};
use cerbo_core::object::ObjectType;
use cerbruno_shell::{Shell, widgets};
use rune::{Cx, El, TextEdit, Tx, col};
use rune_kit::{Kit, KitCx, TextArea, TextInput};

use super::board::{self, Picked, Rect};
use super::cards::{self, New, new_card, new_id};
use super::{Canvases, state, state_mut};
use crate::choose::{Acts, Choice, List, Search, quiet};
use crate::database::{field, problem};

const KEY: &str = "data-canvas-dialog";
const FIELD: &str = "data-canvas-field";

/// How far a new card is moved from one that it would lie on.
const STEP: f64 = 24.0;

/// The most objects the search shows at once.
const MOST: usize = 50;

const NO_ADDRESS: &str = "Type a web address, such as example.org.";
const NO_EDGE: &str = "This edge was deleted meanwhile.";

pub struct Dialog {
    ask: Ask,
    edit: TextEdit,
    search: Search,
    /// Why Save did not take what is typed.
    refused: Option<&'static str>,
    /// What the field had at first.
    before: String,
    /// What of the field is on the board: that, or what [`keep`] put there.
    kept: String,
    /// The new card that is on the board already.
    card: Option<String>,
}

/// What a dialog asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    NewText,
    /// The text of this card.
    Text(String),
    Object,
    Link,
    /// The label of this edge.
    Label(String),
}

/// What Edit changes: the one selected text card or edge.
pub fn editable(d: &Canvases) -> Option<Ask> {
    if d.selected.len() != 1 {
        return None;
    }
    if let Some(id) = d.selected.edges.first() {
        return Some(Ask::Label(id.clone()));
    }
    let id = d.selected.cards.first()?;
    let is_text = board::node(&d.board, id)?.node_type == NodeType::Text;
    is_text.then(|| Ask::Text(id.clone()))
}

pub fn edit_selected(s: &mut Shell, tx: &mut Tx) {
    if let Some(what) = editable(state(s)) {
        ask(s, what, tx);
    }
}

pub fn ask(s: &mut Shell, ask: Ask, tx: &mut Tx) {
    s.close_dialogs(tx);
    let d = state_mut(s);
    let now = match &ask {
        Ask::Text(id) => board::node(&d.board, id).and_then(|n| n.text.clone()),
        Ask::Label(id) => edge(d, id).and_then(|e| e.label.clone()),
        Ask::NewText | Ask::Object | Ask::Link => None,
    };
    let now = now.unwrap_or_default();
    d.dialog = Some(Dialog {
        ask,
        edit: TextEdit::new(now.clone()),
        search: Search::default(),
        refused: None,
        before: now.clone(),
        kept: now,
        card: None,
    });
    s.modal(true);
    tx.focus_when_shown(FIELD, true);
}

fn close(s: &mut Shell) {
    if state_mut(s).dialog.take().is_some() {
        s.modal(false);
    }
}

/// The person does not want what is typed, nor what [`keep`] made of it.
fn cancel(s: &mut Shell) {
    let d = state_mut(s);
    if let Some(dialog) = d.dialog.take() {
        dialog.undo(d);
        s.modal(false);
    }
}

/// The app closes the dialog, not the person: what is typed goes on the board
/// as with Save.
pub fn put_away(s: &mut Shell) {
    let d = state_mut(s);
    let Some(mut dialog) = d.dialog.take() else {
        return;
    };
    let put = dialog.put(d);
    s.modal(false);
    if let Err(why) = put {
        let typed = &dialog.edit.text_with_preedit();
        s.fail(
            "The canvas did not take what you typed",
            format!("{why}\n{typed}"),
        );
    }
}

/// Everything is being saved, maybe because the window closes: put what is
/// typed so far on the board too. The dialog stays, as the person may go on.
/// What the board does not take is told, with the reason.
pub fn keep(s: &mut Shell) -> Result<(), String> {
    let d = state_mut(s);
    let Some(mut dialog) = d.dialog.take() else {
        return Ok(());
    };
    let put = dialog.put(d);
    let typed = dialog.edit.text_with_preedit().into_owned();
    d.dialog = Some(dialog);
    put.map_err(|why| format!("\"{typed}\" is still in the open dialog. {why}"))
}

fn edge<'a>(d: &'a mut Canvases, id: &str) -> Option<&'a mut Edge> {
    d.board.edges.iter_mut().find(|e| e.id == id)
}

fn edit(s: &mut Shell) -> Option<&mut TextEdit> {
    Some(&mut state_mut(s).dialog.as_mut()?.edit)
}

fn save(s: &mut Shell, tx: &mut Tx) {
    let d = state_mut(s);
    let Some(mut dialog) = d.dialog.take() else {
        return;
    };
    let put = dialog.put(d);
    if put.is_ok() && !dialog.is_blocked() {
        s.modal(false);
        return;
    }
    if let Err(why) = put {
        dialog.refused = Some(why);
        tx.focus_when_shown(FIELD, true);
    }
    d.dialog = Some(dialog);
}

fn card<'a>(d: &'a mut Canvases, id: &str) -> Option<&'a mut Node> {
    d.board.nodes.iter_mut().find(|n| n.id == id)
}

/// Put a new card in the middle of what is seen, selected alone. Returns its
/// id.
fn add(d: &mut Canvases, new: New) -> String {
    let [w, h] = d.area.unwrap_or_default();
    let mut middle = d.camera.to_board([w / 2.0, h / 2.0]);
    // It would hide the one that was added just before.
    while has_card_at(d, middle) {
        middle = middle.map(|v| v + STEP);
    }
    let id = new_id();
    d.selected = Picked::card(&id);
    d.board.nodes.push(new_card(new, middle, id.clone()));
    id
}

/// Whether a card has its middle here, or so near that it could not be seen
/// under another one.
fn has_card_at(d: &Canvases, middle: [f64; 2]) -> bool {
    let mut cards = d.board.nodes.iter().filter(|n| !board::is_group(n));
    cards.any(|n| {
        let [x, y] = Rect::of(n).middle();
        (x - middle[0]).abs() < STEP / 2.0 && (y - middle[1]).abs() < STEP / 2.0
    })
}

/// An empty label is none.
fn relabel(edge: &mut Edge, label: &str) {
    edge.label = Some(label.trim().to_owned()).filter(|l| !l.is_empty());
}

impl Dialog {
    /// A new card with nothing on it is not added, and an object is chosen
    /// from the list.
    fn is_blocked(&self) -> bool {
        match self.ask {
            Ask::NewText | Ask::Link => self.edit.text_with_preedit().trim().is_empty(),
            Ask::Object => true,
            Ask::Text(_) | Ask::Label(_) => false,
        }
    }

    /// Put what is typed on the board, if it is not there yet.
    fn put(&mut self, d: &mut Canvases) -> Result<(), &'static str> {
        let typed = self.edit.text_with_preedit().into_owned();
        if self.is_blocked() || typed == self.kept {
            return Ok(());
        }
        match &self.ask {
            Ask::Object => {}
            Ask::NewText => self.put_card(d, New::Text(typed.clone())),
            Ask::Link => {
                let url = cards::address(&typed).ok_or(NO_ADDRESS)?;
                self.put_card(d, New::Link(url));
            }
            Ask::Text(id) => match card(d, id) {
                Some(card) => card.text = Some(typed.clone()),
                // It was deleted elsewhere, but the text is still wanted.
                None => self.put_card(d, New::Text(typed.clone())),
            },
            Ask::Label(id) => relabel(edge(d, id).ok_or(NO_EDGE)?, &typed),
        }
        self.kept = typed;
        d.touched = true;
        Ok(())
    }

    fn put_card(&mut self, d: &mut Canvases, new: New) {
        let id = self.card.clone().unwrap_or_default();
        match card(d, &id) {
            // As large as a new one with this on it.
            Some(card) => *card = new_card(new, Rect::of(card).middle(), card.id.clone()),
            None => self.card = Some(add(d, new)),
        }
    }

    /// The board as if [`Dialog::put`] was never called.
    fn undo(self, d: &mut Canvases) {
        if self.kept == self.before {
            return;
        }
        if let Some(id) = &self.card {
            board::remove(&mut d.board, &Picked::card(id));
            d.selected.keep_in(&d.board);
        } else if let Ask::Text(id) = &self.ask
            && let Some(card) = card(d, id)
        {
            card.text = Some(self.before);
        } else if let Ask::Label(id) = &self.ask
            && let Some(edge) = edge(d, id)
        {
            relabel(edge, &self.before);
        }
        d.touched = true;
    }
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(dialog) = &state(s).dialog else {
        return;
    };
    let k = &cx.kit();
    let mut buttons = vec![
        widgets::secondary("Cancel")
            .on_press(|s: &mut Shell| cancel(s))
            .build(k)
            .key("data-canvas-cancel"),
    ];
    let (title, body) = match &dialog.ask {
        Ask::NewText => ("Add text", text_field(k, dialog)),
        Ask::Text(_) => ("Edit text", text_field(k, dialog)),
        Ask::Object => ("Add an object", object_field(s, k, dialog)),
        Ask::Link => ("Add link", link_field(k, dialog)),
        Ask::Label(_) => ("Edge label", label_field(k, dialog)),
    };
    let does = match &dialog.ask {
        Ask::NewText | Ask::Link => Some("Add"),
        Ask::Text(_) | Ask::Label(_) => Some("Save"),
        Ask::Object => None,
    };
    buttons.extend(does.map(|does| {
        widgets::primary(does)
            .disabled(dialog.is_blocked())
            .on_press(save)
            .build(k)
            .key("data-canvas-save")
    }));
    widgets::dialog(KEY, title)
        .width(500.0)
        .child(body)
        .footer(widgets::footer(k, "", buttons))
        .on_close(|s: &mut Shell| cancel(s))
        .build(k, layer);
}

fn text_field(k: &Kit, dialog: &Dialog) -> El {
    const LABEL: &str = "Text of the card (Markdown)";
    let area = TextArea::new(&dialog.edit)
        .label(LABEL)
        .placeholder("Markdown")
        .rows(8)
        .auto_grow(8, 16)
        .width(None)
        .return_inserts_newline(true)
        .on_edit_opt(edit)
        .on_submit(save)
        .build(k)
        .key(FIELD);
    field(k, LABEL, area)
}

fn line_field(k: &Kit, dialog: &Dialog, label: &str, placeholder: &str) -> El {
    let line = TextInput::new(&dialog.edit)
        .autocorrect(false)
        .label(label)
        .placeholder(placeholder)
        .width(None)
        .on_edit_opt(edit)
        .on_submit(save)
        .build(k)
        .key(FIELD);
    field(k, label, line)
}

fn link_field(k: &Kit, dialog: &Dialog) -> El {
    col()
        .w_full()
        .gap(10.0)
        .child(line_field(k, dialog, "Web address", "https://example.org"))
        .children(refusal(k, dialog))
}

fn refusal(k: &Kit, dialog: &Dialog) -> Option<El> {
    let why = dialog.refused?;
    Some(problem(k, why).key("refusal").role("alert").label(why))
}

fn label_field(k: &Kit, dialog: &Dialog) -> El {
    const ABOUT: &str = "A known prefixed name such as schema:author also links the two \
                         objects in the graph.";
    col()
        .w_full()
        .gap(14.0)
        .child(quiet(k, ABOUT))
        .child(line_field(k, dialog, "Label of the edge", "Label"))
        .children(refusal(k, dialog))
}

fn object_field(s: &Shell, k: &Kit, dialog: &Dialog) -> El {
    let list = List {
        key: FIELD,
        label: "Search objects",
        placeholder: "Search objects…",
        search: &dialog.search,
        choices: objects(s, &dialog.search.query()),
        current: None,
        note: None,
        empty: "Nothing matches.",
        acts: Acts {
            search: |s| Some(&mut state_mut(s).dialog.as_mut()?.search),
            choose: |s, uuid, _| {
                let d = state_mut(s);
                add(d, New::Object(uuid.to_owned()));
                d.touched = true;
                super::read_notes(s);
                close(s);
            },
            cancel: |s, _| close(s),
        },
    };
    col()
        .w_full()
        .gap(12.0)
        .child(quiet(k, "Choose the note or object the card shows."))
        .child(list.build(k))
}

/// What a card can show: every object but the views and this canvas. Titles
/// that begin with `query` come first, then those with it in the title, type
/// or folder.
fn objects(s: &Shell, query: &str) -> Vec<Choice> {
    let query = query.to_lowercase();
    let own = state(s).uuid.as_deref();
    let all = s.objects().iter();
    let all = all.filter(|o| o.object_type != ObjectType::View && Some(&*o.uuid) != own);
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for object in all {
        let title = object.title.to_lowercase();
        if title.starts_with(&query) {
            first.push(object);
        } else {
            let kind = object.object_type.as_str().to_lowercase();
            let folder = object.virtual_path.as_deref().unwrap_or_default();
            if [title, kind, folder.to_lowercase()]
                .iter()
                .any(|part| part.contains(&query))
            {
                rest.push(object);
            }
        }
    }
    let found = first.into_iter().chain(rest).take(MOST);
    found
        .map(|o| Choice {
            hint: o.virtual_path.clone(),
            icon: Some(s.objects().icon(&o.uuid)),
            ..Choice::new(o.uuid.clone(), s.objects().label(&o.uuid))
        })
        .collect()
}
