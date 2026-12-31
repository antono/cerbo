//! What sits in the text of a page: tables, code, pictures, diagrams.

mod code;
mod fit;
mod picture;
mod table;

pub(crate) use code::CodeCard;
pub(crate) use fit::{Fit, Paint, Width};
pub(crate) use picture::{diagram_view, picture_view};
pub use table::TableGrid;
pub(crate) use table::TableLink;

use crate::context::{ImageSource, LinkTarget};
use crate::doc::Task;
use crate::unit::TableModel;
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What a reader did, for the area that shows the page.
#[derive(Debug, Clone, PartialEq)]
pub enum ViewEvent {
    Link(LinkTarget),
    /// A task box was pressed. Change the text with [`crate::toggle_task`] and
    /// set it.
    Task(Task),
    /// A double click on text, at this byte of the source.
    Edit(usize),
    Enlarge(Enlarge),
    /// A picture of an object the lists do not have.
    UnknownObject(String),
    SelectionChanged,
    /// The heading the reader is at, by index in [`crate::MarkdownView::headings`].
    Heading(Option<usize>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Enlarge {
    Image {
        source: ImageSource,
        alt: String,
    },
    /// Its Mermaid source.
    Diagram(String),
}

pub type OnEvent = Rc<dyn Fn(ViewEvent)>;

/// What the widgets of one page share with it.
pub struct Env {
    pub on: OnEvent,
    /// The width of the text column.
    pub width: Cell<i32>,
    /// The text size against the platform's normal one.
    pub factor: Cell<f64>,
    pub chat: bool,
    /// The page shows the address of a link itself, so tables need no tooltips
    /// for it.
    pub addresses: bool,
    /// To measure again when the text size changes.
    pub paints: RefCell<Vec<glib::WeakRef<Paint>>>,
}

impl Env {
    pub fn new(on: OnEvent, width: i32, chat: bool) -> Self {
        Self { on, width: Cell::new(width), factor: Cell::new(1.0), chat, addresses: false, paints: RefCell::default() }
    }

    pub fn set_factor(&self, factor: f64) {
        self.factor.set(factor);
        self.paints.borrow().iter().filter_map(|p| p.upgrade()).for_each(|p| p.queue_resize());
    }

    pub fn px(&self, length: impl Into<f64>) -> i32 {
        (length.into() * self.factor.get()).round() as i32
    }
}

/// The widgets an editor shows over its text, for [`crate::OverlayKind`].
pub struct Overlays(Rc<Env>);

impl Overlays {
    pub fn new(on: impl Fn(ViewEvent) + 'static) -> Self {
        crate::view::add_style();
        Self(Rc::new(Env::new(Rc::new(on), 600, false)))
    }

    /// The width of the text column, and its text size against the platform's
    /// normal one. True if they changed: then measure the widgets again.
    pub fn set_room(&self, width: i32, factor: f64) -> bool {
        let changed = self.0.width.replace(width) != width;
        let zoomed = self.0.factor.get() != factor;
        self.0.set_factor(factor);
        changed || zoomed
    }

    /// Never wider than the column. Its size changes when the file is loaded.
    pub fn picture(&self, source: &ImageSource, alt: &str) -> gtk::Widget {
        Fit::new(&self.0, 0, Width::Own, &picture_view(&self.0, source, alt, "", None)).upcast()
    }

    /// Keep the grid as long as the widget.
    pub fn table(&self, model: &TableModel) -> (gtk::Widget, TableGrid) {
        let table = TableGrid::in_page(&self.0, model);
        (Fit::new(&self.0, 0, Width::Own, table.widget()).upcast(), table)
    }
}

/// Like the platform's text styles, for a colour a text tag needs: tags know
/// no style classes.
pub(crate) fn class_color(class: &str) -> gtk::gdk::RGBA {
    let probe = gtk::Label::builder().css_classes([class]).build();
    probe.color()
}

pub(crate) fn label_of(widget: &impl IsA<gtk::Accessible>, label: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(label)]);
}
