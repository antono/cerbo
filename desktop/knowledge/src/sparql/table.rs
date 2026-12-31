//! The rows of a SELECT.

use super::result::Cell;
use crate::dialog::escape;
use gtk::prelude::*;
use gtk::{gio, glib, pango};
use std::rc::Rc;

/// One column per variable, in the order of the query. `open` gets the uuid of
/// a page whose link is pressed.
pub fn build(columns: &[String], rows: Vec<Vec<Cell>>, open: impl Fn(String) + 'static) -> gtk::ColumnView {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let rows: Vec<_> = rows.into_iter().map(glib::BoxedAnyObject::new).collect();
    store.extend_from_slice(&rows);
    let table = gtk::ColumnView::builder()
        .name("sparql-table")
        .model(&gtk::NoSelection::new(Some(store)))
        .show_row_separators(true)
        .css_classes(["data-table"])
        .build();
    table.update_property(&[gtk::accessible::Property::Label("Results")]);
    let open: Rc<dyn Fn(String)> = Rc::new(open);
    for (index, title) in columns.iter().enumerate() {
        let column = gtk::ColumnViewColumn::builder()
            .title(title)
            .factory(&cells(index, &open))
            .resizable(true)
            .expand(true)
            .build();
        table.append_column(&column);
    }
    table
}

fn cells(index: usize, open: &Rc<dyn Fn(String)>) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let open = Rc::clone(open);
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let label = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::End)
            .width_chars(12)
            .max_width_chars(48)
            .build();
        let open = Rc::clone(&open);
        // The address of the link is the page's uuid; no browser gets it.
        label.connect_activate_link(move |_, uuid| {
            open(uuid.to_owned());
            glib::Propagation::Stop
        });
        item.set_child(Some(&label));
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let (Some(row), Some(label)) =
            (item.item().and_downcast::<glib::BoxedAnyObject>(), item.child().and_downcast::<gtk::Label>())
        else {
            return;
        };
        let row = row.borrow::<Vec<Cell>>();
        let cell = row.get(index).unwrap_or(&Cell::Unbound);
        label.set_widget_name(&match cell {
            Cell::Page { uuid, .. } => format!("sparql-link-{uuid}"),
            _ => "sparql-cell".into(),
        });
        label.set_markup(&markup(cell));
        label.set_tooltip_text(match cell {
            Cell::Page { iri, .. } | Cell::Iri { iri, .. } => Some(iri),
            // Long texts are cut in the table.
            Cell::Literal { text, .. } if text.chars().count() > 40 => Some(text),
            _ => None,
        });
    });
    factory
}

fn markup(cell: &Cell) -> String {
    match cell {
        // The label's own tooltip would be the address.
        Cell::Page { uuid, title, iri } => {
            format!("<a href=\"{uuid}\" title=\"{}\">{}</a>", escape(iri), escape(title))
        }
        Cell::Iri { text, .. } | Cell::Blank(text) => escape(text).into(),
        Cell::Literal { text, hint } if hint.is_empty() => escape(&one_line(text)).into(),
        Cell::Literal { text, hint } => {
            format!("{} <span alpha=\"60%\" size=\"smaller\">{}</span>", escape(&one_line(text)), escape(hint))
        }
        Cell::Unbound => String::new(),
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_escaped_and_hints_are_faint() {
        let literal = |text: &str, hint: &str| Cell::Literal { text: text.into(), hint: hint.into() };
        assert_eq!(markup(&literal("a < b\n& c", "")), "a &lt; b & c".replace("& c", "&amp; c"));
        assert_eq!(markup(&literal("137", "^^xsd:integer")).matches("^^xsd:integer</span>").count(), 1);
        let page = Cell::Page { uuid: "u-137".into(), title: "<Berlin>".into(), iri: "cerbo://v/u-137".into() };
        assert_eq!(markup(&page), "<a href=\"u-137\" title=\"cerbo://v/u-137\">&lt;Berlin&gt;</a>");
        assert_eq!(markup(&Cell::Unbound), "");
    }
}
