//! Canvas, database and ontology.

mod camera;
mod canvas;
mod database;
mod header;

use adw::prelude::*;
use cerbo_ui::{Area, AreaCx, AreaId, MainView, Slot, empty_part};

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    cerbo_ui::style::add(include_str!("viewers.css"));
    let id = AreaId::Viewers;
    let canvas = canvas::CanvasView::new(&cx);
    let database = database::DatabaseView::new(&cx);
    Area::new(id, |msg| eprintln!("viewers: not built yet: {msg:?}"))
        .part(Slot::Main(MainView::Database), database.widget())
        .part(Slot::Main(MainView::Canvas), canvas.widget())
        .part(Slot::Main(MainView::Ontology), &empty_part(id, "ontology", "Ontology"))
        .keep(canvas)
        .keep(database)
}

/// Set or remove one class.
trait ToggleClass {
    fn class_if(&self, class: &str, on: bool);
}

impl<W: IsA<gtk::Widget>> ToggleClass for W {
    fn class_if(&self, class: &str, on: bool) {
        if on { self.add_css_class(class) } else { self.remove_css_class(class) }
    }
}
