//! Temporary objects: an agent makes them, and they are gone when Cerbo closes
//! unless the person saves them into the vault.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::rpc::{Call, TemporaryChange};
use cerbo_core::{CerboContext, temporary};
use cerbruno_backend::{Backend, Notice, no_panic};
use cerbruno_shell::{
    Colors, Confirm, How, Lane, Part, Place, QuitCheck, Shell, Target, Temporary, Toast, Width,
    icons, widgets,
};
use rune::{Cx, El, PointerPress, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx, Menu, MenuItem, context_menu};

use crate::remove::in_sentence;
use crate::state::{self, Reveal};
use crate::writes;

pub const BAR: Part = Part {
    place: Place::AboveMain,
    order: 10,
    when: |s| open(s).is_some(),
    view: bar,
};

/// The colour behind the object. A view that fills itself covers it.
pub const GROUND: Part = Part {
    place: Place::AboveMain,
    order: 0,
    when: |s| open(s).is_some(),
    view: |_, cx, _| {
        el().key("tree-temporary-ground")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(cx.kit().ext::<Colors>().temporary.bg)
    },
};

pub const SECTION: Part = Part {
    place: Place::Sidebar,
    order: 20,
    when: |s| !s.facts().temporary.is_empty(),
    view: section,
};

pub const QUIT: QuitCheck = QuitCheck {
    applies: |s| s.get::<Temporaries>().unsaved().next().is_some(),
    view: quit,
};

#[derive(Default)]
pub struct Temporaries {
    /// Made by an agent just now: each opens once it is in the list.
    made: Vec<String>,
    /// The deleted one that was open. Both the answer of the daemon and its
    /// event tell about it, and only one of them may go back.
    left: Option<String>,
    /// The one that the person discarded here last.
    discarded: Option<String>,
    /// Being written into the vault.
    saving: Option<String>,
    /// The object whose menu is open, and where a right click opened it.
    menu: Option<(String, Option<PointerPress>)>,
    /// Those of all vaults, for the question before the app quits.
    everywhere: Vec<Unsaved>,
}

struct Unsaved {
    vault: String,
    /// The name of the vault when it is not the open one.
    elsewhere: Option<String>,
    uuid: String,
    title: String,
    kind: ObjectType,
    /// The person saved it from the question.
    saved: bool,
    error: Option<String>,
}

impl Temporaries {
    fn unsaved(&self) -> impl Iterator<Item = &Unsaved> {
        self.everywhere.iter().filter(|u| !u.saved)
    }
}

/// The open object, if it is temporary.
fn open(s: &Shell) -> Option<&Temporary> {
    let uuid = s.target().uuid()?;
    s.facts().temporary.iter().find(|t| t.uuid == uuid)
}

/// The daemon told about a temporary object of some vault.
pub fn changed(s: &mut Shell, vault: &str, uuid: &str, change: TemporaryChange, tx: &mut Tx) {
    list_everywhere(s);
    if s.vault().is_none_or(|v| v.id != vault) {
        return;
    }
    match change {
        TemporaryChange::Created => {
            s.get_mut::<Temporaries>().made.push(uuid.to_owned());
        }
        // The folder of these is not watched, so nobody else tells the page.
        TemporaryChange::Changed => {
            let notice = Notice::FilesChanged {
                vault: vault.to_owned(),
                uuids: vec![uuid.to_owned()],
            };
            s.spawn(Lane::Free, move |b| b.notify(notice), |_, (), _| {});
        }
        TemporaryChange::Saved => {}
        TemporaryChange::Removed => {
            let ours = s.get::<Temporaries>().discarded.as_deref() == Some(uuid);
            if !ours && s.target().uuid() == Some(uuid) {
                let title = format!("“{}” is gone", s.objects().label(uuid));
                s.toast(Toast {
                    title,
                    detail: "This temporary object was discarded elsewhere.".to_owned(),
                    ..Toast::default()
                });
            }
            leave(s, uuid, tx);
        }
    }
    s.reload_objects();
}

/// Go from a deleted object to the one before it, or to the first page.
fn leave(s: &mut Shell, uuid: &str, tx: &mut Tx) {
    let left = &mut s.get_mut::<Temporaries>().left;
    let again = left.replace(uuid.to_owned()).as_deref() == Some(uuid);
    if again || s.target().uuid() != Some(uuid) {
        return;
    }
    s.doc_discard(tx);
    if s.can_go_back() {
        s.go_back(tx);
    } else {
        let first = state::first(s, uuid);
        s.open(first, How::Replace, tx);
    }
}

/// The list of objects was read.
pub fn listed(s: &mut Shell, tx: &mut Tx) {
    let objects = s.objects();
    let found = objects.iter().filter(|o| objects.is_temporary(&o.uuid));
    let fact = |o: &ObjectEntry| Temporary {
        uuid: o.uuid.clone(),
        title: objects.label(&o.uuid).to_owned(),
        kind: o.object_type,
    };
    let list = found.map(fact).collect();
    s.facts_mut().temporary = list;
    // In the order they were made, so the last one stays open.
    let made = std::mem::take(&mut s.get_mut::<Temporaries>().made);
    let (here, later) = made.into_iter().partition(|u| s.objects().is_temporary(u));
    s.get_mut::<Temporaries>().made = later;
    let here: Vec<String> = here;
    for uuid in here {
        s.open(Target::object(uuid), How::Push, tx);
    }
}

/// Look for temporary objects in every vault.
pub fn list_everywhere(s: &mut Shell) {
    s.spawn(Lane::Files, everywhere, |s, found, _| {
        let here = s.vault().map(|v| v.id.clone());
        let state = s.get_mut::<Temporaries>();
        let saved = std::mem::take(&mut state.everywhere);
        // Those saved from the question stay in it.
        let saved = saved.into_iter().filter(|u| u.saved);
        state.everywhere = found.into_iter().chain(saved).collect();
        for unsaved in &mut state.everywhere {
            if Some(&unsaved.vault) == here.as_ref() {
                unsaved.elsewhere = None;
            }
        }
    });
}

fn everywhere(backend: &Backend) -> Vec<Unsaved> {
    let cache = &backend.dirs().cache_dir;
    let mut found = Vec::new();
    // A vault that cannot be read shows no objects either.
    for vault in backend.vaults().unwrap_or_default() {
        let store = CerboContext {
            config_dir: temporary::root(cache, &vault.id),
            cache_dir: cache.clone(),
        };
        for entry in temporary::list(&store).unwrap_or_default() {
            found.push(Unsaved {
                vault: vault.id.clone(),
                elsewhere: Some(vault.name.clone()),
                uuid: entry.uuid,
                title: entry.title,
                kind: entry.object_type,
                saved: false,
                error: None,
            });
        }
    }
    found
}

/// Put the object into its vault, with what is typed in it now.
fn save(
    s: &mut Shell,
    vault: String,
    uuid: String,
    then: impl FnOnce(&mut Shell, Result<(), String>, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    let write = move |s: &mut Shell, tx: &mut Tx| {
        match &s.get::<Temporaries>().saving {
            // Pressed twice.
            Some(running) if *running == uuid => return,
            // Another one that was asked for just now comes first.
            Some(_) => return save(s, vault, uuid, then, tx),
            None => {}
        }
        s.get_mut::<Temporaries>().saving = Some(uuid.clone());
        writes::start(s, move |s| {
            let object = uuid.clone();
            let done = writes::ending(s, move |s, done, tx| {
                s.get_mut::<Temporaries>().saving = None;
                if done.is_ok() {
                    state::reveal(s, Reveal::Object(uuid), tx);
                }
                then(s, done, tx);
            });
            // What is typed while the files move is saved where they are then.
            let hold = s.hold_saves("temporary");
            let call = move |b: &Backend| {
                let _hold = hold;
                no_panic(|| {
                    let saved = b.daemon().call(Call::TemporarySave { vault, object });
                    saved.map(drop).map_err(|e| e.message)
                })
            };
            s.spawn(Lane::Daemon, call, done);
        });
    };
    s.after_flush(write, tx);
}

fn save_here(s: &mut Shell, uuid: &str, tx: &mut Tx) {
    let Some(vault) = s.vault().map(|v| v.id.clone()) else {
        return;
    };
    let tell = |s: &mut Shell, done: Result<(), String>, _: &mut Tx| {
        list_everywhere(s);
        if let Err(e) = done {
            s.fail("Could not save to the vault", e);
        }
    };
    save(s, vault, uuid.to_owned(), tell, tx);
}

pub fn ask_discard(s: &mut Shell, uuid: &str, tx: &mut Tx) {
    let title = s.objects().label(uuid);
    let ask = Confirm {
        title: "Discard temporary object?".to_owned(),
        text: format!(
            "“{title}” is deleted at once. It was never in your vault, so it cannot be restored."
        ),
        yes: "Discard".to_owned(),
        danger: true,
    };
    let uuid = uuid.to_owned();
    s.close_dialogs(tx);
    s.confirm(ask, move |s, _| discard(s, uuid));
}

fn discard(s: &mut Shell, uuid: String) {
    let object = uuid.clone();
    s.get_mut::<Temporaries>().discarded = Some(uuid.clone());
    s.spawn_vault(
        Lane::Daemon,
        move |backend, vault| {
            let vault = vault.id.clone();
            backend
                .daemon()
                .call(Call::TemporaryDiscard { vault, object })
        },
        move |s, done, tx| match done {
            Ok(_) => {
                leave(s, &uuid, tx);
                s.reload_objects();
                list_everywhere(s);
            }
            Err(e) => {
                s.get_mut::<Temporaries>().discarded = None;
                s.fail("Could not discard", e.message);
            }
        },
    );
}

/// "note", "database"
fn kind_name(kind: ObjectType) -> String {
    in_sentence(kind.label())
}

fn bar(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = &cx.kit();
    let Some(object) = open(s) else {
        return el();
    };
    let look = k.ext::<Colors>().temporary;
    let saving = s.get::<Temporaries>().saving.is_some();
    let (kept, gone) = (object.uuid.clone(), object.uuid.clone());
    let discard = widgets::secondary("Discard")
        .disabled(saving)
        .on_press(move |s: &mut Shell, tx: &mut Tx| ask_discard(s, &gone, tx));
    let save = widgets::primary(if saving { "Saving…" } else { "Save to Vault" })
        .disabled(saving)
        .on_press(move |s: &mut Shell, tx: &mut Tx| save_here(s, &kept, tx));
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(
            text(format!("Temporary {}", kind_name(object.kind)))
                .font(k.ty.ui_medium)
                .color(look.fg),
        )
        .child(
            text("It is not in your vault and is deleted when Cerbo closes.")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        );
    let mark = icon(&icons::HOURGLASS, 16.0).color(look.fg).a11y_hidden();
    let discard = discard.build(k).key("tree-temporary-discard");
    let save = save.build(k).key("tree-temporary-save");
    let bar = if k.touch_controls() && s.width() == Width::Narrow {
        // Beside the buttons the words have no room there.
        let words = row().w_full().gap(12.0).center_y().child(mark).child(words);
        let buttons = row().w_full().gap(12.0).child(el().grow(1.0));
        col().child(words).child(buttons.child(discard).child(save))
    } else {
        row()
            .center_y()
            .child(mark)
            .child(words)
            .child(discard)
            .child(save)
    };
    bar.key("tree-temporary-bar")
        .role("status")
        .label(format!("Temporary {}", kind_name(object.kind)))
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .fill(look.bar)
        .border_sides([0.0, 0.0, 1.0, 0.0], look.border)
}

fn section(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = &cx.kit();
    let (_, height) = widgets::room(cx);
    let list = &s.facts().temporary;
    let head = row()
        .w_full()
        .h(24.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .child(
            icon(&icons::HOURGLASS, 12.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(text("Temporary").font(k.ty.small).color(k.c.text_muted));
    let rows = col()
        .w_full()
        .children(list.iter().map(|t| line(s, t, k, layer)));
    let rows = col()
        .key("tree-temporary-rows")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(rows);
    let section = col()
        .key("tree-temporary")
        .role("region")
        .label("Temporary")
        .w_full()
        .max_h(height * 0.4)
        .child(head)
        .child(rows);
    let Some((uuid, Some(at))) = &s.get::<Temporaries>().menu else {
        return section;
    };
    let anchor = el()
        .key("tree-temporary-at")
        .absolute(0.0, 0.0)
        .size(0.0, 0.0);
    let menu = context_menu("tree-temporary-menu", anchor, Some(*at));
    section.child(filled(menu, uuid).build(k, layer))
}

fn line(s: &Shell, object: &Temporary, k: &Kit, layer: &mut Vec<El>) -> El {
    let accent = k.ext::<Colors>().accent;
    let (opened, pressed, more) = (
        object.uuid.clone(),
        object.uuid.clone(),
        object.uuid.clone(),
    );
    let name = format!("Actions for {}", object.title);
    let more = IconButton::new(&icons::ELLIPSIS)
        .variant(IconButtonVariant::Ghost)
        .label(name.clone())
        .help(name)
        .side(widgets::target(k, 20.0))
        .on_press(move |s: &mut Shell| {
            s.get_mut::<Temporaries>().menu = Some((more.clone(), None));
        })
        .build(k);
    let here = Some((object.uuid.clone(), None));
    let menu = Menu::new(format!("tree-temporary-menu-{}", object.uuid))
        .trigger(more)
        .open(s.get::<Temporaries>().menu == here);
    let more = filled(menu, &object.uuid).build(k, layer);
    let mut line = row()
        .key(format!("tree-temporary-{}", object.uuid))
        .role("button")
        .label(object.title.clone())
        .w_full()
        .h(widgets::target(k, 28.0))
        .pl(12.0)
        .pr(4.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.sm)
        .hover_fill(accent)
        .focusable(true)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            s.open(Target::object(opened.clone()), How::Push, tx);
        })
        .on_secondary_press(move |s: &mut Shell, at, _| {
            s.get_mut::<Temporaries>().menu = Some((pressed.clone(), Some(at)));
        })
        .child(
            icon(icons::of(object.kind), 16.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(
            text(object.title.clone())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(more);
    if s.target().uuid() == Some(&object.uuid) {
        line = line.fill(accent);
    }
    line
}

fn filled(menu: Menu, uuid: &str) -> Menu {
    let item = |label: &str, icon, act: fn(&mut Shell, &str, &mut Tx)| {
        let uuid = uuid.to_owned();
        MenuItem::new(label)
            .icon(icon)
            .on_select_tx(move |s: &mut Shell, tx| {
                s.get_mut::<Temporaries>().menu = None;
                act(s, &uuid, tx);
            })
    };
    menu.label("Temporary object")
        .min_width(180.0)
        .item(item("Open", &icons::FILE_TEXT, |s, uuid, tx| {
            s.open(Target::object(uuid), How::Push, tx);
        }))
        .item(item("Save to Vault", &icons::SAVE, save_here))
        .item(item("Discard", &icons::TRASH2, ask_discard).danger(true))
        .on_close(|s: &mut Shell| s.get_mut::<Temporaries>().menu = None)
}

/// What the question before quitting says about them.
fn quit(s: &Shell, cx: &mut Cx<Shell>) -> El {
    let k = &cx.kit();
    let look = k.ext::<Colors>().temporary;
    let state = s.get::<Temporaries>();
    let note = match state.unsaved().count() {
        0 => String::new(),
        1 => "One temporary object was not saved and will be deleted:".to_owned(),
        n => format!("{n} temporary objects were not saved and will be deleted:"),
    };
    let rows = state.everywhere.iter().map(|u| quit_line(u, state, k));
    let list = col()
        .key("tree-quit-list")
        .w_full()
        .max_h(240.0)
        .radius(k.radius.md)
        .border(1.0, look.border)
        .fill(look.bg)
        .scroll(ScrollSpec::default())
        .child(col().w_full().px(10.0).py(6.0).gap(6.0).children(rows));
    let mut whole = col().key("tree-quit").w_full().gap(8.0);
    if !note.is_empty() {
        whole = whole.child(text(note).font(k.ty.ui).color(k.c.text_base).wrap());
    }
    whole.child(list)
}

fn quit_line(object: &Unsaved, state: &Temporaries, k: &Kit) -> El {
    let title = if object.title.is_empty() {
        "Untitled"
    } else {
        &object.title
    };
    let mut kind = object.kind.label().to_owned();
    if let Some(vault) = &object.elsewhere {
        kind = format!("{kind} · {vault}");
    }
    let small = |words: String, ink| text(words).font(k.ty.small).color(ink);
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(
            text(title.to_owned())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .truncate(),
        )
        .child(small(kind, k.c.text_muted).truncate())
        .children(object.error.clone().map(|e| small(e, k.c.danger.fg).wrap()));
    let end = if object.saved {
        row()
            .gap(4.0)
            .center_y()
            .child(
                icon(&icons::CHECK, 14.0)
                    .color(k.c.icon_muted)
                    .a11y_hidden(),
            )
            .child(small("Saved".to_owned(), k.c.text_muted))
    } else {
        let label = if state.saving.as_ref() == Some(&object.uuid) {
            "Saving…"
        } else {
            "Save to Vault"
        };
        let (vault, uuid) = (object.vault.clone(), object.uuid.clone());
        widgets::secondary(label)
            .disabled(state.saving.is_some())
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                save_from_question(s, vault.clone(), uuid.clone(), tx);
            })
            .build(k)
            .key(format!("tree-quit-save-{}", object.uuid))
    };
    row()
        .key(format!("tree-quit-{}", object.uuid))
        .role("listitem")
        .label(title.to_owned())
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            icon(icons::of(object.kind), 16.0)
                .color(k.ext::<Colors>().temporary.fg)
                .a11y_hidden(),
        )
        .child(words)
        .child(end)
}

fn save_from_question(s: &mut Shell, vault: String, uuid: String, tx: &mut Tx) {
    let saved = uuid.clone();
    let mark = move |s: &mut Shell, done: Result<(), String>, _: &mut Tx| {
        let all = &mut s.get_mut::<Temporaries>().everywhere;
        if let Some(object) = all.iter_mut().find(|u| u.uuid == saved) {
            object.saved = done.is_ok();
            object.error = done.err();
        }
    };
    save(s, vault, uuid, mark, tx);
}
