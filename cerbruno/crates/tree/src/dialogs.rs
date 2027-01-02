//! The dialogs that ask for a name or a folder: move, rename and new folder.

use cerbo_core::object::{self, ObjectType};
use cerbo_core::tree;
use cerbo_core::vault::validate_virtual_path;
use cerbruno_shell::{How, Lane, Shell, Target, widgets};
use rune::{Cx, El, Key, KeyEvent, Side, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, KitCx, PopupItem, PopupList, TextInput};

use crate::model;
use crate::moves;
use crate::rows;
use crate::state::{self, Reveal, Tree};
use crate::writes;

const FIELD: &str = "tree-dialog-field";
const SUGGESTIONS: usize = 8;

/// The open dialog of this crate, if any.
#[derive(Default)]
pub struct Dialogs(Option<Asking>);

struct Asking {
    ask: Ask,
    edit: TextEdit,
    /// The list of folders under a path field.
    list: bool,
    at: Option<usize>,
    /// The person did something with the text, so what is wrong with it may be
    /// told: "New folder here" starts with "box/", which is not yet a folder.
    touched: bool,
    /// The word that the keyboard had not finished at the last look.
    unfinished: Option<String>,
    /// What the vault answered.
    error: Option<String>,
    busy: bool,
}

#[derive(Clone, PartialEq)]
enum Ask {
    Move {
        uuid: String,
        title: String,
        from: String,
    },
    RenameFolder(String),
    MoveFolder(String),
    NewFolder,
    RenamePage {
        uuid: String,
        title: String,
    },
    RenameObject {
        uuid: String,
        kind: &'static str,
    },
}

/// The words of a dialog.
struct Words {
    title: String,
    field: &'static str,
    placeholder: &'static str,
    hint: &'static str,
    yes: &'static str,
    busy: &'static str,
}

impl Ask {
    fn is_path(&self) -> bool {
        matches!(self, Ask::Move { .. } | Ask::MoveFolder(_) | Ask::NewFolder)
    }

    fn words(&self) -> Words {
        let words = |title: &str, field, placeholder, hint, yes, busy| Words {
            title: title.to_owned(),
            field,
            placeholder,
            hint,
            yes,
            busy,
        };
        let rename = "↵ to rename   esc to close";
        match self {
            Ask::Move { .. } => words(
                "Move Page",
                "Move to (empty = root)",
                "notes/rust",
                "↵ to move   esc to close",
                "Move",
                "Moving…",
            ),
            Ask::RenameFolder(_) => words(
                "Rename Folder",
                "New name",
                "folder name",
                rename,
                "Rename",
                "Renaming…",
            ),
            Ask::MoveFolder(_) => words(
                "Move Folder",
                "Move to (empty = root)",
                "notes/rust",
                "↵ to move   esc to close",
                "Move",
                "Moving…",
            ),
            Ask::NewFolder => words(
                "New Folder",
                "Folder path",
                "notes/rust",
                "↵ to create   esc to close",
                "Create",
                "Creating…",
            ),
            Ask::RenamePage { .. } => words(
                "Rename Page",
                "New Title",
                "Enter new title...",
                rename,
                "",
                "Renaming…",
            ),
            Ask::RenameObject { kind, .. } => {
                let title = format!("Rename {kind}");
                words(&title, "Name", "name", rename, "Rename", "Renaming…")
            }
        }
    }
}

impl Asking {
    fn typed(&self) -> String {
        self.edit.text_with_preedit().trim().to_owned()
    }

    /// What is wrong with the text, before anything is tried.
    fn wrong(&self) -> Option<String> {
        let typed = &self.typed();
        let path = |path: &str| validate_virtual_path(path).err().map(|e| e.to_string());
        match &self.ask {
            Ask::Move { .. } | Ask::NewFolder => path(typed),
            Ask::MoveFolder(old) if model::is_under(typed, old) => {
                Some("a folder cannot be in itself".to_owned())
            }
            Ask::MoveFolder(old) => path(&model::join(typed, name_of(old))),
            Ask::RenamePage { .. } => None,
            _ if typed.is_empty() => Some("name must not be empty".to_owned()),
            Ask::RenameFolder(old) => path(&model::join(model::parent_path(old), typed)),
            Ask::RenameObject { .. } => None,
        }
    }

    fn can_go(&self) -> bool {
        let needed = matches!(self.ask, Ask::NewFolder | Ask::RenamePage { .. });
        !self.busy && self.wrong().is_none() && !(needed && self.typed().is_empty())
    }
}

/// Folders that start with the text, without the text itself.
fn suggestions(s: &Shell, typed: &str) -> Vec<String> {
    if typed.is_empty() {
        return Vec::new();
    }
    let start = typed.to_lowercase();
    let layout = &s.get::<Tree>().layout;
    let all = model::folder_paths(state::in_tree(s).into_iter(), layout);
    all.into_iter()
        .filter(|p| p != typed && p.to_lowercase().starts_with(&start))
        .take(SUGGESTIONS)
        .collect()
}

fn show(s: &mut Shell, ask: Ask, edit: TextEdit, tx: &mut Tx) {
    s.close_dialogs(tx);
    s.get_mut::<Dialogs>().0 = Some(Asking {
        ask,
        edit,
        list: false,
        at: None,
        touched: false,
        unfinished: None,
        error: None,
        busy: false,
    });
    s.modal(true);
    tx.focus_when_shown(FIELD, true);
}

pub fn close(s: &mut Shell) {
    if s.get_mut::<Dialogs>().0.take().is_some() {
        s.modal(false);
    }
}

fn selected(text: &str) -> TextEdit {
    let mut edit = TextEdit::new(text);
    edit.set_selection(0, text.len());
    edit
}

/// The object of a row, or the object itself when `id` is its uuid.
fn uuid_of(s: &Shell, id: &str) -> String {
    let row = s.get::<Tree>().row(id);
    let uuid = row.and_then(|r| r.item.uuid());
    uuid.unwrap_or(id).to_owned()
}

pub fn move_object(s: &mut Shell, id: &str, tx: &mut Tx) {
    let uuid = uuid_of(s, id);
    let Some(entry) = s.objects().entry(&uuid) else {
        return;
    };
    let from = entry.virtual_path.clone().unwrap_or_default();
    let edit = selected(&from);
    let title = s.objects().label(&uuid).to_owned();
    show(s, Ask::Move { uuid, title, from }, edit, tx);
}

/// The last part of the path of a folder.
fn name_of(path: &str) -> &str {
    &path[path.rfind('/').map_or(0, |i| i + 1)..]
}

pub fn rename_folder(s: &mut Shell, path: &str, tx: &mut Tx) {
    let edit = selected(name_of(path));
    show(s, Ask::RenameFolder(path.to_owned()), edit, tx);
}

pub fn move_folder(s: &mut Shell, path: &str, tx: &mut Tx) {
    let edit = selected(model::parent_path(path));
    show(s, Ask::MoveFolder(path.to_owned()), edit, tx);
}

/// `inside` is the folder the new one starts in.
pub fn new_folder(s: &mut Shell, inside: Option<&str>, tx: &mut Tx) {
    let start = inside.map(|path| format!("{path}/")).unwrap_or_default();
    let mut edit = TextEdit::new(start.clone());
    edit.set_caret(start.len());
    show(s, Ask::NewFolder, edit, tx);
}

/// The dialog for a new title: of a page, or of an object without one.
pub fn rename_object(s: &mut Shell, id: &str, tx: &mut Tx) {
    let uuid = uuid_of(s, id);
    let Some(entry) = s.objects().entry(&uuid) else {
        return;
    };
    let title = entry.title.clone();
    let ask = if entry.has_page {
        Ask::RenamePage {
            uuid,
            title: title.clone(),
        }
    } else {
        let kind = if entry.object_type == ObjectType::View {
            "View"
        } else {
            rows::type_name(entry)
        };
        Ask::RenameObject { uuid, kind }
    };
    show(s, ask, selected(&title), tx);
}

fn submit(s: &mut Shell, tx: &mut Tx) {
    let Some(asking) = s.get::<Dialogs>().0.as_ref().filter(|a| a.can_go()) else {
        if let Some(asking) = &mut s.get_mut::<Dialogs>().0 {
            asking.touched = true;
        }
        return;
    };
    let typed = asking.typed().to_owned();
    match asking.ask.clone() {
        Ask::Move { uuid, from, .. } => {
            if typed == from {
                return close(s);
            }
            working(s);
            let to = (!typed.is_empty()).then_some(typed);
            let moved = uuid.clone();
            writes::write(
                s,
                move |vault| object::object_move(&vault.ctx_for(&uuid), &uuid, to),
                move |s, done, _| {
                    if answered(s, done).is_some() {
                        s.get_mut::<Tree>().reveal = Some(Reveal::Object(moved));
                    }
                },
            );
        }
        Ask::RenameFolder(old) => {
            let new = model::join(model::parent_path(&old), &typed);
            change_path(s, old, new);
        }
        Ask::MoveFolder(old) => {
            let new = model::join(&typed, name_of(&old));
            change_path(s, old, new);
        }
        Ask::NewFolder => {
            working(s);
            let made = typed.clone();
            writes::write(
                s,
                move |vault| tree::folder_create(&vault.ctx(), &typed),
                move |s, done, _| {
                    if answered(s, done).is_some() {
                        // It is shown open, whatever was closed before.
                        let tree = s.get_mut::<Tree>();
                        tree.closed.remove(&made);
                        tree.reveal = Some(Reveal::Folder(made));
                    }
                },
            );
        }
        Ask::RenamePage { uuid, title } => {
            if typed == title {
                return close(s);
            }
            // The title is a line of the page: what is typed there comes first.
            working(s);
            s.after_flush_or(
                move |s, _| rename(s, uuid, typed, true),
                |s, _| {
                    if let Some(asking) = &mut s.get_mut::<Dialogs>().0 {
                        asking.busy = false;
                    }
                },
                tx,
            );
        }
        Ask::RenameObject { uuid, .. } => {
            let same = s.objects().entry(&uuid).is_some_and(|e| e.title == typed);
            if same {
                return close(s);
            }
            working(s);
            rename(s, uuid, typed, false);
        }
    }
}

fn change_path(s: &mut Shell, old: String, new: String) {
    if new == old {
        return close(s);
    }
    working(s);
    moves::rename_folder(s, old, new, |s, done| {
        answered(s, done);
    });
}

fn rename(s: &mut Shell, uuid: String, title: String, open: bool) {
    let renamed = uuid.clone();
    writes::write(
        s,
        move |vault| object::object_rename(&vault.ctx_for(&uuid), &uuid, &title),
        move |s, done, tx| {
            if done.is_err() {
                answered(s, done);
                return;
            }
            // The title is in the text of the page too. The dialog keeps the
            // keys until the page has it, or the next letter would look like a
            // change against that of another program.
            s.doc_look_at_disk(tx);
            s.spawn_vault(
                Lane::Files,
                |_, _| {},
                move |s, (), tx| {
                    answered(s, done);
                    if open {
                        s.open(Target::object(renamed), How::Push, tx);
                    }
                },
            );
        },
    );
}

fn working(s: &mut Shell) {
    if let Some(asking) = &mut s.get_mut::<Dialogs>().0 {
        asking.busy = true;
        asking.error = None;
    }
}

/// Close the dialog, or show in it why it failed. The person may have closed it
/// meanwhile and opened another one, which stays.
fn answered<T>(s: &mut Shell, done: Result<T, String>) -> Option<T> {
    let asking = s.get_mut::<Dialogs>().0.as_mut().filter(|a| a.busy);
    match done {
        Ok(done) => {
            if asking.is_some() {
                close(s);
            }
            Some(done)
        }
        Err(e) => {
            match asking {
                Some(asking) => {
                    asking.busy = false;
                    asking.error = Some(e);
                }
                None => s.fail("It could not be changed", e),
            }
            None
        }
    }
}

fn choose(s: &mut Shell, path: &str, tx: &mut Tx) {
    if let Some(asking) = &mut s.get_mut::<Dialogs>().0 {
        asking.edit = TextEdit::new(path);
        asking.edit.set_caret(path.len());
        asking.list = false;
        asking.at = None;
        asking.touched = true;
    }
    tx.focus(FIELD, true);
}

fn key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(asking) = &s.get::<Dialogs>().0 else {
        return false;
    };
    let found = if asking.list {
        suggestions(s, &asking.typed())
    } else {
        Vec::new()
    };
    let at = asking.at;
    let mut walk = |to: usize| {
        if let Some(asking) = &mut s.get_mut::<Dialogs>().0 {
            asking.at = Some(to);
        }
    };
    let last = found.len().saturating_sub(1);
    match ev.key {
        Key::Down if !found.is_empty() => walk(at.map_or(0, |i| (i + 1) % found.len())),
        Key::Up if !found.is_empty() => {
            walk(at.and_then(|i| i.checked_sub(1)).unwrap_or(last));
        }
        Key::Tab if !found.is_empty() && !ev.mods.shift => {
            choose(s, &found[at.unwrap_or(0).min(last)], tx);
        }
        Key::Enter => match at.and_then(|i| found.get(i)) {
            Some(path) => choose(s, path, tx),
            None => submit(s, tx),
        },
        Key::Escape if !found.is_empty() => {
            if let Some(asking) = &mut s.get_mut::<Dialogs>().0 {
                asking.list = false;
                asking.at = None;
            }
        }
        _ => return false,
    }
    true
}

fn changed(s: &mut Shell, _: &mut Tx) {
    if let Some(asking) = &mut s.get_mut::<Dialogs>().0 {
        asking.list = asking.ask.is_path();
        asking.at = None;
        asking.touched = true;
        asking.error = None;
    }
}

/// Rune does not tell about a word that the keyboard has not finished.
pub fn tick(s: &mut Shell, tx: &mut Tx) -> bool {
    let Some(asking) = &mut s.get_mut::<Dialogs>().0 else {
        return false;
    };
    let word = asking.edit.preedit().map(|(word, _)| word.to_owned());
    if word == asking.unfinished {
        return false;
    }
    let typed = word.is_some();
    asking.unfinished = word;
    if typed {
        changed(s, tx);
    }
    typed
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(asking) = &s.get::<Dialogs>().0 else {
        return;
    };
    let k = &cx.kit();
    let mut words = asking.ask.words();
    if words.yes.is_empty() && k.touch_controls() {
        // Without a button only Enter would do it.
        words.yes = "Rename";
    }
    let wrong = asking.wrong().filter(|_| asking.touched);
    let input = TextInput::new(&asking.edit)
        .autocorrect(false)
        .label(words.field)
        .placeholder(words.placeholder)
        .width(None)
        .on_edit_opt(|s: &mut Shell| s.get_mut::<Dialogs>().0.as_mut().map(|a| &mut a.edit))
        .on_change(changed)
        .on_key_preview(key)
        .build(k)
        .key(FIELD)
        .grow(1.0)
        .min_w(0.0);
    let mut line = row().w_full().gap(4.0).center_y();
    if let Ask::RenameFolder(old) = &asking.ask {
        let parent = model::parent_path(old);
        if !parent.is_empty() {
            // In the type of the field, so that both stand on one line.
            let parent = text(format!("{parent}/")).font(k.ty.ui_compact);
            line = line.child(parent.color(k.c.text_muted).nowrap());
        }
    }
    let mut field = col()
        .w_full()
        .gap(6.0)
        .child(
            text(words.field)
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .a11y_hidden(),
        )
        .child(line.child(input));
    if let Some(wrong) = wrong {
        field = field.child(red(k, wrong));
    } else if let Some(hint) = hint(asking) {
        field = field.child(quiet(k, hint).wrap());
    }
    let body = col()
        .w_full()
        .gap(14.0)
        .children(facts(k, &asking.ask))
        .child(field)
        .children(asking.error.clone().map(|e| red(k, e)));

    let mut buttons = Vec::new();
    if !words.yes.is_empty() {
        let label = if asking.busy { words.busy } else { words.yes };
        buttons.push(
            widgets::primary(label)
                .disabled(!asking.can_go())
                .on_press(submit)
                .build(k)
                .key("tree-dialog-yes"),
        );
    } else if asking.busy {
        buttons.push(quiet(k, words.busy.to_owned()));
    }
    widgets::dialog("tree-dialog", words.title)
        .child(body)
        .footer(widgets::footer(k, words.hint, buttons))
        .on_close(close)
        .build(k, layer);

    if asking.list {
        let found = suggestions(s, &asking.typed());
        if !found.is_empty() {
            PopupList::new("tree-folders", FIELD)
                .label("Folders")
                .open(true)
                .side(Side::Bottom)
                // As wide as the field, also in a narrow window.
                .width((widgets::room(cx).0 - 70.0).min(522.0))
                .active(asking.at)
                .items(found.into_iter().map(|p| PopupItem::new(p.clone(), p)))
                .on_choose(|s: &mut Shell, path: &str, tx: &mut Tx| choose(s, path, tx))
                .build(k, layer);
        }
    }
}

fn hint(asking: &Asking) -> Option<String> {
    match &asking.ask {
        Ask::NewFolder => {
            Some("The folder stays in the sidebar while empty, until you delete it.".to_owned())
        }
        Ask::RenameFolder(old) => {
            let new = model::join(model::parent_path(old), &asking.typed());
            (new != *old).then(|| format!("Every page under {old} moves to {new}."))
        }
        _ => None,
    }
}

/// What the dialog is about, above its field.
fn facts(k: &Kit, ask: &Ask) -> Option<El> {
    let lines = match ask {
        Ask::Move { title, from, .. } => {
            let from = if from.is_empty() { "(root)" } else { from };
            vec![("Page:", title.as_str()), ("Now in:", from)]
        }
        Ask::RenameFolder(path) | Ask::MoveFolder(path) => vec![("Folder:", path.as_str())],
        Ask::RenamePage { title, .. } => vec![("Current Title:", title.as_str())],
        _ => return None,
    };
    let line = |(at, (name, value)): (usize, (&str, &str))| {
        row()
            .key(format!("tree-dialog-fact-{at}"))
            .w_full()
            .gap(6.0)
            .items_baseline()
            .child(quiet(k, name.to_owned()).nowrap())
            .child(
                text(value.to_owned())
                    .font(k.ty.ui)
                    .color(k.c.text_base)
                    .truncate(),
            )
    };
    Some(
        col()
            .w_full()
            .gap(4.0)
            .children(lines.into_iter().enumerate().map(line)),
    )
}

fn quiet(k: &Kit, line: String) -> El {
    text(line).font(k.ty.small).color(k.c.text_muted)
}

fn red(k: &Kit, line: String) -> El {
    text(line).font(k.ty.small).color(k.c.danger.fg).wrap()
}
