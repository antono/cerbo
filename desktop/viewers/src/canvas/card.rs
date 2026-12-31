//! What a card shows. The board draws nothing of it: a card is a box of widgets.

use super::colour;
use super::text::{EXCERPT, excerpt, file_uuid, host};
use crate::ToggleClass;
use adw::prelude::*;
use cerbo_core::canvas::{Node, NodeType};
use cerbo_core::object::ObjectType;
use cerbo_ui::{AppMsg, AreaCx, icons};
use cerbo_ui_markdown::{Context, LinkTarget, MarkdownView, ViewEvent, ViewKind};
use gtk::pango;
use std::rc::Rc;

/// What the cards of one board need to know.
pub struct Env {
    pub cx: AreaCx,
    pub vault: String,
    pub context: Rc<Context>,
}

/// Everything a card's content depends on: it is made anew when this changes.
#[derive(Debug, Clone, PartialEq)]
enum Look {
    Text(String),
    Object {
        uuid: String,
        title: String,
        icon: &'static str,
        page: bool,
    },
    Missing,
    /// Not of this vault, or no link at all.
    Foreign(String),
    Web(String),
    Group,
}

pub struct Card {
    pub root: gtk::Box,
    look: Look,
    colour: Option<String>,
    markdown: Option<MarkdownView>,
}

impl Look {
    fn of(node: &Node, env: &Env) -> Self {
        match node.node_type {
            NodeType::Text => Look::Text(node.text.clone().unwrap_or_default()),
            NodeType::Link => Look::Web(node.url.clone().unwrap_or_default()),
            NodeType::Group => Look::Group,
            NodeType::File => {
                let Some(uuid) = file_uuid(node.file.as_deref(), &env.vault) else {
                    return Look::Foreign(node.file.clone().unwrap_or_default());
                };
                let state = env.cx.state.read();
                match state.object(&uuid) {
                    Some(object) => Look::Object {
                        title: if object.title.trim().is_empty() { "Untitled".into() } else { object.title.clone() },
                        icon: icons::of_object(object.object_type, object.file.as_deref()),
                        page: matches!(object.object_type, ObjectType::Note | ObjectType::Memory),
                        uuid,
                    },
                    None => Look::Missing,
                }
            }
        }
    }
}

impl Card {
    pub fn new(node: &Node, env: &Env) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_widget_name(&format!("canvas-card-{}", node.id));
        root.set_overflow(gtk::Overflow::Hidden);
        root.add_css_class("canvas-card");
        let mut card = Self { root, look: Look::Group, colour: None, markdown: None };
        if node.node_type == NodeType::Group {
            card.root.add_css_class("group");
        }
        card.fill(node, env, true);
        card
    }

    /// Show what the node says now; `anew` also when it says the same.
    pub fn update(&mut self, node: &Node, env: &Env) {
        self.fill(node, env, false);
    }

    /// Other objects may have changed: titles, texts, links.
    pub fn refresh(&mut self, node: &Node, env: &Env) {
        if let Some(markdown) = &self.markdown {
            markdown.set_context(env.context.clone());
        }
        self.fill(node, env, matches!(self.look, Look::Object { page: true, .. }));
    }

    fn fill(&mut self, node: &Node, env: &Env, anew: bool) {
        let class = colour::class(node.color.as_deref());
        if class != self.colour {
            if let Some(old) = self.colour.take() {
                self.root.remove_css_class(&old);
            }
            if let Some(new) = &class {
                self.root.add_css_class(new);
            }
            self.root.class_if("coloured", class.is_some());
            self.colour = class;
        }
        let look = Look::of(node, env);
        if look == self.look && !anew {
            return;
        }
        if let (Look::Text(text), Some(markdown)) = (&look, &self.markdown) {
            markdown.set_text(text);
            self.look = look;
            return;
        }
        while let Some(child) = self.root.first_child() {
            self.root.remove(&child);
        }
        self.markdown = None;
        self.look = look;
        let content: gtk::Widget = match &self.look {
            Look::Group => return,
            Look::Text(text) => {
                let markdown = text_card(&node.id, text, env);
                let widget = markdown.widget().clone();
                widget.set_margin_top(6);
                widget.set_margin_bottom(6);
                widget.set_margin_start(12);
                widget.set_margin_end(12);
                self.markdown = Some(markdown);
                widget
            }
            Look::Object { uuid, title, icon, page } => object_card(node, uuid, title, icon, *page, env),
            Look::Missing => note(&node.id, "This object is missing from the vault."),
            Look::Foreign(file) => {
                let file = if file.is_empty() { "(empty)" } else { file };
                note(&node.id, &format!("Not an object of this vault: {file}"))
            }
            Look::Web(url) => link_card(node, url, env),
        };
        // Cuts what does not fit. It never scrolls: the board takes the wheel.
        let cut = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::External)
            .child(&content)
            .vexpand(true)
            .focusable(false)
            .build();
        self.root.append(&cut);
    }
}

fn text_card(id: &str, text: &str, env: &Env) -> MarkdownView {
    let cx = env.cx.clone();
    let view = MarkdownView::new(&format!("canvas-text-{id}"), ViewKind::Card, move |event| match event {
        ViewEvent::Link(target) => follow(&cx, target),
        // A task, an enlarged picture: the card is changed only in its dialog.
        _ => {}
    });
    view.set_context(env.context.clone());
    view.open(text);
    view
}

fn follow(cx: &AreaCx, target: LinkTarget) {
    match target {
        LinkTarget::Object { uuid, .. } => cx.send(AppMsg::open(uuid)),
        LinkTarget::Foreign { vault, uuid } => cx.send(AppMsg::OpenHref(format!("cerbo://{vault}/{uuid}"))),
        LinkTarget::Web(url) => cx.send(AppMsg::OpenHref(url)),
        LinkTarget::Heading(_) | LinkTarget::Dead(_) => {}
    }
}

fn column() -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for set in
        [gtk::Box::set_margin_top, gtk::Box::set_margin_bottom, gtk::Box::set_margin_start, gtk::Box::set_margin_end]
    {
        set(&column, 12);
    }
    column
}

/// An icon and one line; the line is a button when there is something to open.
fn head((button, name): (&str, &str), icon: &str, text: &str, tooltip: &str, open: impl Fn() + 'static) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&gtk::Image::from_icon_name(icon));
    let label = gtk::Label::builder().label(text).xalign(0.0).ellipsize(pango::EllipsizeMode::End).build();
    label.set_widget_name(name);
    let button = gtk::Button::builder().name(button).child(&label).tooltip_text(tooltip).build();
    button.add_css_class("canvas-open");
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    button.connect_clicked(move |_| open());
    row.append(&button);
    row
}

fn object_card(node: &Node, uuid: &str, title: &str, icon: &str, page: bool, env: &Env) -> gtk::Widget {
    let column = column();
    let (cx, target) = (env.cx.clone(), uuid.to_owned());
    let names = (&*format!("canvas-open-{}", node.id), &*format!("canvas-file-title-{}", node.id));
    let head = head(names, icon, title, &format!("Open {title}"), move || cx.send(AppMsg::open(&target)));
    head.last_child().iter().for_each(|b| b.add_css_class("heading"));
    column.append(&head);
    if page {
        let text = gtk::Label::builder()
            .name(format!("canvas-file-excerpt-{}", node.id))
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            .xalign(0.0)
            .build();
        text.add_css_class("dimmed");
        column.append(&text);
        let (vault, uuid, title) = (env.vault.clone(), uuid.to_owned(), title.to_owned());
        let text = text.downgrade();
        env.cx.ask(
            move |s| s.page_read(&vault, &uuid).map(|page| excerpt(&page, &title, EXCERPT)).unwrap_or_default(),
            move |start| text.upgrade().iter().for_each(|text| text.set_label(&start)),
        );
    }
    column.upcast()
}

fn link_card(node: &Node, url: &str, env: &Env) -> gtk::Widget {
    let column = column();
    let title = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    title.append(&gtk::Image::from_icon_name(icons::VALUE_WEB));
    let name = gtk::Label::builder().label(host(url)).xalign(0.0).ellipsize(pango::EllipsizeMode::End).build();
    name.set_widget_name(&format!("canvas-link-host-{}", node.id));
    name.add_css_class("heading");
    title.append(&name);
    column.append(&title);
    let (cx, target) = (env.cx.clone(), url.to_owned());
    let open = head(
        (&format!("canvas-link-{}", node.id), &format!("canvas-link-address-{}", node.id)),
        icons::OPEN_OUTSIDE,
        url,
        &format!("Open {url}"),
        move || cx.send(AppMsg::OpenHref(target.clone())),
    );
    column.append(&open);
    column.upcast()
}

fn note(id: &str, text: &str) -> gtk::Widget {
    let column = column();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::from_icon_name(icons::WARNING);
    icon.add_css_class("warning");
    icon.set_valign(gtk::Align::Start);
    row.append(&icon);
    let text = gtk::Label::builder().label(text).wrap(true).wrap_mode(pango::WrapMode::WordChar).xalign(0.0).build();
    text.set_widget_name(&format!("canvas-file-missing-{id}"));
    row.append(&text);
    column.append(&row);
    column.upcast()
}
