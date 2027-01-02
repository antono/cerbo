//! Canvas, database and ontology.

mod camera;
mod database;
mod header;
mod ontology;
mod web;

use adw::prelude::*;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use cerbo_ui::{Area, AreaCx, AreaId, MainView, Slot};

thread_local! {
    static PAGE: RefCell<Option<Weak<web::canvas::CanvasView>>> = const { RefCell::new(None) };
}

/// Run a function body in the canvas's page and answer what it returns, or
/// null while there is no page. Only tests call it, through a probe.
pub fn ask_canvas(body: &str) -> serde_json::Value {
    let view = PAGE.with(|p| p.borrow().as_ref().and_then(Weak::upgrade));
    view.and_then(|v| v.page()).map_or(serde_json::Value::Null, |page| page.ask(body))
}

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    cerbo_ui::style::add(include_str!("viewers.css"));
    let canvas = web::canvas::CanvasView::new(&cx);
    PAGE.with(|p| p.replace(Some(Rc::downgrade(&canvas))));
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
