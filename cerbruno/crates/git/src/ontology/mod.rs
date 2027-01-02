//! The viewer of an ontology: its classes as a tree, its properties, and a
//! card of the one that is selected.

mod add_type;
mod card;
mod model;
mod view;

use std::collections::HashSet;

use cerbo_core::object::ObjectType;
use cerbo_core::ontology::{self, OntologyData};
use cerbo_core::semantic::IndexOptions;
use cerbruno_shell::{Event, Lane, Shell, Target, Viewer};
use rune::{TextEdit, Tx};
use rune_kit::SelectState;

pub use add_type::{Adding, close, flush, overlay};
use model::{Line, Node, Usage};

/// The list of classes and properties.
const LIST: &str = "ontology-list";
/// How long "Copied" is shown, in seconds.
const COPIED: f64 = 1.5;

pub const VIEWER: Viewer = Viewer {
    id: "ontology",
    fits: |s, target| shown(s, target).map(|_| 10),
    view: view::view,
    header: Some(view::header),
    tabs: &["links", "agent", "history"],
};

/// What the viewer knows of one ontology.
#[derive(Default)]
pub struct Ontology {
    uuid: String,
    /// How wide the viewer is, 0 until that is known.
    width: f32,
    /// `None` until it is read.
    data: Option<OntologyData>,
    error: String,
    usage: Usage,
    /// Files changed since the last read.
    old: bool,
    reading: bool,
    /// All classes, and what is on screen of them.
    tree: Vec<Node>,
    lines: Vec<Line>,
    query: TextEdit,
    /// The query `lines` are for.
    arranged_for: String,
    /// The keys of the open places in the tree.
    open: HashSet<String>,
    properties_open: bool,
    selected: Option<String>,
    /// In a narrow viewer, whether the card covers the tree.
    card_open: bool,
    copied_until: Option<f64>,
    adding: Option<add_type::AddType>,
    /// The list of parents in that dialog. It is asked for even when the dialog
    /// is gone.
    parents: SelectState,
}

fn state(s: &mut Shell) -> &mut Ontology {
    s.get_mut::<Ontology>()
}

/// The ontology a target shows.
fn shown<'t>(s: &Shell, target: &'t Target) -> Option<&'t str> {
    let uuid = target.uuid()?;
    let is_ontology = |o: &cerbo_core::object::ObjectEntry| o.object_type == ObjectType::Ontology;
    s.objects()
        .entry(uuid)
        .is_some_and(is_ontology)
        .then_some(uuid)
}

impl Ontology {
    fn arrange(&mut self) {
        let Some(data) = &self.data else {
            return;
        };
        let query = self.query.text_with_preedit().into_owned();
        self.lines = model::lines(data, &self.tree, &query, &self.open, self.properties_open);
        self.arranged_for = query;
    }
}

pub fn on_event(s: &mut Shell, event: &Event) {
    match event {
        Event::VaultOpened | Event::VaultClosing => {
            s.insert(Adding::default());
            s.insert(Ontology::default());
        }
        Event::ObjectsChanged | Event::FilesChanged(_) => state(s).old = true,
        _ => {}
    }
}

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    add_type::send_waiting(s);
    let Some(uuid) = shown(s, s.target()).map(str::to_owned) else {
        return false;
    };
    if state(s).uuid != uuid {
        close(s, tx);
        // It is told only when it changes.
        let width = state(s).width;
        s.insert(Ontology {
            uuid,
            width,
            old: true,
            properties_open: true,
            ..Ontology::default()
        });
    }
    let ontology = state(s);
    // Rune does not tell about a word that the keyboard has not finished.
    if ontology.data.is_some() && ontology.query.text_with_preedit() != ontology.arranged_for {
        ontology.arrange();
        return true;
    }
    // What is typed into the dialog is about the list as it is.
    if ontology.old && !ontology.reading && ontology.adding.is_none() {
        read(s, None);
        return true;
    }
    match ontology.copied_until {
        Some(until) if clock >= until => {
            ontology.copied_until = None;
            true
        }
        Some(until) => {
            tx.wake_at(until);
            false
        }
        None => false,
    }
}

/// Read the files, then select `new`, a class that was just added.
fn read(s: &mut Shell, new: Option<String>) {
    let ontology = state(s);
    (ontology.old, ontology.reading) = (false, true);
    let uuid = ontology.uuid.clone();
    let asked = uuid.clone();
    s.spawn_vault(
        Lane::Files,
        move |_, vault| ontology::read(&vault.ctx_for(&asked), &asked),
        move |s, data, tx| {
            let ontology = state(s);
            if ontology.uuid != uuid {
                return;
            }
            ontology.reading = false;
            match data {
                Ok(data) => ontology.show(data),
                Err(e) => {
                    ontology.error = e;
                    return;
                }
            }
            if let Some(new) = new {
                select(s, &new, tx);
            }
            count_pages(s);
        },
    );
}

impl Ontology {
    fn show(&mut self, data: OntologyData) {
        self.tree = model::tree(&data);
        if self.data.is_none() {
            self.open = model::first_open(&self.tree, data.vocabulary.classes.len());
        }
        let gone = |iri: &String| model::card(&data, iri, &self.usage).is_none();
        if self.selected.as_ref().is_some_and(gone) {
            self.selected = None;
        }
        self.data = Some(data);
        self.error.clear();
        self.arrange();
    }
}

/// Without the index the cards show no pages; that is no reason to complain.
fn count_pages(s: &mut Shell) {
    let uuid = state(s).uuid.clone();
    let asked = uuid.clone();
    s.spawn_vault(
        Lane::Index,
        move |_, vault| ontology::usage(&vault.index_ctx(), &asked, IndexOptions::default()),
        move |s, usage, _| {
            let ontology = state(s);
            if let Ok(usage) = usage
                && ontology.uuid == uuid
            {
                ontology.usage = usage;
            }
        },
    );
}

/// Show the card of a term, and its place in the tree.
fn select(s: &mut Shell, iri: &str, tx: &mut Tx) {
    let ontology = state(s);
    ontology.selected = Some(iri.to_owned());
    ontology.card_open = true;
    ontology.copied_until = None;
    ontology
        .open
        .extend(model::above(&ontology.tree, iri).unwrap_or_default());
    ontology.arrange();
    let is_it = |line: &&Line| match line {
        Line::Class(class) => !class.external && class.iri == iri,
        Line::Property { iri: property, .. } => property == iri,
        _ => false,
    };
    if let Some(line) = ontology.lines.iter().find(is_it) {
        tx.scroll_into_view_in(LIST, line.key());
    }
}

fn toggle(s: &mut Shell, key: &str) {
    let ontology = state(s);
    if !ontology.open.remove(key) {
        ontology.open.insert(key.to_owned());
    }
    ontology.arrange();
}
