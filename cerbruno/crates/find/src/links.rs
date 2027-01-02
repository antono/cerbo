//! The Links tab: which objects link here, what this one links to, and the
//! notes close to it in meaning.

use cerbo_core::object::ObjectType;
use cerbo_core::semantic::BacklinkEntry;
use cerbruno_backend::index::{self, ASK_AGAIN, IndexError};
use cerbruno_shell::{Colors, Event, How, Lane, Shell, Tab, Target, icons, widgets};
use rune::{Cx, El, TextStyle, Tx, col, icon, row, text};
use rune_kit::{Kit, KitCx};

use crate::similar;

pub const TAB: Tab = Tab {
    id: "links",
    title: "Links",
    icon: &icons::LINK,
    order: 2,
    badge: |_| None,
    view,
};

/// One of the two lists.
#[derive(Default)]
enum List {
    #[default]
    Loading,
    Ready(Vec<BacklinkEntry>),
    Failed(IndexError),
}

#[derive(Default)]
pub struct Links {
    /// The object the lists are of.
    uuid: Option<String>,
    to: List,
    from: List,
    /// Something changed since they were read.
    stale: bool,
    asking: bool,
    /// When to ask again, because the index was busy.
    again: Option<f64>,
}

/// The object whose links are on screen now.
pub fn shown(s: &Shell) -> Option<&str> {
    s.target().uuid().filter(|_| s.tab() == Some(TAB.id))
}

pub fn changed(s: &mut Shell) {
    s.get_mut::<Links>().stale = true;
}

/// Load what is shown and not loaded yet: a hidden tab costs nothing.
pub fn tick(s: &mut Shell, clock: f64, _: &mut Tx) -> bool {
    let Some(uuid) = shown(s).map(str::to_owned) else {
        return false;
    };
    let links = s.get_mut::<Links>();
    let is_new = links.uuid.as_ref() != Some(&uuid);
    if is_new {
        *links = Links {
            uuid: Some(uuid.clone()),
            ..Links::default()
        };
    } else {
        let due = links.again.is_some_and(|at| clock >= at);
        if links.asking || !(links.stale || due) {
            return false;
        }
    }
    links.asking = true;
    links.stale = false;
    links.again = None;
    let asked = uuid.clone();
    s.spawn_vault(
        Lane::Index,
        move |_, vault| {
            let to = index::links_to(vault, &uuid);
            (to, index::links_from(vault, &uuid))
        },
        move |s, (to, from), tx| {
            let links = s.get_mut::<Links>();
            // The person went on to another object.
            if links.uuid.as_ref() != Some(&asked) {
                return;
            }
            links.asking = false;
            let busy = |r: &Result<_, IndexError>| matches!(r, Err(IndexError::Busy));
            if busy(&to) || busy(&from) {
                let at = tx.clock() + ASK_AGAIN.as_secs_f64();
                links.again = Some(at);
                tx.wake_at(at);
            }
            let list = |r: Result<_, _>| r.map_or_else(List::Failed, List::Ready);
            links.to = list(to);
            links.from = list(from);
        },
    );
    is_new
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let links = s.get::<Links>();
    let is_page = s
        .target()
        .uuid()
        .and_then(|uuid| s.objects().entry(uuid))
        .is_some_and(crate::titles::is_page);
    col()
        .w_full()
        .padding(12.0)
        .gap(20.0)
        .child(section(
            "Backlinks",
            list(s, "to", &links.to, "Backlinks", "No pages link here.", &k),
            &k,
        ))
        .child(section(
            "Outgoing links",
            list(
                s,
                "from",
                &links.from,
                "Outgoing links",
                "This page links to no pages.",
                &k,
            ),
            &k,
        ))
        // Only the texts of pages are compared.
        .children(is_page.then(|| section("Similar notes", similar::view(s, &k), &k)))
}

fn section(title: &'static str, content: El, k: &Kit) -> El {
    col()
        .role("region")
        .label(title)
        .w_full()
        .gap(6.0)
        .child(
            text(title.to_uppercase())
                .label(title)
                .role("heading")
                .font(TextStyle::new(11.0, 600.0).lh(16.0))
                .color(k.c.text_muted)
                .px(8.0),
        )
        .child(content)
}

/// A line of text in place of a list.
pub fn said(words: impl Into<String>, k: &Kit) -> El {
    text(words.into())
        .role("status")
        .font(k.ty.ui.lh(18.0))
        .color(k.c.text_muted)
        // An error may hold a long path.
        .wrap_anywhere()
        .px(8.0)
}

fn list(s: &Shell, id: &str, list: &List, what: &str, empty: &str, k: &Kit) -> El {
    match list {
        List::Loading => said(format!("Loading {}…", what.to_lowercase()), k),
        List::Failed(IndexError::Busy) => said(busy(what), k),
        List::Failed(e) => said(format!("{what} are unavailable: {e}"), k),
        List::Ready(entries) if entries.is_empty() => said(empty, k),
        List::Ready(entries) => {
            let entries = entries.iter().enumerate();
            col()
                .role("list")
                .label(what.to_owned())
                .w_full()
                .children(entries.map(|(i, e)| entry(s, format!("find-{id}-{i}"), e, k)))
        }
    }
}

pub fn busy(what: &str) -> String {
    format!("{what} are temporarily unavailable: another Cerbo process is using the index.")
}

fn entry(s: &Shell, key: String, entry: &BacklinkEntry, k: &Kit) -> El {
    // The title may have changed since the index was asked.
    let title = match s.objects().entry(&entry.uuid) {
        Some(e) => e.title.clone(),
        None => entry.title.clone(),
    };
    let is_view = entry.object_type == ObjectType::View;
    let (label, help) = if is_view {
        (format!("View {title}"), format!("View: {title}"))
    } else {
        (title.clone(), title.clone())
    };
    let uuid = entry.uuid.clone();
    let mark = (entry.object_type != ObjectType::Note).then(|| {
        icon(icons::of(entry.object_type), 14.0)
            .color(k.c.icon_muted)
            .key(format!("{key}-icon"))
            .a11y_hidden()
    });
    line(k)
        .key(key)
        .label(label)
        .help(help)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            if is_view {
                s.emit(Event::ShowView(uuid.clone()), tx);
            } else {
                s.open(Target::object(uuid.clone()), How::Push, tx);
            }
        })
        .children(mark)
        .child(text(title).font(k.ty.ui).color(k.c.text_base).truncate())
}

/// An entry of a list of this tab.
pub fn line(k: &Kit) -> El {
    row()
        .role("button")
        .focusable(true)
        .w_full()
        .h(widgets::target(k, 28.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.sm)
        .hover_fill(k.ext::<Colors>().accent)
}
