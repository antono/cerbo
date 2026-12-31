//! A table that scrolls sideways in its own box and sorts by a click on a
//! header. Only the view is sorted, never the text.

use super::{Env, Fit, ViewEvent, Width, class_color, label_of, picture_view};
use crate::cells;
use crate::unit::{Cell, Part, PartKind, TableModel, UnitLink};
use cerbo_ui::icons;
use gtk::prelude::*;
use gtk::{gdk, glib};
use pulldown_cmark::Alignment;
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

/// The grid of a table. Keep it as long as its widget: the headers sort only
/// while it lives.
#[derive(Clone)]
pub struct TableGrid(Rc<Inner>);

struct Inner {
    env: Rc<Env>,
    root: gtk::ScrolledWindow,
    grid: gtk::Grid,
    model: TableModel,
    /// The widgets of each body row, in the order of the source.
    rows: RefCell<Vec<Vec<gtk::Widget>>>,
    heads: RefCell<Vec<(gtk::Button, gtk::Image)>>,
    /// The column and whether it is descending.
    sorted: StdCell<Option<(usize, bool)>>,
}

fn hex(c: &gdk::RGBA) -> String {
    let byte = |v: f32| (v * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(c.red()), byte(c.green()), byte(c.blue()))
}

/// Pango markup of one piece; links have their number as address.
fn markup(part: &Part, link: Option<usize>) -> String {
    let (text, mention) = match &part.what {
        PartKind::Text(t) => (glib::markup_escape_text(t).to_string(), None),
        PartKind::Code(t) => (format!("<tt>{}</tt>", glib::markup_escape_text(t)), None),
        PartKind::Mention { text, known, .. } => (glib::markup_escape_text(text).to_string(), Some(*known)),
        PartKind::Image { .. } => return String::new(),
    };
    let mut out = text;
    for (on, tag) in [(part.style.bold, "b"), (part.style.italic, "i"), (part.style.strike, "s")] {
        if on {
            out = format!("<{tag}>{out}</{tag}>");
        }
    }
    if let Some(known) = mention {
        let color = hex(&class_color(if known { "accent" } else { "warning" }));
        let line = if known { "none" } else { "error" };
        out = format!("<span foreground=\"{color}\" underline=\"{line}\">{out}</span>");
    }
    if let (Some(n), Some(link)) = (link, &part.link) {
        let tip = glib::markup_escape_text(link.tip().unwrap_or(&link.url)).to_string();
        out = format!("<a href=\"{n}\" title=\"{tip}\">{out}</a>");
    }
    out
}

fn text_label(env: &Rc<Env>, parts: &[Part], xalign: f32) -> gtk::Label {
    let mut links: Vec<UnitLink> = Vec::new();
    let mut text = String::new();
    for p in parts {
        links.extend(p.link.clone());
        text += &markup(p, p.link.as_ref().map(|_| links.len() - 1));
    }
    let label = gtk::Label::builder()
        .use_markup(true)
        .label(text)
        .xalign(xalign)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .max_width_chars(48)
        .build();
    let tips: Vec<&str> = parts
        .iter()
        .filter_map(|p| match &p.what {
            PartKind::Mention { tip, .. } => Some(tip.as_str()),
            _ => None,
        })
        .collect();
    if links.is_empty() && !tips.is_empty() {
        label.set_tooltip_text(Some(&tips.join("\n")));
    }
    let on = env.on.clone();
    label.connect_activate_link(move |_, n| {
        if let Some(link) = n.parse::<usize>().ok().and_then(|n| links.get(n)) {
            on(ViewEvent::Link(link.target.clone()));
        }
        glib::Propagation::Stop
    });
    label
}

fn cell_widget(env: &Rc<Env>, cell: &Cell, align: Alignment) -> gtk::Widget {
    let xalign = match align {
        Alignment::Center => 0.5,
        Alignment::Right => 1.0,
        _ => 0.0,
    };
    let is_image = |p: &Part| matches!(p.what, PartKind::Image { .. });
    if !cell.parts.iter().any(is_image) {
        return text_label(env, &cell.parts, xalign).upcast();
    }
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for run in cell.parts.chunk_by(|a, b| is_image(a) == is_image(b)) {
        if !is_image(&run[0]) {
            holder.append(&text_label(env, run, xalign));
            continue;
        }
        for p in run {
            if let PartKind::Image { source, alt } = &p.what {
                let link = p.link.as_ref().map(|l| l.target.clone());
                let picture = picture_view(env, source, alt, "", link);
                picture.set_size_request(24, -1);
                holder.append(&picture);
            }
        }
    }
    holder.upcast()
}

impl TableGrid {
    pub(crate) fn in_page(env: &Rc<Env>, model: &TableModel) -> Self {
        let grid = gtk::Grid::builder().css_classes(["markdown-grid"]).build();
        let root = gtk::ScrolledWindow::builder()
            .name("markdown-table")
            // The shadows at the edges say that there is more to scroll to.
            .css_classes(["markdown-table", "undershoot-start", "undershoot-end"])
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .child(&Fit::new(env, 0, Width::Whole, &grid))
            .build();
        let table = Self(Rc::new(Inner {
            env: env.clone(),
            root,
            grid,
            model: model.clone(),
            rows: RefCell::default(),
            heads: RefCell::default(),
            sorted: StdCell::new(None),
        }));
        table.build();
        table
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    fn columns(&self) -> usize {
        self.0.model.head.len()
    }

    fn align(&self, column: usize) -> Alignment {
        self.0.model.columns.get(column).copied().unwrap_or(Alignment::None)
    }

    fn build(&self) {
        let me = &self.0;
        let sortable = !me.model.rows.is_empty();
        for (column, cell) in me.model.head.iter().enumerate() {
            let text = cell_widget(&me.env, cell, self.align(column));
            text.set_hexpand(true);
            let head: gtk::Widget = if sortable {
                let arrow = gtk::Image::builder().css_classes(["markdown-sort"]).build();
                let inside = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                // Away from the edge that the column is aligned to.
                let right = self.align(column) == Alignment::Right;
                let parts: [&gtk::Widget; 2] = [text.upcast_ref(), arrow.upcast_ref()];
                for part in if right { [parts[1], parts[0]] } else { parts } {
                    inside.append(part);
                }
                let button = gtk::Button::builder().name("table-sort").css_classes(["flat"]).child(&inside).build();
                let weak = Rc::downgrade(me);
                button.connect_clicked(move |_| {
                    if let Some(me) = weak.upgrade() {
                        TableGrid(me).sort(column);
                    }
                });
                me.heads.borrow_mut().push((button.clone(), arrow));
                button.upcast()
            } else {
                text
            };
            head.add_css_class("markdown-head");
            me.grid.attach(&head, column as i32, 0, 1, 1);
        }
        let empty = Cell::default();
        for row in &me.model.rows {
            let cell = |c: usize| cell_widget(&me.env, row.get(c).unwrap_or(&empty), self.align(c));
            let widgets: Vec<_> = (0..self.columns()).map(cell).collect();
            for w in &widgets {
                w.add_css_class("markdown-cell");
                w.set_valign(gtk::Align::Fill);
            }
            me.rows.borrow_mut().push(widgets);
        }
        self.arrange();
    }

    /// Ascending at first, then descending, then ascending again.
    fn sort(&self, column: usize) {
        let descending = matches!(self.0.sorted.get(), Some((c, false)) if c == column);
        self.0.sorted.set(Some((column, descending)));
        for row in self.0.rows.borrow().iter().flatten() {
            self.0.grid.remove(row);
        }
        self.arrange();
    }

    fn arrange(&self) {
        let me = &self.0;
        let mut order: Vec<usize> = (0..me.model.rows.len()).collect();
        let sorted = me.sorted.get();
        if let Some((column, descending)) = sorted {
            let text = |row: usize| me.model.rows[row].get(column).map_or("", |c| c.plain.as_str());
            order.sort_by(|a, b| {
                let order = cells::compare(text(*a), text(*b));
                if descending { order.reverse() } else { order }
            });
        }
        let rows = me.rows.borrow();
        for (at, row) in order.into_iter().enumerate() {
            for (column, w) in rows[row].iter().enumerate() {
                me.grid.attach(w, column as i32, at as i32 + 1, 1, 1);
            }
        }
        for (column, (button, arrow)) in me.heads.borrow().iter().enumerate() {
            let name = me.model.head[column].plain.as_str();
            let (icon, says, next) = match sorted {
                Some((c, false)) if c == column => (Some(icons::UP), ", ascending", "descending"),
                Some((c, true)) if c == column => (Some(icons::DOWN), ", descending", "ascending"),
                _ => (None, "", "ascending"),
            };
            arrow.set_icon_name(icon);
            button.set_tooltip_text(Some(&format!("Sort {next}")));
            label_of(button, &format!("{name}{says}"));
        }
    }
}
