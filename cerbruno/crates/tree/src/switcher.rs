//! Above the tree: which view the sidebar shows, and which types of objects.

use cerbo_core::object::ObjectType;
use cerbruno_shell::{Shell, icons, widgets};
use rune::{Cx, El, Tx, col, row, text};
use rune_kit::{
    IconButton, IconButtonVariant, Kit, KitCx, Menu, MenuItem, MenuState, Select, SelectAppearance,
    SelectOption, SelectState,
};

use crate::actions;
use crate::remove;
use crate::state::{self, Tree};

#[derive(Default)]
pub struct Switcher {
    list: SelectState,
    menu: MenuState,
    filter: MenuState,
}

/// Stands for all notes until the list of views is read.
const ALL_NOTES: &str = "all-notes";

pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = &cx.kit();
    let tree = s.get::<Tree>();
    let mut line = row()
        .w_full()
        .gap(2.0)
        .center_y()
        .child(select(s, tree, k, layer).grow(1.0).min_w(0.0));
    if tree.view.as_ref().is_none_or(|v| v.error.is_some()) {
        line = line.child(filter(s, k, layer));
    }
    if let Some(open) = &tree.view {
        line = line.child(view_menu(s, &open.title, k, layer));
    }
    let error = tree.view.as_ref().and_then(|v| v.error.clone());
    let error = error.map(|why| {
        let said = "This view could not be loaded.";
        let line = |words: String| {
            text(words)
                .key("tree-view-error")
                .font(k.ty.small)
                .color(k.c.danger.fg)
                .px(8.0)
        };
        if k.touch_controls() {
            // A finger cannot ask for the help.
            line(format!("{said} {why}")).wrap_anywhere()
        } else {
            line(said.to_owned()).help(why)
        }
    });
    col().w_full().gap(4.0).child(line).children(error)
}

fn select(s: &Shell, tree: &Tree, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut options: Vec<SelectOption> = Vec::new();
    if !tree.views.iter().any(|v| v.default) {
        options.push(SelectOption::new(ALL_NOTES, "All notes"));
    }
    let views = tree.views.iter();
    options.extend(views.map(|v| SelectOption::new(v.uuid.clone(), v.title.clone())));
    let default = tree.views.iter().find(|v| v.default).map(|v| &*v.uuid);
    let chosen = tree.view.as_ref().map(|v| &*v.uuid);
    Select::options("tree-views", options)
        .label("Sidebar view")
        .help("Sidebar view")
        .appearance(SelectAppearance::Field)
        .fill()
        .match_trigger_width()
        .current(chosen.or(default).or(Some(ALL_NOTES)))
        .open_state(&s.get::<Switcher>().list, |s: &mut Shell| {
            &mut s.get_mut::<Switcher>().list
        })
        // An agent may have added or removed a view.
        .on_toggle(state::load)
        .on_choose(|s: &mut Shell, id: &str, tx: &mut Tx| {
            let chosen = (id != ALL_NOTES).then(|| id.to_owned());
            state::show_view(s, chosen, tx);
        })
        .build(k, layer)
}

fn trigger(icon: &'static rune::Icon, label: String, help: &str, k: &Kit) -> IconButton {
    IconButton::new(icon)
        .variant(IconButtonVariant::Ghost)
        .label(label)
        .help(help)
        .side(widgets::target(k, 28.0))
}

fn view_menu(s: &Shell, title: &str, k: &Kit, layer: &mut Vec<El>) -> El {
    let label = format!("View menu: {title}");
    let button = trigger(&icons::ELLIPSIS, label, "View menu", k);
    Menu::new("tree-view-menu")
        .label("View menu")
        .trigger(button.build(k))
        .open_state(&s.get::<Switcher>().menu, |s: &mut Shell| {
            &mut s.get_mut::<Switcher>().menu
        })
        .min_width(180.0)
        .item(
            MenuItem::new("Rename view")
                .icon(&icons::PENCIL)
                .on_select_tx(actions::rename_view),
        )
        .item(
            MenuItem::new("Delete view")
                .icon(&icons::TRASH2)
                .danger(true)
                .on_select_tx(remove::ask_view),
        )
        .build(k, layer)
}

/// The types the vault has, in the order all lists of types have.
fn present(s: &Shell) -> Vec<ObjectType> {
    let objects = state::in_tree(s);
    let has = |kind: &ObjectType| objects.iter().any(|o| o.object_type == *kind);
    ObjectType::ALL.into_iter().filter(has).collect()
}

fn plural(kind: ObjectType) -> &'static str {
    match kind {
        ObjectType::Note => "Notes",
        ObjectType::Attachment => "Attachments",
        ObjectType::View => "Views",
        ObjectType::Ontology => "Ontologies",
        ObjectType::Database => "Databases",
        ObjectType::Memory => "Agent memories",
        ObjectType::Canvas => "Canvases",
    }
}

fn filter(s: &Shell, k: &Kit, layer: &mut Vec<El>) -> El {
    let hidden = state::hidden_types(s);
    let types = present(s);
    let filtering = types.iter().any(|t| hidden.contains(t.as_str()));
    let ink = if filtering {
        k.c.icon_accent
    } else {
        k.c.icon_muted
    };
    let label = "Show types";
    let button = trigger(&icons::LIST_FILTER, label.to_owned(), label, k)
        .skin_with(move |skin| skin.icon(ink));
    let menu = Menu::new("tree-filter")
        .label("Show types")
        .trigger(button.build(k))
        .open_state(&s.get::<Switcher>().filter, |s: &mut Shell| {
            &mut s.get_mut::<Switcher>().filter
        })
        .min_width(180.0);
    types
        .into_iter()
        .fold(menu, |menu, kind| {
            let shown = !hidden.contains(kind.as_str());
            menu.item(
                MenuItem::new(plural(kind))
                    .key(kind.as_str())
                    .checked(shown)
                    .close_on_select(false)
                    .on_select_tx(move |s: &mut Shell, tx| set_shown(s, kind, !shown, tx)),
            )
        })
        .build(k, layer)
}

fn set_shown(s: &mut Shell, kind: ObjectType, shown: bool, tx: &mut Tx) {
    let mut hidden = state::hidden_types(s);
    if shown {
        hidden.remove(kind.as_str());
    } else {
        hidden.insert(kind.as_str().to_owned());
    }
    let mut hidden: Vec<String> = hidden.into_iter().collect();
    hidden.sort();
    state::set_hidden_types(s, hidden, tx);
}
