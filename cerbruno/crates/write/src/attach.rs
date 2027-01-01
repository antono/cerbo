//! Files and fragments dropped on the page or pasted into it. Each becomes an
//! attachment of the vault, and the text gets a reference to it.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use cerbo_core::{http, object};
use cerbruno_backend::{Lane, no_panic};
use cerbruno_shell::{Colors, Mode, QuitCheck, Saved, Shell, Toast, VaultSession};
use rune::text::Affinity;
use rune::{
    Align, ClipboardContent, Cx, DragOperation, DropOffer, El, FileDragId, PointerEvent, Tx, el,
    text,
};
use rune_kit::KitCx;

use crate::format::Change;
use crate::fragment::{self, Fragment, Item};
use crate::{FIELD, Write, change, drawn, paint, preview};

/// The most that is taken at once.
const LIMIT: usize = 256 * 1024 * 1024;

/// A download may take minutes, so nobody waits for it: its link goes into the
/// page also after that was left. Only the end of the app ends it.
pub const QUIT: QuitCheck = QuitCheck {
    applies: |s| Arc::strong_count(&s.get::<Write>().downloading) > 1,
    view: |_, cx| {
        let k = cx.kit();
        text("A file from the web is still being downloaded. It will not be attached.")
            .key("write-quit-note")
            .font(k.ty.ui_compact)
            .color(k.c.text_muted)
            .wrap()
            .w_full()
            .align(Align::Center)
    },
};

/// Something is dragged over the page.
#[derive(Default)]
pub struct Over {
    /// The caret where it would go, in the window; `None` is where the caret
    /// of the text is.
    pub place: Option<[f32; 4]>,
}

/// A place in the text that the pointer shows.
#[derive(Clone, Copy)]
struct Spot {
    at: usize,
    /// What the references begin with there.
    gap: &'static str,
    /// The row of the picture or table under the pointer, in the window.
    row: Option<[f32; 4]>,
}

/// Where the references go.
pub struct Goal {
    vault: Arc<VaultSession>,
    page: String,
    title: String,
    /// The text and the place in it, as they were.
    text: String,
    place: (usize, usize),
    gap: &'static str,
}

impl Goal {
    fn new(s: &Shell, spot: Option<Spot>) -> Option<Goal> {
        let (doc, vault) = (s.doc()?, s.vault()?);
        Some(Goal {
            vault: vault.clone(),
            page: doc.uuid().to_owned(),
            title: s.objects().label(doc.uuid()).to_owned(),
            text: doc.text().to_owned(),
            place: spot.map_or(doc.edit().range(), |spot| (spot.at, spot.at)),
            gap: spot.map_or("", |spot| spot.gap),
        })
    }

    fn in_open_vault(&self, s: &Shell) -> bool {
        s.vault().is_some_and(|v| v.id == self.vault.id)
    }

    /// The place in `text`, which the page has now; `None` when there was an
    /// edit right there.
    fn place_in(&self, text: &str) -> Option<(usize, usize)> {
        let (from, to) = self.place;
        if text == self.text {
            return Some(self.place);
        }
        let (head, tail) = preview::unchanged(&self.text, text);
        if head >= to {
            return Some(self.place);
        }
        if self.text.len() - tail <= from {
            let moved = |at: usize| at + text.len() - self.text.len();
            return Some((moved(from), moved(to)));
        }
        None
    }

    /// The place in the page on the screen; `None` when another one is open.
    /// An edit right there leaves the place to the caret.
    fn on_screen(&self, s: &Shell) -> Option<(usize, usize)> {
        let doc = s.doc().filter(|d| d.uuid() == self.page)?;
        let place = self.place_in(doc.text());
        self.in_open_vault(s)
            .then(|| place.unwrap_or_else(|| doc.edit().range()))
    }

    /// Write `with` into the file of the page, which was left meanwhile. After
    /// an edit right there it goes behind that.
    fn write(&self, with: &str) -> Result<(), String> {
        let before = self.vault.read(&self.page)?;
        let (from, to) = self.place_in(&before).unwrap_or_else(|| {
            let (_, tail) = preview::unchanged(&self.text, &before);
            (before.len() - tail, before.len() - tail)
        });
        let mut after = before.clone();
        after.replace_range(from..to, with);
        match self.vault.save(&self.page, &after, &before)? {
            Saved::Yes => Ok(()),
            Saved::ChangedElsewhere => Err("the page changed at the same moment".into()),
        }
    }
}

/// The page takes what is dropped on it.
pub fn target(page: El) -> El {
    page.on_drop_files(|s: &mut Shell, files: &[PathBuf], tx| {
        let items = files.iter().cloned().map(Item::File).collect();
        at_drop_point(s, tx, move |s, goal, tx| store(s, goal, items, tx));
        s.get_mut::<Write>().over = None;
    })
    .on_drop_offer(|s: &mut Shell, offer: &DropOffer, tx| {
        s.get_mut::<Write>().over = None;
        let (id, wanted) = (offer.id(), Form::wanted(offer));
        at_drop_point(s, tx, move |s, goal, tx| {
            read(s, id, wanted, Fragment::default(), goal, tx);
        });
    })
    .on_drop_hover(|s: &mut Shell, over, _| {
        s.get_mut::<Write>().over = over.then(Over::default);
    })
    .on_drop_move(hover)
}

/// Follow the drag with a caret where the reference would go.
fn hover(s: &mut Shell, at: PointerEvent, tx: &mut Tx) {
    let at = at.window();
    spot_at(s, (at.x, at.y), tx, |s, spot, tx| {
        let show = |s: &mut Shell, place| {
            if let Some(over) = &mut s.get_mut::<Write>().over {
                over.place = place;
            }
        };
        let Some(spot) = spot else {
            return show(s, None);
        };
        if let Some([left, top, _, height]) = spot.row {
            // The line itself is not shown: the caret is on the one below.
            return show(s, Some([left, top + height, 0.0, paint::LINE]));
        }
        tx.text_caret_geometry(
            FIELD,
            spot.at,
            Affinity::Downstream,
            move |s: &mut Shell, g, _| {
                show(s, g.map(|g| g.rect));
            },
        );
    });
}

/// Go on with the place under the pointer.
fn at_drop_point(s: &Shell, tx: &mut Tx, then: impl FnOnce(&mut Shell, Goal, &mut Tx) + 'static) {
    // Without a point it is beside the text.
    let at = tx.drop_point().map(|p| p.window());
    let at = at.map_or((-1.0, -1.0), |at| (at.x, at.y));
    spot_at(s, at, tx, move |s, spot, tx| {
        if let Some(goal) = Goal::new(s, spot) {
            then(s, goal, tx);
        }
    });
}

/// Go on with the place in the text at a point of the window; `None` when the
/// point is beside the text.
fn spot_at(
    s: &Shell,
    (x, y): (f32, f32),
    tx: &mut Tx,
    then: impl FnOnce(&mut Shell, Option<Spot>, &mut Tx) + 'static,
) {
    let holds = move |[left, top, width, height]: [f32; 4]| {
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    };
    // The kit tells the nearest character, however far away it is, and nothing
    // of what is drawn between the lines. It answers all the questions one
    // after the other.
    let inside = Rc::new(Cell::new(false));
    let known = inside.clone();
    tx.read_layout(FIELD, move |_: &mut Shell, rect, _| {
        known.set(rect.is_some_and(holds));
    });
    let drawn = Rc::new(Cell::new(None));
    for row in drawn::rows(&s.get::<Write>().sheet.borrow()) {
        let known = drawn.clone();
        tx.read_layout(row.key, move |_: &mut Shell, rect, _| {
            if let Some(rect) = rect.filter(|rect| holds(*rect)) {
                known.set(Some(Spot {
                    at: row.end,
                    gap: row.gap,
                    row: Some(rect),
                }));
            }
        });
    }
    tx.text_offset_at(FIELD, x, y, move |s: &mut Shell, at, tx| {
        let in_text = at.map(|at| Spot {
            at,
            gap: "",
            row: None,
        });
        let spot = drawn.get().or(in_text);
        then(s, spot.filter(|_| inside.get()), tx);
    });
}

/// A form of a dragged fragment, as another program offers it.
#[derive(Debug, Clone)]
enum Form {
    /// Its mime type and extension.
    Picture(&'static str, &'static str),
    Uris,
    Html,
    Text(&'static str),
}

impl Form {
    /// What to read of the offer, one after the other.
    fn wanted(offer: &DropOffer) -> Vec<Form> {
        let picture = fragment::PICTURES
            .iter()
            .find(|(mime, _)| offer.has_mime(mime));
        if let Some((mime, extension)) = picture {
            return vec![Form::Picture(mime, extension)];
        }
        let mut forms = Vec::new();
        if offer.has_mime("text/uri-list") {
            forms.push(Form::Uris);
        }
        if offer.has_mime("text/html") {
            forms.push(Form::Html);
        }
        let texts = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
        forms.extend(
            texts
                .into_iter()
                .find(|mime| offer.has_mime(mime))
                .map(Form::Text),
        );
        forms
    }

    fn mime(&self) -> &'static str {
        match self {
            Form::Picture(mime, _) | Form::Text(mime) => mime,
            Form::Uris => "text/uri-list",
            Form::Html => "text/html",
        }
    }
}

/// Read the forms, then store what they are.
fn read(
    s: &mut Shell,
    id: FileDragId,
    mut forms: Vec<Form>,
    mut found: Fragment,
    goal: Goal,
    tx: &mut Tx,
) {
    if forms.is_empty() {
        tx.finish_drop(id, Some(DragOperation::Copy));
        return store(s, goal, found.items(), tx);
    }
    let form = forms.remove(0);
    let mime = form.mime();
    tx.read_drop_format(id, mime, LIMIT, move |s: &mut Shell, bytes, tx| {
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(e) => {
                tx.finish_drop(id, None);
                return s.fail("Could not attach what was dropped", format!("{e:?}"));
            }
        };
        let text = || {
            String::from_utf8_lossy(&bytes)
                .trim_end_matches('\0')
                .to_owned()
        };
        match form {
            Form::Picture(_, extension) => {
                tx.finish_drop(id, Some(DragOperation::Copy));
                let name = fragment::made_name("dropped", extension);
                return store(s, goal, vec![Item::Bytes { name, bytes }], tx);
            }
            Form::Uris => found.uris = text(),
            Form::Html => found.html = text(),
            Form::Text(_) => found.text = text(),
        }
        read(s, id, forms, found, goal, tx);
    });
}

/// Files and pictures of the clipboard; false leaves the rest to the field.
pub fn paste(s: &mut Shell, content: &ClipboardContent, tx: &mut Tx) -> bool {
    let files = content.files();
    let items = if !files.is_empty() {
        files.iter().cloned().map(Item::File).collect()
    } else if let Some(image) = content.image() {
        vec![Item::Bytes {
            name: fragment::made_name("pasted", "png"),
            bytes: image.png().to_vec(),
        }]
    } else {
        return is_refused(s, content);
    };
    if let Some(goal) = Goal::new(s, None) {
        store(s, goal, items, tx);
    }
    true
}

/// Only a picture is in the clipboard, and the kit did not take it: it takes
/// PNG up to 32 MB. Without a word it would look as if nothing was pasted.
fn is_refused(s: &mut Shell, content: &ClipboardContent) -> bool {
    let offered = content.offered_types();
    let has = |start: &str| offered.iter().any(|mime| mime.starts_with(start));
    if !has("image/") || !content.text().trim().is_empty() {
        return false;
    }
    let why = if has("image/png") {
        "It is too large or damaged."
    } else {
        "Its format cannot be pasted."
    };
    let instead = "Drop the file of the picture on the page instead.";
    s.fail("Could not paste the picture", format!("{why} {instead}"));
    true
}

/// What was stored, and what was not and why.
#[derive(Default)]
struct Outcome {
    references: Vec<String>,
    failed: Vec<(String, String)>,
}

fn store(s: &mut Shell, goal: Goal, items: Vec<Item>, tx: &mut Tx) {
    if items.is_empty() {
        return;
    }
    tx.focus(FIELD, false);
    let from_web = items.iter().any(|item| matches!(item, Item::Web(_)));
    let named = items.into_iter().map(|item| (shown_name(&item), Ok(item)));
    let found: Vec<Found> = named.collect();
    if !from_web {
        return put(s, goal, found);
    }
    let downloading = s.get::<Write>().downloading.clone();
    // Not only for the open vault: the person may be in another one by then.
    s.spawn(
        // A download may not hold up the saves of the page.
        Lane::Free,
        move |_| -> Vec<Found> {
            let fetch = |item| no_panic(|| fetched(item));
            let found = found.into_iter();
            found
                .map(|(name, item)| (name, item.and_then(fetch)))
                .collect()
        },
        move |s, found, _| {
            drop(downloading);
            put(s, goal, found);
        },
    );
}

/// What to store and its name for the person, or why it cannot be.
pub type Found = (String, Result<Item, String>);

fn put(s: &mut Shell, goal: Goal, found: Vec<Found>) {
    s.get_mut::<Write>().attaching.push((goal, found));
    write(s);
}

/// Store what waits for it, unless git is at work in the vault. Whether some of
/// it is not stored, or not in its page, yet.
pub fn write(s: &mut Shell) -> bool {
    if !s.saves_held() {
        write_now(s);
    }
    let write = s.get::<Write>();
    !write.attaching.is_empty() || Arc::strong_count(&write.storing) > 1
}

/// Store it although git may still run: the vault closes.
pub fn write_now(s: &mut Shell) {
    for (goal, found) in std::mem::take(&mut s.get_mut::<Write>().attaching) {
        let storing = s.get::<Write>().storing.clone();
        let (vault, page) = (goal.vault.clone(), goal.page.clone());
        s.spawn(
            Lane::Files,
            move |_| {
                let ctx = vault.ctx_for(&page);
                let mut outcome = Outcome::default();
                for (name, item) in found {
                    let store = |item| no_panic(|| stored(&ctx, &page, item));
                    match item.and_then(store) {
                        Ok(reference) => outcome.references.push(reference),
                        Err(e) => outcome.failed.push((name, e)),
                    }
                }
                outcome
            },
            move |s, outcome, tx| {
                drop(storing);
                finish(s, goal, outcome, tx);
            },
        );
    }
}

/// An address of the web as the file it leads to.
fn fetched(item: Item) -> Result<Item, String> {
    let Item::Web(address) = item else {
        return Ok(item);
    };
    let (bytes, kind) = http::fetch_bytes(&address, LIMIT as u64)?;
    let fallback = fragment::made_name("dropped", "");
    let name = http::fetched_file_name(&address, kind.as_deref(), &fallback);
    Ok(Item::Bytes { name, bytes })
}

fn shown_name(item: &Item) -> String {
    match item {
        Item::File(path) => file_name(path),
        Item::Bytes { name, .. } => name.clone(),
        Item::Web(address) | Item::Refused(address) => address.clone(),
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Store it in the vault; the reference to it.
fn stored(ctx: &cerbo_core::CerboContext, page: &str, item: Item) -> Result<String, String> {
    match item {
        Item::File(path) if path.is_dir() => Err("it is a folder".into()),
        Item::File(path) => {
            let uuid = object::attachment_add(ctx, page, &path)?;
            Ok(fragment::reference(&file_name(&path), &uuid))
        }
        Item::Bytes { name, bytes } => {
            let uuid = object::attachment_add_bytes_to_page(ctx, Some(page), &name, &bytes)?;
            Ok(fragment::reference(&name, &uuid))
        }
        Item::Web(_) | Item::Refused(_) => Err("only files and web links can be attached".into()),
    }
}

/// Refer to what was stored, and tell what was not.
fn finish(s: &mut Shell, goal: Goal, outcome: Outcome, tx: &mut Tx) {
    for (name, why) in outcome.failed {
        s.fail(&format!("Could not attach {name}"), why);
    }
    let count = outcome.references.len();
    if count == 0 {
        return;
    }
    if goal.in_open_vault(s) {
        s.reload_objects();
        s.written(tx);
    }
    let with = format!("{}{}", goal.gap, outcome.references.join("\n"));
    if goal.on_screen(s).is_some() {
        return link(s, goal, with, count, tx);
    }
    s.after_hold(move |s, tx| link(s, goal, with, count, tx), tx);
}

/// Write the references `with` to `count` files into their page, wherever the
/// person is by now.
fn link(s: &mut Shell, goal: Goal, with: String, count: usize, tx: &mut Tx) {
    if let Some((from, to)) = goal.on_screen(s) {
        return match s.mode() {
            Mode::Write => insert(s, from..to, with, tx),
            // The page is only read now, and has no caret to move.
            Mode::Read => s.doc_replace(from..to, &with, tx),
        };
    }
    let storing = s.get::<Write>().storing.clone();
    s.spawn(
        Lane::Files,
        move |_| (no_panic(|| goal.write(&with)), goal),
        move |s, (linked, goal), tx| {
            drop(storing);
            let title = &goal.title;
            match linked {
                Ok(()) => s.toast(Toast {
                    title: format!("Attached {count} file(s) to “{title}”"),
                    ..Toast::default()
                }),
                Err(e) => s.fail(
                    &format!("Stored {count} attachment(s)"),
                    format!("But they could not be linked in “{title}”: {e}"),
                ),
            }
            if goal.in_open_vault(s) {
                s.written(tx);
            }
        },
    );
}

/// Write `with` as one step, with the caret after it.
pub fn insert(s: &mut Shell, range: std::ops::Range<usize>, with: String, tx: &mut Tx) {
    let end = range.start + with.len();
    let made = Change {
        range,
        with,
        select: (end, end),
    };
    change(s, made, tx);
    tx.focus_and_reveal(FIELD, false);
}

/// The caret where a drop would go.
pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let over = s.get::<Write>().over.as_ref();
    let Some([x, y, _, h]) = over.and_then(|over| over.place) else {
        return;
    };
    let k = cx.kit();
    let caret = el()
        .key("write-drop-caret")
        .size(2.0, h)
        .fill(k.c.bg_accent)
        .pin(Some(x), Some(y), None, None);
    layer.push(caret);
}

/// The page while something is dragged over it.
pub fn outlined(page: El, k: &rune_kit::Kit) -> El {
    page.fill(k.ext::<Colors>().editor.mix(k.c.bg_accent, 0.06))
        .border(2.0, k.c.bg_accent)
        .border_dash(6.0, 4.0)
}
