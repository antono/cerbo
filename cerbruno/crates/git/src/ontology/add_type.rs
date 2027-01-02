//! A new class in a vocabulary the vault owns.

use cerbo_core::ontology;
use cerbo_core::prefix_map::PrefixMap;
use cerbruno_backend::{VaultSession, no_panic};
use cerbruno_shell::{Flush, Lane, Shell, widgets};
use rune::{Cx, El, TextEdit, Tx, col};
use rune_kit::{
    Field, KitCx, Select, SelectAppearance, SelectOption, SelectState, TextArea, TextInput,
};

use super::{Ontology, model, read, state};
use crate::ui;

const NAME: &str = "ontology-type-name";
/// The choice without a parent; no IRI is empty.
const NONE: &str = "";

#[derive(Default)]
pub struct AddType {
    name: TextEdit,
    label: TextEdit,
    comment: TextEdit,
    parent: String,
    saving: bool,
    error: String,
}

/// What the person gave.
struct Given {
    name: String,
    label: String,
    comment: String,
    parent: String,
}

/// The types on their way into the files.
#[derive(Default)]
pub struct Adding {
    /// Each with its ontology, until git is done with the files.
    waiting: Vec<(String, Given)>,
    running: usize,
}

fn dialog(s: &mut Shell) -> Option<&mut AddType> {
    state(s).adding.as_mut()
}

pub fn open(s: &mut Shell, tx: &mut Tx) {
    s.close_dialogs(tx);
    let ontology = state(s);
    let Some(data) = &ontology.data else {
        return;
    };
    let is_class = |iri: &String| data.vocabulary.classes.iter().any(|c| c.iri == *iri);
    let parent = ontology.selected.clone().filter(is_class);
    ontology.adding = Some(AddType {
        parent: parent.unwrap_or_default(),
        ..AddType::default()
    });
    ontology.parents = SelectState::default();
    s.modal(true);
    tx.focus_when_shown(NAME, true);
}

pub fn close(s: &mut Shell, _: &mut Tx) {
    if state(s).adding.take().is_some() {
        s.modal(false);
    }
}

fn save(s: &mut Shell, _: &mut Tx) {
    let uuid = state(s).uuid.clone();
    let Some(adding) = dialog(s) else {
        return;
    };
    let given = Given {
        name: adding.name.text_with_preedit().trim().to_owned(),
        label: adding.label.text_with_preedit().trim().to_owned(),
        comment: adding.comment.text_with_preedit().trim().to_owned(),
        parent: adding.parent.clone(),
    };
    if adding.saving || model::wrong_name(&given.name).is_some() {
        return;
    }
    adding.saving = true;
    adding.error.clear();
    s.get_mut::<Adding>().waiting.push((uuid, given));
    send_waiting(s);
}

/// Git may be working with the files; then the end of that wakes the window.
pub fn send_waiting(s: &mut Shell) {
    if s.saves_held() {
        return;
    }
    for (uuid, given) in std::mem::take(&mut s.get_mut::<Adding>().waiting) {
        send(s, uuid, given);
    }
}

fn send(s: &mut Shell, uuid: String, given: Given) {
    s.get_mut::<Adding>().running += 1;
    let of = uuid.clone();
    s.spawn_vault(
        Lane::Files,
        // Leaving waits for the answer, so there must be one.
        move |_, vault| no_panic(|| add(vault, &of, &given)),
        move |s, added, tx| {
            let adding = s.get_mut::<Adding>();
            adding.running = adding.running.saturating_sub(1);
            if added.is_ok() {
                s.written(tx);
            }
            // The dialog may be closed by now, or open again for another type.
            let shown = state(s).uuid == uuid;
            let asked = dialog(s).filter(|adding| shown && adding.saving);
            match (added, asked) {
                (Ok(iri), Some(_)) => {
                    close(s, tx);
                    read(s, Some(iri));
                }
                (Ok(_), None) => state(s).old = true,
                (Err(e), Some(adding)) => {
                    adding.saving = false;
                    adding.error = e;
                }
                (Err(e), None) => s.fail("Could not add the type", e),
            }
        },
    );
}

pub fn flush(s: &mut Shell, _: &mut Tx) -> Flush {
    send_waiting(s);
    let adding = s.get::<Adding>();
    if adding.waiting.is_empty() && adding.running == 0 {
        Flush::Clean
    } else {
        Flush::Saving
    }
}

/// The IRI of the new class of the ontology `uuid`.
fn add(vault: &VaultSession, uuid: &str, given: &Given) -> Result<String, String> {
    let ctx = vault.ctx();
    let map = PrefixMap::load(&ctx.config_dir)?;
    let of = |(prefix, entry): (&String, &cerbo_core::prefix_map::PrefixEntry)| {
        (entry.ontology.as_deref() == Some(uuid)).then(|| prefix.clone())
    };
    let prefix =
        map.prefixes.iter().find_map(of).ok_or(
            "this ontology has no prefix in the vault's map, so types cannot be added to it",
        )?;
    let some = |text: &'_ String| Some(text.clone()).filter(|t| !t.is_empty());
    let added = ontology::add_type(
        &ctx,
        &prefix,
        &given.name,
        some(&given.label).as_deref(),
        some(&given.comment).as_deref(),
        some(&given.parent).as_deref(),
    )?;
    if added["existing"] == true {
        let name = &given.name;
        return Err(format!("{name} is already a type of this vocabulary"));
    }
    Ok(added["iri"].as_str().unwrap_or_default().to_owned())
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let ontology = s.get::<Ontology>();
    let (Some(adding), Some(data)) = (&ontology.adding, &ontology.data) else {
        return;
    };
    let k = cx.kit();
    let typed = adding.name.text_with_preedit();
    let typed = typed.trim();
    let wrong = model::wrong_name(typed);
    let name = TextInput::new(&adding.name)
        .autocorrect(false)
        .label("Name")
        .placeholder("Recipe")
        .disabled(adding.saving)
        .on_edit_opt(|s: &mut Shell| Some(&mut dialog(s)?.name))
        .on_submit(save);
    let label = TextInput::new(&adding.label)
        .autocorrect(false)
        .label("Label")
        .placeholder(if typed.is_empty() { "Optional" } else { typed })
        .disabled(adding.saving)
        .on_edit_opt(|s: &mut Shell| Some(&mut dialog(s)?.label))
        .on_submit(save);
    let comment = TextArea::new(&adding.comment)
        .label("Description")
        .placeholder("Optional")
        .rows(2)
        .width(None)
        .disabled(adding.saving)
        .on_edit_opt(|s: &mut Shell| Some(&mut dialog(s)?.comment))
        .on_submit(save)
        .build(&k)
        .key("ontology-type-comment");
    let classes = model::classes(data).into_iter();
    let options = [SelectOption::new(NONE, "None")];
    let options = options
        .into_iter()
        .chain(classes.map(|c| SelectOption::new(c.iri, c.name)));
    // Its list belongs above the dialog.
    let mut above = Vec::new();
    let parent = Select::options("ontology-type-parent", options)
        .current(Some(&adding.parent))
        .label("Parent type")
        .appearance(SelectAppearance::Field)
        .fill()
        .match_trigger_width()
        .open_state(&ontology.parents, |s: &mut Shell| &mut state(s).parents)
        .on_choose(|s: &mut Shell, iri: &str, _: &mut Tx| {
            if let Some(adding) = dialog(s) {
                adding.parent = iri.to_owned();
            }
        })
        .build(&k, &mut above);
    let field = |name: &str, control: El| Field::new().label(name).control(control).build(&k);
    let mut body = col()
        .w_full()
        .gap(12.0)
        .child(ui::field(&k, "Name", NAME, name))
        .child(ui::field(&k, "Label", "ontology-type-label", label))
        .child(field("Description", comment).key("ontology-type-comment-field"))
        .child(field("Parent", parent).key("ontology-type-parent-field"));
    if let Some(why) = wrong.filter(|_| !adding.name.text_with_preedit().is_empty()) {
        body = body.child(ui::error(&k, why).key("ontology-type-wrong"));
    }
    if !adding.error.is_empty() {
        body = body.child(ui::error(&k, adding.error.clone()).key("ontology-type-error"));
    }
    let buttons = [
        widgets::secondary("Cancel")
            .on_press(close)
            .build(&k)
            .key("ontology-type-cancel"),
        widgets::primary("Add")
            .disabled(adding.saving || wrong.is_some())
            .on_press(save)
            .build(&k)
            .key("ontology-type-add"),
    ];
    widgets::dialog("ontology-type", "Add type")
        .width(460.0)
        .child(body)
        .body_scrollable(true)
        .footer(widgets::footer(&k, "esc to cancel", buttons))
        .on_close_tx(close)
        .build(&k, layer);
    layer.append(&mut above);
}
