//! Choosing a class or a property by typing. A name the ontologies do not list
//! can be typed in full.

use cerbruno_shell::{Shell, icons, widgets};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Kit, Popover};

use super::dialogs::Dialog;
use super::vocabulary::{self, Term};
use super::{Databases, ask_vocabulary};
use crate::choose::{Acts, Choice, List, Search, quiet};

/// More are not drawn; typing narrows the rest down.
const SHOWN: usize = 100;
const SEARCH: &str = "data-term-search";
/// Before a name that was typed in full.
const TYPED: &str = "\ntyped:";

/// What the name is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Property,
    /// The values of a column.
    Class,
    /// The rows of a table.
    Row,
}

impl For {
    fn label(self) -> &'static str {
        match self {
            For::Property => "Property",
            For::Class | For::Row => "Class",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            For::Property => "data-term-property",
            For::Class => "data-term-class",
            For::Row => "data-term-row",
        }
    }
}

/// The list of names that is open.
pub struct Terms {
    of: For,
    search: Search,
}

const ACTS: Acts = Acts {
    search: |s| {
        s.get_mut::<Databases>()
            .terms
            .as_mut()
            .map(|t| &mut t.search)
    },
    choose,
    cancel: |s, tx| close(s, tx),
};

/// The name chosen so far. It opens the list.
pub fn field(k: &Kit, of: For, value: &str) -> El {
    let (shown, ink) = if value.is_empty() {
        ("None", k.c.text_muted)
    } else {
        (value, k.c.text_base)
    };
    row()
        .key(of.key())
        .role("button")
        .label(format!("{}: {shown}", of.label()))
        .w_full()
        .h(widgets::target(k, 36.0))
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(k.radius.sm)
        .border(1.0, k.c.border_base)
        .focusable(true)
        .child(
            text(shown.to_owned())
                .font(k.ty.ui)
                .color(ink)
                .truncate()
                .grow(1.0),
        )
        .child(icon(&icons::CHEVRONS_UP_DOWN, 14.0).color(k.c.icon_muted))
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            ask_vocabulary(s);
            s.get_mut::<Databases>().terms = Some(Terms {
                of,
                search: Search::default(),
            });
            tx.focus_when_shown(SEARCH, true);
        })
}

/// The open list, under the field it belongs to.
pub fn popup(s: &Shell, k: &Kit, layer: &mut Vec<El>) {
    let d = s.get::<Databases>();
    let Some(Terms { of, search }) = &d.terms else {
        return;
    };
    let value = value(&d.dialog, *of);
    let known = d.vocabulary.as_ref().map(|v| match of {
        For::Property => v.properties.as_slice(),
        For::Class | For::Row => v.classes.as_slice(),
    });
    let (choices, more) = choices(known.unwrap_or_default(), value, search);
    let list = List {
        key: SEARCH,
        label: of.label(),
        placeholder: match of {
            For::Property => "Find or type a property…",
            For::Class | For::Row => "Find or type a class…",
        },
        search,
        choices,
        current: Some(value).filter(|v| !v.is_empty()),
        note: known.is_none().then_some("Reading the vault's ontologies…"),
        empty: "Nothing matches.",
        acts: ACTS,
    };
    let more = (more > 0).then(|| quiet(k, &format!("{more} more: type to narrow down.")));
    Popover::new("data-terms")
        .anchor_key(of.key())
        .label(of.label())
        .padding(8.0)
        .width(if k.touch_controls() { 344.0 } else { 384.0 })
        .open(true)
        .on_close_tx(|s: &mut Shell, tx: &mut Tx| close(s, tx))
        .child(col().w_full().gap(6.0).child(list.build(k)).children(more))
        .build_overlay(k, layer);
}

/// What to choose from, and how many are left out.
fn choices(known: &[Term], value: &str, search: &Search) -> (Vec<Choice>, usize) {
    let typed = &search.query();
    let mut choices = Vec::new();
    if !value.is_empty() {
        choices.push(Choice::none());
    }
    let new = (!typed.is_empty() && !known.iter().any(|t| t.name == *typed))
        .then(|| Choice::new(format!("{TYPED}{typed}"), format!("Use “{typed}”")));
    // Enter takes a name that was typed in full, else the first that matches.
    let (first, last) = if vocabulary::is_name(typed) {
        (new, None)
    } else {
        (None, new)
    };
    let found = known
        .iter()
        .filter(|t| search.finds(&t.name) || t.label.as_ref().is_some_and(|l| search.finds(l)));
    let count = found.clone().count();
    choices.extend(first);
    choices.extend(found.take(SHOWN).map(|t| Choice {
        hint: t.label.clone(),
        ..Choice::new(&t.name, &t.name)
    }));
    choices.extend(last);
    (choices, count.saturating_sub(SHOWN))
}

fn value(dialog: &Option<Dialog>, of: For) -> &str {
    match (dialog, of) {
        (Some(Dialog::Column(column)), For::Property) => &column.property,
        (Some(Dialog::Column(column)), _) => &column.class,
        (Some(Dialog::Class(class)), _) => &class.class,
        _ => "",
    }
}

fn choose(s: &mut Shell, id: &str, tx: &mut Tx) {
    let d = s.get_mut::<Databases>();
    let Some(of) = d.terms.as_ref().map(|t| t.of) else {
        return;
    };
    let name = id.strip_prefix(TYPED).unwrap_or(id).to_owned();
    match (&mut d.dialog, of) {
        (Some(Dialog::Column(column)), For::Property) => column.property = name,
        (Some(Dialog::Column(column)), _) => column.class = name,
        (Some(Dialog::Class(class)), _) => class.class = name,
        _ => {}
    }
    close(s, tx);
}

fn close(s: &mut Shell, tx: &mut Tx) {
    if let Some(terms) = s.get_mut::<Databases>().terms.take() {
        tx.focus(terms.of.key(), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_terms_are_narrowed_by_typing() {
        let known: Vec<_> = (0..137)
            .map(|n| Term {
                name: format!("hw:T{n:03}"),
                label: (n == 136).then(|| "Turing machine".to_owned()),
            })
            .collect();
        let mut search = Search::default();
        let (all, more) = choices(&known, "", &search);
        assert_eq!((all.len(), more), (100, 37));
        search.edit.text = "turing".into();
        let ids = |search: &Search| -> Vec<_> {
            let (some, _) = choices(&known, "hw:T001", search);
            some.into_iter().map(|c| c.label).collect()
        };
        assert_eq!(ids(&search), ["None", "hw:T136", "Use “turing”"]);
        search.edit.text = "hw:T13".into();
        assert_eq!(ids(&search)[..2], ["None", "Use “hw:T13”"]);
        search.edit.text = "hw:T136".into();
        assert_eq!(ids(&search), ["None", "hw:T136"]);
    }
}
