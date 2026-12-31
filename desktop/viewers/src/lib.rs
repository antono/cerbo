//! Canvas, database and ontology.

mod camera;
mod canvas;
mod database;
mod header;
mod ontology;

use adw::prelude::*;
use cerbo_ui::{Area, AreaCx, AreaId, MainView, Slot};

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    cerbo_ui::style::add(include_str!("viewers.css"));
    let canvas = canvas::CanvasView::new(&cx);
    let database = database::DatabaseView::new(&cx);
    let ontology = ontology::OntologyView::new(&cx);
    // No message is the viewers' own: they follow the state.
    Area::new(AreaId::Viewers, |_| {})
        .part(Slot::Main(MainView::Database), database.widget())
        .part(Slot::Main(MainView::Canvas), canvas.widget())
        .part(Slot::Main(MainView::Ontology), ontology.widget())
        .keep(canvas)
        .keep(database)
        .keep(ontology)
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
