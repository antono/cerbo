//! Files, pictures and links that are dropped or pasted into the text.

use crate::text::attach::{Item, fragment_name, is_web, picture_in, picture_types, uris};
use crate::view::Editor;
use adw::prelude::*;
use cerbo_ui::AreaCx;
use gtk::{gdk, gio, glib};
use std::rc::Rc;

const LIST: &str = "text/uri-list";
const HTML: &str = "text/html";
const TEXT: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];
/// Nobody drops more than this as bare data; files have no limit here.
const LARGEST: usize = 256 << 20;

/// Take what other programs drop on the text. `done` gets what to store, and
/// where. Drags that began in Cerbo stay with the text view.
pub fn accept_drops(view: &Editor, done: impl Fn(Vec<Item>, usize) + 'static) {
    let done = Rc::new(done);
    let types = gdk::ContentFormats::builder().add_type(gdk::FileList::static_type()).add_mime_type(LIST);
    let types = picture_types().fold(types, |t, mime| t.add_mime_type(mime)).add_mime_type(HTML);
    let types = TEXT.iter().fold(types, |t, mime| t.add_mime_type(*mime)).build();
    let target =
        gtk::DropTargetAsync::new(Some(types), gdk::DragAction::COPY | gdk::DragAction::MOVE | gdk::DragAction::LINK);
    target.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (v, look) = (view.clone(), |v: &Editor, at: Option<usize>| {
        v.show_drop(at);
        if at.is_some() { v.widget().add_css_class("editor-drop") } else { v.widget().remove_css_class("editor-drop") }
    });
    target.connect_accept(move |target, drop| {
        drop.drag().is_none() && v.doc().exact && target.formats().is_some_and(|f| f.match_(&drop.formats()))
    });
    let v = view.clone();
    target.connect_drag_enter(move |_, _, x, y| {
        look(&v, Some(v.byte_at(x, y)));
        gdk::DragAction::COPY
    });
    let v = view.clone();
    target.connect_drag_motion(move |_, _, x, y| {
        look(&v, Some(v.byte_at(x, y)));
        gdk::DragAction::COPY
    });
    let v = view.clone();
    target.connect_drag_leave(move |_, _| look(&v, None));
    let v = view.clone();
    target.connect_drop(move |_, drop, x, y| {
        let at = v.byte_at(x, y);
        look(&v, None);
        let (drop, done) = (drop.clone(), done.clone());
        glib::spawn_future_local(async move {
            let items = read(&drop).await;
            drop.finish(if items.is_empty() { gdk::DragAction::empty() } else { gdk::DragAction::COPY });
            if !items.is_empty() {
                done(items, at);
            }
        });
        true
    });
    view.text_view().add_controller(target);
}

async fn bytes(drop: &gdk::Drop, mime: &str) -> Option<Vec<u8>> {
    let (stream, _) = drop.read_future(&[mime], glib::Priority::DEFAULT).await.ok()?;
    let mut all = Vec::new();
    loop {
        let part = stream.read_bytes_future(1 << 20, glib::Priority::DEFAULT).await.ok()?;
        if part.is_empty() {
            return Some(all);
        }
        all.extend_from_slice(&part);
        if all.len() > LARGEST {
            return None;
        }
    }
}

/// The best form of what is dropped: files, then an address, then a picture,
/// then the text itself.
async fn read(drop: &gdk::Drop) -> Vec<Item> {
    let formats = drop.formats();
    let has = |mime: &str| formats.contain_mime_type(mime);
    let now = glib::DateTime::now_local().or_else(|_| glib::DateTime::now_utc());
    let Ok(now) = now else { return Vec::new() };
    let fallback = || fragment_name("", "dropped", &now);
    if has(LIST)
        && let Some(list) = bytes(drop, LIST).await
    {
        let list = String::from_utf8_lossy(&list).into_owned();
        let items: Vec<Item> = uris(&list)
            .filter_map(|uri| match gio::File::for_uri(uri).path() {
                Some(path) => Some(Item::File(path)),
                None => is_web(uri).then(|| Item::Web { url: uri.to_owned(), fallback: fallback() }),
            })
            .collect();
        if !items.is_empty() {
            return items;
        }
    } else if formats.contains_type(gdk::FileList::static_type())
        && let Ok(value) = drop.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT).await
        && let Ok(list) = value.get::<gdk::FileList>()
    {
        let items: Vec<Item> = list.files().iter().filter_map(|f| f.path()).map(Item::File).collect();
        if !items.is_empty() {
            return items;
        }
    }
    let html = if has(HTML) { bytes(drop, HTML).await } else { None };
    if let Some(url) = html.as_ref().and_then(|h| picture_in(&String::from_utf8_lossy(h))) {
        return vec![Item::Web { url, fallback: fallback() }];
    }
    let named = |mime: &str, bytes: Vec<u8>| vec![Item::Bytes { name: fragment_name(mime, "dropped", &now), bytes }];
    if let Some(mime) = picture_types().find(|m| has(m))
        && let Some(picture) = bytes(drop, mime).await
    {
        return named(mime, picture);
    }
    if let Some(html) = html {
        return named(HTML, html);
    }
    let Some(mime) = TEXT.into_iter().find(|m| has(m)) else { return Vec::new() };
    let Some(text) = bytes(drop, mime).await.filter(|t| !t.is_empty()) else { return Vec::new() };
    let address = String::from_utf8_lossy(&text).trim().to_owned();
    if is_web(&address) {
        return vec![Item::Web { url: address, fallback: fallback() }];
    }
    named("text/plain", text)
}

/// One stored item: what to call it, and its uuid or what went wrong.
pub type Stored = (String, Result<String, String>);

/// Store the items one after the other, in order.
pub async fn store(cx: &AreaCx, vault: &str, page: &str, items: Vec<Item>) -> Vec<Stored> {
    let mut all = Vec::with_capacity(items.len());
    for item in items {
        let name = item.name();
        let (vault, page) = (vault.to_owned(), page.to_owned());
        let answer = match item {
            // A download may take minutes; saves must not wait for it.
            Item::Web { url, fallback } => cx
                .wait(move |s| s.attachment_fetch(&vault, Some(&page), &url, &fallback))
                .await
                .map(|f| (f.name, f.uuid)),
            Item::File(path) => {
                write(cx, move |s| s.attachment_add(&vault, Some(&page), &path)).await.map(|uuid| (name.clone(), uuid))
            }
            Item::Bytes { bytes, .. } => {
                let called = name.clone();
                write(cx, move |s| s.attachment_add_bytes(&vault, Some(&page), &called, &bytes))
                    .await
                    .map(|uuid| (name.clone(), uuid))
            }
        };
        all.push(match answer {
            Ok((name, uuid)) => (name, Ok(uuid)),
            Err(e) => (name, Err(e.to_string())),
        });
    }
    all
}

async fn write<T: Send + 'static>(
    cx: &AreaCx,
    work: impl FnOnce(&cerbo_services::Services) -> cerbo_services::ServiceResult<T> + Send + 'static,
) -> cerbo_services::ServiceResult<T> {
    let (tx, rx) = relm4::tokio::sync::oneshot::channel();
    cx.write(work, move |answer| drop(tx.send(answer)));
    rx.await.unwrap_or_else(|_| Err("the app is ending".into()))
}
