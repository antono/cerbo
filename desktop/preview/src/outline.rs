//! The headings of the open page. It reads the text only while it is shown.

use adw::prelude::*;
use cerbo_ui::{AppMsg, AreaCx, Change, News, Subscription, WidthClass};
use cerbo_ui_markdown::{depths, outline};
use gtk::glib;
use relm4::{Component, ComponentParts, ComponentSender};
use std::time::Duration;

/// While a person types, the list waits for the next letter this long.
const TYPING: Duration = Duration::from_millis(120);
/// A step to the right for each level.
const INDENT: i32 = 14;

pub struct Outline {
    cx: AreaCx,
    pages: gtk::Stack,
    list: gtk::ListBox,
    /// Text and depth, as listed.
    rows: Vec<(String, usize)>,
    page: Option<String>,
    waits: bool,
    _news: Subscription,
}

#[derive(Debug)]
pub enum Msg {
    State(Change),
    Shown,
    Read,
    Jump(usize),
}

impl Component for Outline {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::Bin;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::Bin::builder().name("outline-panel").vexpand(true).build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let list = gtk::ListBox::builder()
            .css_classes(["navigation-sidebar"])
            .selection_mode(gtk::SelectionMode::None)
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Outline")]);
        let input = sender.input_sender().clone();
        list.connect_row_activated(move |_, row| input.emit(Msg::Jump(row.index() as usize)));
        let scroller = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).build();
        let empty = empty_label("outline-empty", "This page has no headings.");
        let pages = gtk::Stack::new();
        pages.add_named(&scroller, Some("list"));
        pages.add_named(&empty, Some("empty"));
        root.set_child(Some(&pages));
        let input = sender.input_sender().clone();
        root.connect_map(move |_| input.emit(Msg::Shown));

        let input = sender.input_sender().clone();
        let news = cx.events.subscribe(move |news| {
            if let News::State(change @ (Change::Main | Change::Text | Change::Heading)) = news {
                input.emit(Msg::State(*change));
            }
        });
        let model = Outline { cx, pages, list, rows: Vec::new(), page: None, waits: false, _news: news };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            Msg::Shown => self.read(),
            _ if !root.is_mapped() => self.waits = false,
            Msg::State(Change::Heading) => self.mark(),
            Msg::State(_) => {
                if self.page.as_deref() != self.cx.state.read().page() {
                    self.read();
                } else if !std::mem::replace(&mut self.waits, true) {
                    let input = sender.input_sender().clone();
                    glib::timeout_add_local_once(TYPING, move || input.emit(Msg::Read));
                }
            }
            Msg::Read => {
                self.waits = false;
                self.read();
            }
            Msg::Jump(index) => {
                self.cx.send(AppMsg::JumpToHeading { index });
                if self.cx.state.read().width == WidthClass::Narrow {
                    self.cx.send(AppMsg::CloseDrawers);
                }
            }
        }
    }
}

impl Outline {
    fn read(&mut self) {
        let (page, text) = {
            let s = self.cx.state.read();
            (s.page().map(str::to_owned), s.text.clone())
        };
        let headings = outline(&text);
        let rows: Vec<_> = headings.iter().map(|h| h.text.clone()).zip(depths(&headings)).collect();
        if page != self.page || rows != self.rows {
            // Only the rows after the first difference are made again.
            let same = if page == self.page { self.rows.iter().zip(&rows).take_while(|(a, b)| a == b).count() } else { 0 };
            while let Some(row) = self.list.row_at_index(same as i32) {
                self.list.remove(&row);
            }
            for (text, depth) in &rows[same..] {
                self.list.append(&heading_row(text, *depth));
            }
            (self.page, self.rows) = (page, rows);
        }
        self.pages.set_visible_child_name(if self.rows.is_empty() { "empty" } else { "list" });
        self.mark();
    }

    fn mark(&self) {
        let current = self.cx.state.read().heading;
        for index in 0..self.rows.len() {
            let Some(row) = self.list.row_at_index(index as i32) else { return };
            let on = current == Some(index);
            if on == row.has_css_class("current") {
                continue;
            }
            if on { row.add_css_class("current") } else { row.remove_css_class("current") }
            let what = if on { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False };
            row.update_state(&[gtk::accessible::State::Pressed(what)]);
        }
    }
}

fn heading_row(text: &str, depth: usize) -> gtk::ListBoxRow {
    let label = gtk::Label::builder().label(text).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    label.set_margin_start(depth as i32 * INDENT);
    gtk::ListBoxRow::builder().name("outline-item").css_classes(["outline-row"]).tooltip_text(text).child(&label).build()
}

/// What a panel says when it has nothing to list.
pub fn empty_label(name: &str, text: &str) -> gtk::Label {
    gtk::Label::builder()
        .name(name)
        .label(text)
        .css_classes(["dimmed"])
        .wrap(true)
        .justify(gtk::Justification::Center)
        .valign(gtk::Align::Start)
        .margin_top(24)
        .margin_start(12)
        .margin_end(12)
        .build()
}
