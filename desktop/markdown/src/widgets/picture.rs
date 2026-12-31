//! Pictures and diagrams. A click, or Enter, opens them large.

use super::{Enlarge, Env, Paint, ViewEvent, label_of};
use crate::context::{ImageSource, LinkTarget, NOT_DOWNLOADED};
use crate::mermaid::{DiagramStyle, diagram};
use crate::picture::{Animation, load_picture};
use adw::prelude::*;
use cerbo_ui::icons;
use gtk::glib;
use std::rc::Rc;

/// Wider than any page on a dense screen; the viewer loads the whole.
const PAGE_SIDE: u32 = 2400;

/// In place of a picture that cannot be shown.
fn placeholder(icon: &str, text: &str, tip: &str) -> gtk::Box {
    let holder = gtk::Box::builder().css_classes(["markdown-missing", "dimmed"]).tooltip_text(tip).spacing(6).build();
    holder.append(&gtk::Image::from_icon_name(icon));
    let label = gtk::Label::builder().label(text).wrap(true).xalign(0.0).build();
    label.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
    holder.append(&label);
    holder
}

fn waiting() -> adw::Bin {
    let spinner = adw::Spinner::builder().width_request(24).height_request(24).margin_top(24).margin_bottom(24).build();
    adw::Bin::builder().css_classes(["markdown-waiting"]).child(&spinner).build()
}

fn button(name: &str, child: &impl IsA<gtk::Widget>, tip: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .name(name)
        .css_classes(["flat", "markdown-picture"])
        .tooltip_text(tip)
        .child(child)
        .build();
    label_of(&button, label);
    button
}

pub(crate) fn picture_view(
    env: &Rc<Env>,
    source: &ImageSource,
    alt: &str,
    title: &str,
    link: Option<LinkTarget>,
) -> gtk::Widget {
    let name = |fallback: &str| if alt.is_empty() { fallback.to_string() } else { alt.to_string() };
    match source {
        ImageSource::NotDownloaded { label } => {
            let holder = placeholder(icons::ATTACHMENT, label, NOT_DOWNLOADED);
            holder.set_widget_name("attachment-not-downloaded");
            return holder.upcast();
        }
        ImageSource::Unknown { uuid } => {
            // Not from here: the page is being built.
            let (on, uuid) = (env.on.clone(), uuid.clone());
            glib::idle_add_local_once(move || on(ViewEvent::UnknownObject(uuid)));
            return placeholder(icons::PICTURE, &name("Picture"), "Nothing in this vault has this id").upcast();
        }
        ImageSource::Dead(url) => {
            let tip = format!("There is no picture at “{url}”");
            return placeholder(icons::PICTURE, &name("Picture"), &tip).upcast();
        }
        ImageSource::File(_) | ImageSource::Web(_) => {}
    }
    let holder = waiting();
    let (env, source, link) = (env.clone(), source.clone(), link);
    let (alt, title, shown) = (alt.to_string(), title.to_string(), name("Picture"));
    let weak = holder.downgrade();
    glib::spawn_future_local(async move {
        let loaded = load_picture(source.clone(), PAGE_SIDE).await;
        let Some(holder) = weak.upgrade() else { return };
        let picture = match loaded {
            Ok(picture) => picture,
            Err(e) => return holder.set_child(Some(&placeholder(icons::PICTURE, &shown, &e))),
        };
        let paint = Paint::new(&env, &picture.texture, picture.width, picture.height);
        if let ImageSource::File(path) = &source {
            let (path, paint) = (path.clone(), paint.downgrade());
            glib::spawn_future_local(async move {
                let Some(animation) = Animation::load(path, PAGE_SIDE).await else { return };
                let Some(widget) = paint.upgrade() else { return };
                animation.play(&widget, move |texture| {
                    let shown = paint.upgrade();
                    shown.inspect(|p| p.set_texture(texture)).is_some()
                });
            });
        }
        let tip = if title.is_empty() { "Enlarge" } else { &title };
        let open = button("page-image", &paint, tip, &shown);
        open.set_halign(gtk::Align::Center);
        open.set_overflow(gtk::Overflow::Hidden);
        open.connect_clicked(move |_| {
            (env.on)(match &link {
                Some(target) => ViewEvent::Link(target.clone()),
                None => ViewEvent::Enlarge(Enlarge::Image { source: source.clone(), alt: alt.clone() }),
            });
        });
        holder.set_child(Some(&open));
    });
    holder.upcast()
}

/// Fill `holder` with the diagram, again after a change of the theme or zoom;
/// the old one stays until then.
pub(crate) fn diagram_view(env: &Rc<Env>, holder: &adw::Bin, source: &str) {
    if holder.child().is_none() {
        holder.set_child(Some(&waiting()));
    }
    let (env, source) = (env.clone(), source.to_string());
    let factor = env.factor.get();
    let (style, scale) = (DiagramStyle::current(), factor * holder.scale_factor().max(1) as f64);
    let weak = holder.downgrade();
    glib::spawn_future_local(async move {
        let drawn = diagram(source.clone(), style.clone(), scale).await;
        let Some(holder) = weak.upgrade() else { return };
        // Another drawing was asked for since.
        if style != DiagramStyle::current() || factor != env.factor.get() {
            return;
        }
        match drawn {
            Ok(d) => {
                let paint = Paint::new(&env, &d.texture, d.width, d.height);
                paint.follow_text();
                let open = button("mermaid-diagram", &paint, "Enlarge", "Diagram");
                open.connect_clicked(move |_| (env.on)(ViewEvent::Enlarge(Enlarge::Diagram(source.clone()))));
                holder.set_child(Some(&open));
            }
            Err(e) => {
                let broken = gtk::Box::new(gtk::Orientation::Vertical, 6);
                let says = gtk::Label::builder()
                    .name("mermaid-error")
                    .label(format!("Mermaid: {}", e.trim()))
                    .css_classes(["error"])
                    .wrap(true)
                    .wrap_mode(gtk::pango::WrapMode::WordChar)
                    .xalign(0.0)
                    .build();
                broken.append(&says);
                broken.append(super::CodeCard::new(&env, &source, "mermaid").widget());
                holder.set_child(Some(&broken));
            }
        }
    });
}
