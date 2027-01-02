//! The sidebar: the objects of the vault in their folders, its views, the
//! trash and the temporary objects.

mod actions;
mod create;
mod dialogs;
mod menus;
mod model;
mod moves;
mod remove;
mod reveal;
mod rows;
mod scroll;
mod state;
mod switcher;
mod temporary;
mod trash;
mod views;
mod writes;

use cerbo_core::rpc;
use cerbruno_shell::{Event, Part, Place, Plugin, Shell, Side, Target};
use rune::Tx;

use crate::state::{Reveal, Tree};

pub static PLUGIN: Plugin = Plugin {
    name: "tree",
    init: |s| {
        reset(s);
        s.insert(dialogs::Dialogs::default());
        s.insert(writes::Writes::default());
        s.insert(scroll::Scroll::default());
        s.services_mut().quit_checks.push(temporary::QUIT);
    },
    actions: actions::ACTIONS,
    parts: &[
        Part {
            place: Place::Sidebar,
            order: 10,
            when: |s| s.vault().is_some(),
            view: switcher::view,
        },
        temporary::SECTION,
        Part {
            place: Place::Sidebar,
            order: 30,
            when: |_| true,
            view: rows::view,
        },
        temporary::GROUND,
        temporary::BAR,
        trash::BUTTON,
    ],
    viewers: &[trash::VIEWER],
    overlay: Some(|s, cx, layer| {
        scroll::drawn(s);
        reveal::overlay(s, cx, layer);
        dialogs::overlay(s, cx, layer);
    }),
    on_event: Some(on_event),
    tick: Some(tick),
    flush: Some(writes::flush),
    ..Plugin::EMPTY
};

/// Nothing of the vault that was open stays.
fn reset(s: &mut Shell) {
    s.insert(Tree::default());
    s.insert(switcher::Switcher::default());
    s.insert(create::Fresh::default());
    s.insert(trash::Trash::default());
    s.insert(temporary::Temporaries::default());
    s.insert(reveal::Out::default());
    let facts = s.facts_mut();
    facts.tree_order.clear();
    facts.temporary.clear();
    facts.trash = 0;
}

fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    writes::tick(s, clock, tx);
    state::tick(s, clock, tx);
    trash::tick(s, clock, tx) | dialogs::tick(s, tx)
}

fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::VaultClosing => {
            dialogs::close(s);
            reset(s);
            scroll::reset(s);
        }
        Event::VaultOpened => {
            reset(s);
            state::opened(s);
            temporary::listed(s, tx);
            temporary::list_everywhere(s);
            trash::load(s);
        }
        Event::ObjectsChanged => {
            state::load(s);
            temporary::listed(s, tx);
            create::listed(s, tx);
            remove::leave_deleted(s, tx);
            trash::count_soon(s, tx);
        }
        Event::FilesChanged(uuids) => {
            if state::shows_one_of(s, uuids) {
                state::load(s);
            }
            trash::count_soon(s, tx);
        }
        Event::Focused(true) => trash::load(s),
        Event::Opened(target) => {
            if let Some(uuid) = target.uuid() {
                state::reveal(s, Reveal::Object(uuid.to_owned()), tx);
            }
            if *target == Target::Trash {
                trash::load(s);
            }
            create::opened(s, target, tx);
        }
        Event::Daemon(rpc::Event::TemporaryChanged {
            vault,
            object,
            change,
        }) => temporary::changed(s, vault, object, *change, tx),
        Event::CloseDialogs => dialogs::close(s),
        Event::ShowView(uuid) => {
            s.show_panel(Side::Tree, true);
            state::show_view(s, Some(uuid.clone()), tx);
        }
        Event::NewObject { kind, folder } => create::object(s, *kind, folder.clone(), tx),
        Event::RenameObject(uuid) => dialogs::rename_object(s, uuid, tx),
        Event::DeleteObject(uuid) => remove::ask(s, uuid, tx),
        _ => {}
    }
}
