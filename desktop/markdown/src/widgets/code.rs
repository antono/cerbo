//! A block of code: its language, a copy button and the coloured text.

use super::{Env, label_of};
use crate::highlight::{CodeSpan, highlight, highlighted};
use cerbo_ui::{icons, widgets::icon_button};
use gtk::glib;
use gtk::pango;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone)]
pub(crate) struct CodeCard(Rc<Inner>);

struct Inner {
    root: gtk::Box,
    lang: gtk::Label,
    text: gtk::Label,
    /// The code and its language.
    code: RefCell<(String, String)>,
    busy: Cell<bool>,
}

fn attributes(spans: &[CodeSpan]) -> pango::AttrList {
    let list = pango::AttrList::new();
    for s in spans {
        let [_, r, g, b] = s.color.to_be_bytes().map(|c| c as u16 * 257);
        let add = |mut attr: pango::Attribute| {
            attr.set_start_index(s.range.start as u32);
            attr.set_end_index(s.range.end as u32);
            list.insert(attr);
        };
        add(pango::AttrColor::new_foreground(r, g, b).into());
        if s.bold {
            add(pango::AttrInt::new_weight(pango::Weight::Bold).into());
        }
    }
    list
}

impl CodeCard {
    pub fn new(env: &Env, code: &str, lang: &str) -> Self {
        let name = gtk::Label::builder().css_classes(["caption", "dimmed"]).hexpand(true).xalign(0.0).build();
        let copy = icon_button(if env.chat { "agent-code-copy" } else { "code-copy" }, icons::COPY, "Copy Code");
        copy.set_css_classes(&["flat", "markdown-code-copy"]);
        let bar = gtk::Box::builder().css_classes(["markdown-code-bar"]).build();
        bar.append(&name);
        bar.append(&copy);
        let text = gtk::Label::builder()
            .css_classes(["monospace", "markdown-code-text"])
            .xalign(0.0)
            .yalign(0.0)
            .selectable(true)
            .build();
        let scroller = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&text)
            .build();
        let root = gtk::Box::builder()
            .name("markdown-code")
            .css_classes(["markdown-code"])
            .orientation(gtk::Orientation::Vertical)
            .overflow(gtk::Overflow::Hidden)
            .build();
        root.append(&bar);
        root.append(&scroller);
        let card = Self(Rc::new(Inner { root, lang: name, text, code: RefCell::default(), busy: Cell::new(false) }));
        let me = Rc::downgrade(&card.0);
        copy.connect_clicked(move |button| {
            let Some(me) = me.upgrade() else { return };
            button.clipboard().set_text(&me.code.borrow().0);
            button.set_icon_name(icons::CHECK);
            button.set_tooltip_text(Some("Copied"));
            let button = button.downgrade();
            glib::timeout_add_local_once(Duration::from_millis(1500), move || {
                if let Some(button) = button.upgrade() {
                    button.set_icon_name(icons::COPY);
                    button.set_tooltip_text(Some("Copy Code"));
                }
            });
        });
        card.set(code, lang);
        card
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    pub fn set(&self, code: &str, lang: &str) {
        let me = &self.0;
        // The line that ends the last line is not shown as an empty one.
        let shown = code.strip_suffix('\n').unwrap_or(code);
        me.text.set_text(shown);
        me.lang.set_text(lang);
        let label = if lang.is_empty() { "Code".into() } else { format!("Code, {lang}") };
        label_of(&me.text, &label);
        me.code.replace((code.into(), lang.into()));
        self.color();
    }

    /// Ask for the colours, again after a change of the theme. The old ones
    /// stay until the new are there, so growing code does not flicker.
    pub fn color(&self) {
        let dark = adw::StyleManager::default().is_dark();
        let (code, lang) = self.0.code.borrow().clone();
        if let Some(spans) = highlighted(&code, &lang, dark) {
            self.0.text.set_attributes(Some(&attributes(&spans)));
            return;
        }
        if self.0.busy.replace(true) {
            return;
        }
        let me = Rc::downgrade(&self.0);
        glib::spawn_future_local(async move {
            let spans = highlight(code.clone(), lang.clone(), dark).await;
            let Some(me) = me.upgrade() else { return };
            me.busy.set(false);
            let now = me.code.borrow().clone();
            if now == (code, lang) && dark == adw::StyleManager::default().is_dark() {
                me.text.set_attributes(Some(&attributes(&spans)));
            } else {
                CodeCard(me).color();
            }
        });
    }
}
