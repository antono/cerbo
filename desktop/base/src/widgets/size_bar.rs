//! What fills a place: one bar in coloured parts, and what each colour means.

use adw::prelude::*;
use gtk::glib;
use gtk::subclass::prelude::*;
use std::cell::RefCell;

/// The colours libadwaita has for telling things apart. The names are in the
/// style sheet; no part is told by its colour alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    Blue,
    Teal,
    Green,
    Yellow,
    Orange,
    Red,
    Pink,
    Purple,
    Slate,
    /// What is free, or the rest.
    Faint,
}

impl Hue {
    fn class(self) -> &'static str {
        match self {
            Hue::Blue => "hue-blue",
            Hue::Teal => "hue-teal",
            Hue::Green => "hue-green",
            Hue::Yellow => "hue-yellow",
            Hue::Orange => "hue-orange",
            Hue::Red => "hue-red",
            Hue::Pink => "hue-pink",
            Hue::Purple => "hue-purple",
            Hue::Slate => "hue-slate",
            Hue::Faint => "hue-faint",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizePart {
    /// The end of the legend entry's widget name: `<name>-<id>`.
    pub id: String,
    pub label: String,
    pub size: u64,
    /// The size as the person reads it: "137 MB", "1 370 tokens".
    pub text: String,
    pub hue: Hue,
}

impl SizePart {
    pub fn new(id: &str, label: &str, size: u64, text: impl Into<String>, hue: Hue) -> Self {
        Self { id: id.into(), label: label.into(), size, text: text.into(), hue }
    }
}

/// "64%", and "<1%" for something that is there but small.
pub fn share(size: u64, whole: u64) -> String {
    match (size, whole) {
        (0, _) | (_, 0) => "0%".into(),
        _ => match (size as f64 * 100.0 / whole as f64).round() as u64 {
            0 => "<1%".into(),
            percent => format!("{percent}%"),
        },
    }
}

/// The widths of the parts in `width` pixels with `gap` between them. Small
/// parts keep `least`, taken from the large ones, so that each can be seen.
fn widths(sizes: &[u64], width: i32, gap: i32, least: i32) -> Vec<i32> {
    let count = sizes.len() as i32;
    let room = (width - gap * (count - 1).max(0)).max(0);
    if count == 0 || room < least * count {
        return vec![room / count.max(1); sizes.len()];
    }
    let whole: f64 = sizes.iter().map(|s| *s as f64).sum();
    let free = f64::from(room - least * count);
    let (mut before, mut sum) = (0, 0.0);
    sizes
        .iter()
        .map(|size| {
            // From the running sum, so that rounding leaves no pixel over.
            sum += if whole > 0.0 { *size as f64 / whole } else { 1.0 / f64::from(count) };
            let end = (sum * free).round() as i32;
            least + end - std::mem::replace(&mut before, end)
        })
        .collect()
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Bar {
        pub parts: RefCell<Vec<(gtk::Widget, u64)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Bar {
        const NAME: &'static str = "CerboSizeBar";
        type Type = super::Bar;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("sizebar");
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Bar {
        fn dispose(&self) {
            for (part, _) in self.parts.take() {
                part.unparent();
            }
        }
    }

    impl WidgetImpl for Bar {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // GTK wants a child measured before it gets its place.
            let least = self.parts.borrow().iter().map(|(p, _)| p.measure(orientation, -1).0).max().unwrap_or(0);
            (least, least, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            const GAP: i32 = 2;
            let parts = self.parts.borrow();
            let sizes: Vec<u64> = parts.iter().map(|(_, size)| *size).collect();
            let widths = widths(&sizes, width, GAP, 4);
            let backwards = self.obj().direction() == gtk::TextDirection::Rtl;
            let mut x = 0;
            for ((part, _), w) in parts.iter().zip(widths) {
                let at = if backwards { width - x - w } else { x };
                let place = gtk::graphene::Point::new(at as f32, 0.0);
                part.allocate(w, height, -1, Some(gtk::gsk::Transform::new().translate(&place)));
                x += w + GAP;
            }
        }
    }
}

glib::wrapper! {
    pub struct Bar(ObjectSubclass<imp::Bar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Bar {
    fn fill(&self, parts: &[SizePart]) {
        for (old, _) in self.imp().parts.take() {
            old.unparent();
        }
        let whole = parts.iter().map(|p| p.size).sum();
        let new = parts.iter().map(|part| {
            let piece = gtk::Box::builder()
                .css_name("part")
                .tooltip_text(format!("{}: {} ({})", part.label, part.text, share(part.size, whole)))
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            piece.add_css_class(part.hue.class());
            piece.set_parent(self);
            (piece.upcast(), part.size)
        });
        self.imp().parts.replace(new.collect());
        self.queue_resize();
    }
}

/// The bar and its legend. The bar is named `<name>-bar`, a legend entry
/// `<name>-<id>`.
#[derive(Clone)]
pub struct SizeBar {
    root: gtk::Box,
    bar: Bar,
    legend: adw::WrapBox,
    name: String,
}

impl SizeBar {
    pub fn new(name: &str) -> Self {
        let root = gtk::Box::builder().name(name).orientation(gtk::Orientation::Vertical).spacing(12).build();
        let bar: Bar = glib::Object::builder().property("name", format!("{name}-bar")).build();
        let legend = adw::WrapBox::builder().child_spacing(18).line_spacing(6).build();
        root.append(&bar);
        root.append(&legend);
        Self { root, bar, legend, name: name.into() }
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    /// For a popover, which is as wide as its content wants to be: the legend
    /// asks for this much and goes on in the next line.
    pub fn set_natural_width(&self, width: i32) {
        self.legend.set_natural_line_length(width);
    }

    /// Show the parts in this order. Those of size 0 are left out.
    pub fn set_parts(&self, parts: &[SizePart]) {
        let parts: Vec<SizePart> = parts.iter().filter(|p| p.size > 0).cloned().collect();
        let whole = parts.iter().map(|p| p.size).sum();
        self.bar.fill(&parts);
        let all: Vec<String> = parts.iter().map(|p| format!("{} {}", p.label, p.text)).collect();
        self.bar.update_property(&[gtk::accessible::Property::Label(&all.join(", "))]);
        self.legend.remove_all();
        for part in &parts {
            let entry = gtk::Box::builder().name(format!("{}-{}", self.name, part.id)).spacing(6).build();
            let swatch = gtk::Box::builder().valign(gtk::Align::Center).build();
            swatch.add_css_class("size-swatch");
            swatch.add_css_class(part.hue.class());
            let label = gtk::Label::new(Some(&part.label));
            let size = gtk::Label::new(Some(&format!("{} · {}", part.text, share(part.size, whole))));
            size.add_css_class("dimmed");
            size.add_css_class("numeric");
            entry.append(&swatch);
            entry.append(&label);
            entry.append(&size);
            self.legend.append(&entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_read_as_in_the_vault_information() {
        assert_eq!(
            (share(64, 100), share(1, 1370), share(0, 5), share(1, 0)),
            ("64%".into(), "<1%".into(), "0%".into(), "0%".into())
        );
    }

    #[test]
    fn parts_fill_the_bar_and_small_ones_stay_visible() {
        let found = widths(&[1_000_000, 1, 500_000], 304, 2, 4);
        assert_eq!(found.iter().sum::<i32>(), 300);
        assert_eq!(found[1], 4);
        assert!(found[0] > found[2]);
        assert_eq!(widths(&[137], 100, 2, 4), [100]);
        assert!(widths(&[], 100, 2, 4).is_empty());
        assert!(widths(&[1, 1, 1], 5, 2, 4).iter().all(|w| *w >= 0));
    }
}
