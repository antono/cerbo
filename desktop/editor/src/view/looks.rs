//! The text tags for each [`Look`], shared by the buffers of all pages.

use adw::prelude::*;
use cerbo_ui_markdown::Look;
use gtk::{gdk, pango};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// Quotes deeper than this look like it.
const DEEPEST: u8 = 6;

/// Marks a [`Look::Room`] that is below its line; the others are above.
pub const BELOW: u32 = 1 << 31;

/// GTK draws a colour with no alpha at all as if it were opaque.
const UNSEEN: f32 = 0.004;

/// A colour of a style class, for a tag: tags know no style classes.
pub fn class_color(class: &str) -> gdk::RGBA {
    gtk::Label::builder().css_classes([class]).build().color()
}

pub struct Tags {
    pub table: gtk::TextTagTable,
    /// [`Look::Hidden`] in the last line. GTK and GtkSourceView ask for the
    /// text below the last line, also while they paint, and GTK 4.24 aborts
    /// there if that line has invisible text: it counts those bytes twice. So
    /// this text is there, with no width and no height.
    tiny: gtk::TextTag,
    tags: RefCell<HashMap<Look, gtk::TextTag>>,
    /// The left margin of the view: a tag's margin replaces it.
    margin: Cell<i32>,
    zoom: Cell<f64>,
}

impl Tags {
    pub fn new() -> Self {
        let tags = Self {
            table: gtk::TextTagTable::new(),
            tiny: gtk::TextTag::new(None),
            tags: RefCell::default(),
            margin: Cell::new(0),
            zoom: Cell::new(1.0),
        };
        // A tag made later wins over an earlier one.
        let quotes = (1..=DEEPEST).map(Look::Quote);
        let headings = (1..=6).map(Look::Heading);
        let rest = [Look::CodeBlock, Look::Table, Look::Fence, Look::Dim, Look::Bold, Look::Italic, Look::Strike];
        let inline = [Look::Code, Look::Link, Look::BrokenLink, Look::Mention, Look::UnknownMention];
        let marks = [Look::Covered, Look::Hidden];
        for look in quotes.chain(headings).chain(rest).chain(inline).chain(marks) {
            tags.get(look);
        }
        tags.tiny.set_size(1);
        tags.tiny.set_foreground_rgba(Some(&class_color("editor-code").with_alpha(UNSEEN)));
        tags.table.add(&tags.tiny);
        tags
    }

    pub fn get(&self, look: Look) -> gtk::TextTag {
        let look = match look {
            Look::Quote(n) if n > DEEPEST => Look::Quote(DEEPEST),
            other => other,
        };
        if let Some(tag) = self.tags.borrow().get(&look) {
            return tag.clone();
        }
        let tag = gtk::TextTag::new(None);
        self.set(&tag, look);
        self.table.add(&tag);
        self.tags.borrow_mut().insert(look, tag.clone());
        tag
    }

    /// The tag for a look in the last line of a page or in another one.
    pub fn in_line(&self, look: Look, last: bool) -> gtk::TextTag {
        if last && look == Look::Hidden { self.tiny.clone() } else { self.get(look) }
    }

    /// Whether the text at `at` is hidden.
    pub fn hides(&self, at: &gtk::TextIter) -> bool {
        at.has_tag(&self.get(Look::Hidden)) || at.has_tag(&self.tiny)
    }

    /// The background of what the find bar found.
    pub fn found(&self, alpha: f32) -> gtk::TextTag {
        let tag = gtk::TextTag::new(None);
        tag.set_background_rgba(Some(&class_color("warning").with_alpha(alpha)));
        self.table.add(&tag);
        tag
    }

    /// Colours, zoom or margin changed.
    pub fn renew(&self, margin: i32, zoom: f64) {
        self.margin.set(margin);
        self.zoom.set(zoom);
        for (look, tag) in self.tags.borrow().iter() {
            self.set(tag, *look);
        }
    }

    fn px(&self, length: f64) -> i32 {
        (length * self.zoom.get()).round() as i32
    }

    fn set(&self, tag: &gtk::TextTag, look: Look) {
        match look {
            Look::Heading(level) => {
                let scale = [1.6, 1.4, 1.2].get(level as usize - 1).copied().unwrap_or(1.0);
                tag.set_scale(scale);
                tag.set_weight(700);
                tag.set_pixels_above_lines(self.px(8.0));
            }
            Look::Bold => tag.set_weight(700),
            Look::Italic => tag.set_style(pango::Style::Italic),
            Look::Strike => tag.set_strikethrough(true),
            Look::Code => {
                tag.set_family(Some("monospace"));
                tag.set_scale(0.92);
                tag.set_foreground_rgba(Some(&class_color("editor-code")));
                tag.set_background_rgba(Some(&class_color("editor-tint")));
            }
            Look::Link => {
                tag.set_foreground_rgba(Some(&class_color("accent")));
                tag.set_underline(pango::Underline::Single);
            }
            Look::BrokenLink => {
                tag.set_foreground_rgba(Some(&class_color("error")));
                tag.set_underline(pango::Underline::Error);
            }
            Look::Mention => {
                let accent = class_color("accent");
                tag.set_foreground_rgba(Some(&accent));
                tag.set_background_rgba(Some(&accent.with_alpha(0.12)));
            }
            Look::UnknownMention => {
                tag.set_foreground_rgba(Some(&class_color("warning")));
                tag.set_underline(pango::Underline::Error);
            }
            Look::Quote(depth) => tag.set_left_margin(self.margin.get() + self.px(16.0 * depth as f64)),
            Look::CodeBlock => {
                tag.set_family(Some("monospace"));
                tag.set_scale(0.92);
                tag.set_left_margin(self.margin.get() + self.px(12.0));
                tag.set_right_margin(self.margin.get() + self.px(12.0));
            }
            Look::Fence => {
                tag.set_scale(0.6);
                tag.set_pixels_above_lines(0);
            }
            Look::Table => tag.set_family(Some("monospace")),
            Look::Dim => tag.set_foreground_rgba(Some(&class_color("dimmed-text"))),
            Look::Hidden => tag.set_invisible(true),
            Look::Covered => tag.set_foreground_rgba(Some(&class_color("editor-code").with_alpha(UNSEEN))),
            Look::Room(height) if height & BELOW != 0 => tag.set_pixels_below_lines((height & !BELOW) as i32),
            Look::Room(height) => tag.set_pixels_above_lines(height as i32),
            Look::Color(rgb) => {
                let [_, r, g, b] = rgb.to_be_bytes().map(|b| b as f32 / 255.0);
                tag.set_foreground_rgba(Some(&gdk::RGBA::builder().red(r).green(g).blue(b).build()));
            }
        }
    }
}
