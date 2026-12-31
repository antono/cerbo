//! A table that scrolls sideways in its own box and sorts by a click on a
//! header. Only the view is sorted, never the text.

use super::{Env, Fit, ViewEvent, Width, class_color, label_of, picture_view};
use crate::cells;
use crate::unit::{Cell, Part, PartKind, TableModel, UnitLink};
use cerbo_ui::icons;
use gtk::prelude::*;
use gtk::{gdk, glib, graphene, pango};
use pulldown_cmark::Alignment;
use std::cell::{Cell as StdCell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// How far one press of an arrow scrolls.
const STEP: f64 = 48.0;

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
    links: RefCell<Vec<LabelLinks>>,
    /// The label with the keyboard and which of its links has it. GTK tells
    /// that only for a label whose text can be selected.
    at: RefCell<Option<(gtk::Label, usize)>>,
}

/// A label with links, and where they are in its text, in bytes.
struct LabelLinks {
    label: gtk::Label,
    links: Rc<Vec<(Range<usize>, UnitLink)>>,
}

/// A link in a cell.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableLink {
    label: gtk::Label,
    range: Range<usize>,
    pub link: UnitLink,
}

impl TableLink {
    /// Where it is in `view`; over two lines: its end.
    pub fn rect(&self, view: &impl IsA<gtk::Widget>) -> Option<gdk::Rectangle> {
        let text = self.label.text();
        let last = self.range.start + text.get(self.range.clone())?.char_indices().last()?.0;
        let layout = self.label.layout();
        let place = |at: usize| {
            let r = layout.index_to_pos(at as i32);
            // Letters that run to the left have a width below zero.
            let (from, to) = (r.x().min(r.x() + r.width()), r.x().max(r.x() + r.width()));
            gdk::Rectangle::new(
                from / pango::SCALE,
                r.y() / pango::SCALE,
                ((to - from) / pango::SCALE).max(1),
                r.height() / pango::SCALE,
            )
        };
        let (a, b) = (place(self.range.start), place(last));
        let rect = if a.y() == b.y() { a.union(&b) } else { b };
        let (left, top) = self.label.layout_offsets();
        let corner = graphene::Point::new((rect.x() + left) as f32, (rect.y() + top) as f32);
        let corner = self.label.compute_point(view, &corner)?;
        Some(gdk::Rectangle::new(corner.x() as i32, corner.y() as i32, rect.width(), rect.height()))
    }
}

fn hex(c: &gdk::RGBA) -> String {
    let byte = |v: f32| (v * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(c.red()), byte(c.green()), byte(c.blue()))
}

/// Pango markup of one piece; links have their number as address, and a
/// tooltip if `tips`.
fn markup(part: &Part, link: Option<usize>, tips: bool) -> String {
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
        let tip = link.address().filter(|_| tips).map(|_| link.tip().unwrap_or(&link.url));
        let title = tip.map(|t| format!(" title=\"{}\"", glib::markup_escape_text(t))).unwrap_or_default();
        out = format!("<a href=\"{n}\"{title}>{out}</a>");
    }
    out
}

fn text_label(env: &Rc<Env>, parts: &[Part], xalign: f32, found: &mut Vec<LabelLinks>) -> gtk::Label {
    let mut links: Vec<(Range<usize>, UnitLink)> = Vec::new();
    let mut text = String::new();
    let mut shown = 0;
    for p in parts {
        let start = shown;
        shown += match &p.what {
            PartKind::Text(t) | PartKind::Code(t) | PartKind::Mention { text: t, .. } => t.len(),
            PartKind::Image { .. } => 0,
        };
        links.extend(p.link.clone().map(|link| (start..shown, link)));
        text += &markup(p, p.link.as_ref().map(|_| links.len() - 1), !env.addresses);
    }
    let links = Rc::new(links);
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
    if !links.is_empty() {
        found.push(LabelLinks { label: label.clone(), links: links.clone() });
    }
    let on = env.on.clone();
    label.connect_activate_link(move |_, n| {
        if let Some((_, link)) = n.parse::<usize>().ok().and_then(|n| links.get(n)) {
            on(ViewEvent::Link(link.target.clone()));
        }
        glib::Propagation::Stop
    });
    label
}

fn cell_widget(env: &Rc<Env>, cell: &Cell, align: Alignment, found: &mut Vec<LabelLinks>) -> gtk::Widget {
    let xalign = match align {
        Alignment::Center => 0.5,
        Alignment::Right => 1.0,
        _ => 0.0,
    };
    let is_image = |p: &Part| matches!(p.what, PartKind::Image { .. });
    if !cell.parts.iter().any(is_image) {
        return text_label(env, &cell.parts, xalign, found).upcast();
    }
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for run in cell.parts.chunk_by(|a, b| is_image(a) == is_image(b)) {
        if !is_image(&run[0]) {
            holder.append(&text_label(env, run, xalign, found));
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

/// GTK scrolls sideways only with Ctrl. In a table that has more to show the
/// arrows alone do it; from head to head goes Tab.
fn arrows() -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(|keys, key, _, state| {
        let by = match key {
            gdk::Key::Left | gdk::Key::KP_Left => -STEP,
            gdk::Key::Right | gdk::Key::KP_Right => STEP,
            _ => return glib::Propagation::Proceed,
        };
        let held = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK;
        let Some(table) = keys.widget().and_downcast::<gtk::ScrolledWindow>() else {
            return glib::Propagation::Proceed;
        };
        let place = table.hadjustment();
        if state.intersects(held) || place.upper() <= place.page_size() {
            return glib::Propagation::Proceed;
        }
        // The adjustment keeps it between its ends.
        place.set_value(place.value() + by);
        glib::Propagation::Stop
    });
    keys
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
            // The heads have the round corners of the frame.
            .overflow(gtk::Overflow::Hidden)
            .child(&Fit::new(env, 0, Width::Whole, &grid))
            .build();
        root.add_controller(arrows());
        let table = Self(Rc::new(Inner {
            env: env.clone(),
            root,
            grid,
            model: model.clone(),
            rows: RefCell::default(),
            heads: RefCell::default(),
            sorted: StdCell::new(None),
            links: RefCell::default(),
            at: RefCell::default(),
        }));
        table.build();
        table
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    /// The link of a cell that has the keyboard's focus.
    pub(crate) fn focused_link(&self) -> Option<TableLink> {
        let all = self.0.links.borrow();
        let of = all.iter().find(|l| l.label.is_focus())?;
        // Without a step before, GTK begins with the first one.
        let n = self.0.at.borrow().as_ref().filter(|(label, _)| *label == of.label).map_or(0, |(_, n)| *n);
        let (range, link) = of.links.get(n)?.clone();
        Some(TableLink { label: of.label.clone(), range, link })
    }

    /// The focus went one stop on: to the next link of the same label, or into
    /// another one from its start or end.
    pub(crate) fn stepped(&self, back: bool) {
        let all = self.0.links.borrow();
        let before = self.0.at.take();
        let now = all.iter().find(|l| l.label.is_focus()).map(|of| {
            let last = of.links.len().saturating_sub(1);
            let n = match before.filter(|(label, _)| *label == of.label) {
                Some((_, n)) if back => n.saturating_sub(1),
                Some((_, n)) => (n + 1).min(last),
                None if back => last,
                None => 0,
            };
            (of.label.clone(), n)
        });
        self.0.at.replace(now);
    }

    /// The focus left the page.
    pub(crate) fn left(&self) {
        self.0.at.take();
    }

    /// The link at a point of a label, if that is one of this table's.
    pub(crate) fn link_at(&self, label: &gtk::Label, at: &graphene::Point) -> Option<TableLink> {
        let all = self.0.links.borrow();
        let of = all.iter().find(|l| l.label == *label)?;
        let (left, top) = label.layout_offsets();
        let to_pango = |n: f32, from: i32| (n as i32 - from) * pango::SCALE;
        let (inside, index, _) = label.layout().xy_to_index(to_pango(at.x(), left), to_pango(at.y(), top));
        let (range, link) = of.links.iter().find(|l| inside && l.0.contains(&(index as usize)))?.clone();
        Some(TableLink { label: label.clone(), range, link })
    }

    /// `f` when it scrolls sideways.
    pub(crate) fn on_scroll(&self, f: impl Fn() + 'static) {
        self.0.root.hadjustment().connect_value_changed(move |_| f());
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
        let mut links = Vec::new();
        for (column, cell) in me.model.head.iter().enumerate() {
            let text = cell_widget(&me.env, cell, self.align(column), &mut links);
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
            let cell = |c: usize| cell_widget(&me.env, row.get(c).unwrap_or(&empty), self.align(c), &mut links);
            let widgets: Vec<_> = (0..self.columns()).map(cell).collect();
            for w in &widgets {
                w.add_css_class("markdown-cell");
                w.set_valign(gtk::Align::Fill);
            }
            me.rows.borrow_mut().push(widgets);
        }
        me.links.replace(links);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::LinkTarget;
    use crate::doc::Style;

    #[test]
    fn a_link_has_a_tooltip_only_where_no_popover_shows_its_address() {
        let link = |url: &str, title: &str, tips| {
            let link = UnitLink { target: LinkTarget::Web(url.into()), url: url.into(), title: title.into() };
            let part = Part { style: Style::default(), link: Some(link), what: PartKind::Text("a<b".into()) };
            markup(&part, Some(7), tips)
        };
        assert_eq!(link("https://x.test", "T", true), "<a href=\"7\" title=\"T\">a&lt;b</a>");
        assert_eq!(link("https://x.test", "", true), "<a href=\"7\" title=\"https://x.test\">a&lt;b</a>");
        assert_eq!(link("https://x.test", "T", false), "<a href=\"7\">a&lt;b</a>");
        assert_eq!(link("#", "", true), "<a href=\"7\">a&lt;b</a>");
    }
}
