//! The bar at the top, which is also the title bar of the window.

use rune::{Cx, El, Tx, el, icon, row, text};
use rune_kit::{
    ButtonSkin, ButtonVariant, IconButton, IconButtonVariant, Kit, KitCx, Menu, MenuItem,
};

use crate::commands::{BACK, FORWARD, QUIT, RIGHT, TREE};
use crate::frame::parts;
use crate::keys::with_keys;
use crate::layout::{Side, Width};
use crate::window::BarMenu;
use crate::{Action, Colors, Event, Place, Shell, ToolbarSpot, icons, widgets};

pub(crate) const HEIGHT: f32 = 43.0;
/// With buttons for a finger, and the line below them.
const TOUCH_HEIGHT: f32 = 49.0;
/// How wide the buttons for a finger are in a narrow window. Up to eight of
/// them stand side by side in 360 points.
const TOUCH_WIDTH: f32 = 40.0;

/// How high the toolbar is.
pub fn toolbar_height(k: &Kit) -> f32 {
    if k.touch_controls() {
        TOUCH_HEIGHT
    } else {
        HEIGHT
    }
}

/// The size of a button of the toolbar, where it is not that of the kit.
fn sized(s: &Shell, k: &Kit, button: IconButton) -> IconButton {
    if k.touch_controls() && s.width() == Width::Narrow {
        button.size_px(TOUCH_WIDTH, widgets::target(k, 0.0))
    } else {
        button
    }
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = cx.kit();
    let narrow = s.width() == Width::Narrow;
    let mut start = Vec::new();
    // A narrow window has these two in the drawer of the tree.
    if !narrow {
        start.push(vault_button(s, &k));
    }
    start.push(toggle(s, &k, "Page tree", &TREE, Side::Tree).key("toggle-tree"));
    if !narrow {
        start.push(new_menu(s, &k, layer));
    }
    start.push(nav(s, &k, "Go back", &BACK).key("nav-back"));
    if !narrow {
        start.push(nav(s, &k, "Go forward", &FORWARD).key("nav-forward"));
    }
    start.extend(buttons(s, &k, |spot| match spot {
        ToolbarSpot::Start(order) => Some(order),
        _ => None,
    }));
    start.extend(parts(s, Place::ToolbarStart, cx, layer));

    let mut end = buttons(s, &k, |spot| match spot {
        ToolbarSpot::End(order) => Some(order),
        _ => None,
    });
    end.extend(parts(s, Place::ToolbarEnd, cx, layer));
    if !narrow && (RIGHT.when)(s) {
        end.push(toggle(s, &k, "Right panel", &RIGHT, Side::Right).key("toggle-right"));
    }
    end.push(more_menu(s, &k, layer));

    let close = (!s.is_mobile()).then(|| {
        [
            el().size(1.0, 20.0).ml(4.0).fill(k.c.border_base),
            close_button(&k).no_window_drag(),
        ]
    });
    row()
        .key("toolbar")
        .role("toolbar")
        .label("Window")
        .w_full()
        .h(toolbar_height(&k))
        .pl(6.0)
        .gap(2.0)
        .center_y()
        .fill(k.ext::<Colors>().sidebar)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .window_drag()
        .children(start.into_iter().map(El::no_window_drag))
        .child(el().grow(1.0))
        .children(end.into_iter().map(El::no_window_drag))
        .children(close.into_iter().flatten())
}

/// What the drawer of the tree starts with in a narrow window.
pub(crate) fn drawer_head(s: &Shell, k: &Kit, layer: &mut Vec<El>) -> El {
    row()
        .w_full()
        .gap(2.0)
        .center_y()
        .child(vault_button(s, k).shrink())
        .child(el().grow(1.0))
        .child(new_menu(s, k, layer))
}

fn vault_button(s: &Shell, k: &Kit) -> El {
    let vault = s.vault().map(|v| v.name.as_str());
    let choose = vault.is_some() || s.knows_vaults;
    let name = vault.unwrap_or(if choose { "Switch vault" } else { "Add vault" });
    let label = match vault {
        Some(name) => format!("Switch vault: {name}"),
        None => name.to_owned(),
    };
    let accent = k.ext::<Colors>().accent;
    let mut button = row()
        .key("vault-button")
        .role("button")
        .label(label.clone())
        .help(label)
        .h(widgets::target(k, 28.0))
        .px(6.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.md)
        .hover_fill(accent)
        .press_fill(k.c.pressed)
        .focusable(true)
        .on_press(choose_vault)
        .child(icon(&icons::CERBO, 16.0).a11y_hidden())
        .child(
            text(name.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .truncate()
                .max_w(224.0),
        );
    if choose {
        button = button.child(
            icon(&icons::CHEVRON_DOWN, 14.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        );
    }
    button
}

/// Show the vaults, or with none in the list the way to get one.
fn choose_vault(s: &mut Shell, tx: &mut Tx) {
    let id = if s.is_mobile() {
        "vault.new"
    } else {
        "vault.add"
    };
    let add = s.actions().find(|a| a.id == id);
    match add.filter(|_| s.vault().is_none() && !s.knows_vaults) {
        Some(add) => s.run(add, tx),
        None => s.emit(Event::ShowVaults, tx),
    }
}

fn button(s: &Shell, k: &Kit, label: String, action: &Action) -> IconButton {
    let help = with_keys(&label, action);
    let button = IconButton::new(action.icon(s))
        .variant(IconButtonVariant::Ghost)
        .label(label)
        .help(help)
        .skin(ButtonSkin::for_variant(k, ButtonVariant::Ghost).disabled_opacity(0.4));
    sized(s, k, button)
}

fn toggle(s: &Shell, k: &Kit, label: &str, action: &Action, side: Side) -> El {
    let run = action.run;
    let accent = k.ext::<Colors>().accent;
    button(s, k, label.to_owned(), action)
        .skin(ButtonSkin::for_variant(k, ButtonVariant::Ghost).pressed(accent))
        .pressed(s.panel_shown(side))
        .on_press(run)
        .build(k)
}

fn nav(s: &Shell, k: &Kit, label: &str, action: &Action) -> El {
    button(s, k, label.to_owned(), action)
        .disabled(!(action.when)(s))
        .on_press(action.run)
        .build(k)
}

/// The available actions of a spot, in their order there.
fn actions(s: &Shell, order: fn(ToolbarSpot) -> Option<i16>) -> Vec<&'static Action> {
    let mut found: Vec<(i16, &Action)> = s
        .actions()
        .filter_map(|a| Some((order(a.place?)?, a)))
        .filter(|(_, a)| (a.when)(s))
        .collect();
    found.sort_by_key(|(order, _)| *order);
    found.into_iter().map(|(_, a)| a).collect()
}

fn buttons(s: &Shell, k: &Kit, order: fn(ToolbarSpot) -> Option<i16>) -> Vec<El> {
    let actions = actions(s, order).into_iter();
    actions
        .map(|a| {
            button(s, k, (a.label)(s), a)
                .on_press(a.run)
                .build(k)
                .key(format!("action-{}", a.id))
        })
        .collect()
}

fn new_menu(s: &Shell, k: &Kit, layer: &mut Vec<El>) -> El {
    let items = actions(s, |spot| match spot {
        ToolbarSpot::NewMenu(order) => Some(order),
        _ => None,
    });
    let open = s.window.menu == Some(BarMenu::New);
    let trigger = IconButton::new(&icons::PLUS)
        .variant(IconButtonVariant::Ghost)
        .label("New")
        .help("New")
        .expanded(open)
        .disabled(items.is_empty())
        .on_press(|s: &mut Shell| s.toggle_menu(BarMenu::New))
        .build(k);
    let menu = Menu::new("new").label("New").trigger(trigger);
    items
        .into_iter()
        .fold(menu, |menu, a| menu.item(item(s, k, a)))
        .open(open && !s.is_asking())
        .min_width(220.0)
        .on_close(|s: &mut Shell| s.window.menu = None)
        .build(k, layer)
}

fn more_menu(s: &Shell, k: &Kit, layer: &mut Vec<El>) -> El {
    let unsaved = s.is_unsaved();
    let label = if unsaved {
        "More actions (unsaved changes)"
    } else {
        "More actions"
    };
    let open = s.window.menu == Some(BarMenu::More);
    let button = IconButton::new(&icons::ELLIPSIS)
        .variant(IconButtonVariant::Ghost)
        .label(label)
        .help(label)
        .expanded(open)
        .on_press(|s: &mut Shell| s.toggle_menu(BarMenu::More));
    let button = sized(s, k, button).build(k);
    let mut trigger = el().child(button);
    if unsaved {
        trigger = trigger.child(
            el().key("save-dot")
                .size(6.0, 6.0)
                .pin(None, Some(3.0), Some(3.0), None)
                .radius(3.0)
                .fill(k.c.bg_accent)
                .a11y_hidden(),
        );
    }

    let mut groups = Vec::new();
    if s.width() == Width::Narrow {
        // They have no button there.
        let hidden = [&FORWARD, &RIGHT].into_iter();
        groups.push(hidden.filter(|a| (a.when)(s)).collect());
    }
    groups.push(actions(s, |spot| match spot {
        ToolbarSpot::PageMenu(order) => Some(order),
        _ => None,
    }));
    groups.push(actions(s, |spot| match spot {
        ToolbarSpot::MoreMenu(order) => Some(order),
        _ => None,
    }));
    groups.retain(|group: &Vec<&'static Action>| !group.is_empty());

    let mut menu = Menu::new("more").label("More actions").trigger(trigger);
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            menu = menu.separator_keyed(format!("line-{i}"));
        }
        for action in group {
            menu = menu.item(item(s, k, action));
        }
    }
    menu.open(open && !s.is_asking())
        .min_width(240.0)
        .on_close(|s: &mut Shell| s.window.menu = None)
        .build(k, layer)
}

fn item(s: &Shell, k: &Kit, action: &'static Action) -> MenuItem {
    let mut item = MenuItem::new((action.label)(s))
        .key(format!("action-{}", action.id))
        .icon(action.icon(s))
        .danger(action.destructive)
        .on_select_tx(move |s: &mut Shell, tx| s.run(action, tx));
    if let Some(chord) = action.keys.first().filter(|_| !k.touch_controls()) {
        item = item.shortcut(chord.label());
    }
    item
}

fn close_button(k: &Kit) -> El {
    let colors = k.ext::<Colors>();
    let skin = ButtonSkin::for_variant(k, ButtonVariant::Ghost)
        .hover(colors.destructive)
        .pressed(colors.destructive)
        .icon_hover(colors.on_destructive)
        .icon_pressed(colors.on_destructive);
    IconButton::new(&icons::X)
        .label("Quit Cerbo")
        .help(with_keys("Quit Cerbo", &QUIT))
        .skin(skin)
        .size_px(44.0, toolbar_height(k) - 1.0)
        .on_press(QUIT.run)
        .build(k)
        .radius(0.0)
        .mb(1.0)
        .key("quit-button")
}
