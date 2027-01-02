//! The line above an object that shows its title in no other place.

use std::sync::Arc;

use cerbo_core::object::{self, ObjectType};
use rune::{Cx, El, Key, TextEdit, TextStyle, Tx, el, icon, row, text, text_input};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx};

use crate::{Flush, Lane, Shell, icons, widgets};

/// The title being edited.
pub(crate) struct TitleEdit {
    uuid: String,
    pub(crate) edit: TextEdit,
}

/// New titles on their way into the vault.
#[derive(Default)]
pub(crate) struct Titles {
    /// Uuids and titles that wait until saves may run.
    waiting: Vec<(String, String)>,
    /// Shared with every rename that runs now.
    running: Arc<()>,
}

pub(crate) const FIELD: &str = "object-title-field";

/// Icon and title of the open object for [`crate::Viewer::header`], then
/// `buttons` of the viewer. A click on the title renames the object.
pub fn object_header(s: &Shell, cx: &mut Cx<Shell>, buttons: Vec<El>) -> El {
    let k = cx.kit();
    let Some(uuid) = s.target().uuid() else {
        return el();
    };
    let shown = s.new_title(uuid).unwrap_or(s.objects().label(uuid));
    let title = match &s.title_edit {
        Some(title) if title.uuid == uuid => field(title, &k),
        _ => row().min_w(0.0).child(name(shown, &k)),
    };
    let on_disk = s.objects().entry(uuid).is_some_and(|e| e.file.is_some());
    row()
        .key("object-header")
        .role("banner")
        .w_full()
        .pt(16.0)
        .px(20.0)
        .pb(8.0)
        .gap(8.0)
        .center_y()
        .child(
            icon(s.objects().icon(uuid), 18.0)
                .color(k.c.text_base)
                .a11y_hidden(),
        )
        .child(title.grow(1.0))
        .children(buttons)
        .children(on_disk.then(|| {
            IconButton::new(&icons::EXTERNAL_LINK)
                .variant(IconButtonVariant::Ghost)
                .label("Open in the default application")
                .help("Open in the default application")
                .on_press(|s: &mut Shell| {
                    if let Some(uuid) = s.target().uuid().map(str::to_owned) {
                        s.open_outside(uuid);
                    }
                })
                .build(&k)
                .key("object-open-outside")
        }))
}

/// `text` as a title.
pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn font() -> TextStyle {
    TextStyle::new(20.0, 600.0).lh(28.0)
}

fn name(title: &str, k: &Kit) -> El {
    text(title.to_owned())
        .key("object-title")
        .role("button")
        .label(title.to_owned())
        .help("Rename")
        .font(font())
        .color(k.c.text_base)
        .truncate()
        .hit_slop_xy(0.0, widgets::slop(k, 28.0))
        .focusable(true)
        .on_press(Shell::edit_title)
}

fn field(title: &TitleEdit, k: &Kit) -> El {
    text_input(&title.edit, font())
        .key(FIELD)
        .label("Title")
        .hit_slop_xy(0.0, widgets::slop(k, 28.0))
        .color(k.c.text_base)
        .on_edit_opt(|s: &mut Shell| s.title_edit.as_mut().map(|t| &mut t.edit))
        .on_input_key(|s: &mut Shell, ev, tx| {
            match ev.key {
                Key::Enter => s.save_title(),
                Key::Escape => s.title_edit = None,
                _ => return false,
            }
            // Rune would give the focus to the nearest button instead.
            tx.blur();
            true
        })
        .on_focus_change(|s: &mut Shell, focused, _| {
            if !focused {
                s.save_title();
            }
        })
}

impl Shell {
    /// Edit the title of the open object in its header. A page has its title in
    /// its text, so there is nothing to do.
    pub(crate) fn edit_title(&mut self, tx: &mut Tx) {
        let Some(uuid) = self.target().uuid().map(str::to_owned) else {
            return;
        };
        if let Some(entry) = self.objects().entry(&uuid).filter(|e| !e.has_page) {
            let title = self.new_title(&uuid).unwrap_or(&entry.title);
            let mut edit = TextEdit::new(title.to_owned());
            edit.set_selection(0, title.len());
            self.title_edit = Some(TitleEdit { uuid, edit });
            if !self.title_stays_behind(tx) {
                tx.focus_when_shown(FIELD, true);
            }
        }
    }

    /// End editing the title without its field. An empty `title` leaves the one
    /// it has.
    pub(crate) fn end_title_with(&mut self, title: &str) {
        if let Some(editing) = &mut self.title_edit {
            editing.edit = TextEdit::new(one_line(title));
            self.save_title();
        }
    }

    /// The title the person gave an object, while it is not written yet.
    fn new_title(&self, uuid: &str) -> Option<&str> {
        let mut waiting = self.titles.waiting.iter();
        let new = waiting.find(|(id, _)| id == uuid)?;
        Some(&new.1)
    }

    /// An empty or an equal title changes nothing.
    pub(crate) fn save_title(&mut self) {
        let Some(TitleEdit { uuid, edit }) = self.title_edit.take() else {
            return;
        };
        let title = edit.text.trim().to_owned();
        if title.is_empty() {
            return;
        }
        self.titles.waiting.retain(|(id, _)| *id != uuid);
        let old = self.objects().entry(&uuid).map(|e| e.title.as_str());
        if old != Some(title.as_str()) {
            self.titles.waiting.push((uuid, title));
            self.tick_titles();
        }
    }

    /// Write the new titles as soon as saves may run. True when there was one.
    pub(crate) fn tick_titles(&mut self) -> bool {
        !self.saves_held() && self.write_titles()
    }

    pub(crate) fn write_titles(&mut self) -> bool {
        let waiting = std::mem::take(&mut self.titles.waiting);
        let any = !waiting.is_empty();
        for (uuid, title) in waiting {
            let running = self.titles.running.clone();
            self.spawn_vault(
                Lane::Files,
                move |_, vault| object::object_rename(&vault.ctx_for(&uuid), &uuid, &title),
                move |s, renamed, tx| {
                    // Dropped also when this is never called.
                    let _running = running;
                    match renamed {
                        Ok(()) => {
                            s.reload_objects();
                            s.written(tx);
                        }
                        Err(e) => s.fail("Could not rename it", e),
                    }
                },
            );
        }
        any
    }

    /// How far writing the new titles is.
    pub(crate) fn titles_flush(&mut self) -> Flush {
        self.tick_titles();
        let titles = &self.titles;
        if titles.waiting.is_empty() && Arc::strong_count(&titles.running) == 1 {
            Flush::Clean
        } else {
            Flush::Saving
        }
    }

    /// Open the file of an attachment in the program the system has for it.
    pub fn open_outside(&mut self, uuid: String) {
        self.spawn_vault(
            Lane::Files,
            move |_, vault| vault.attachment_file(&uuid),
            |s, file, tx| {
                const WHAT: &str = "Could not open the attachment";
                match file {
                    Ok(file) => s.open_file(file, WHAT, tx),
                    Err(e) => s.fail(WHAT, e),
                }
            },
        );
    }

    /// An attachment no viewer shows, which opens in another program.
    pub(crate) fn is_for_outside(&self, target: &crate::Target) -> bool {
        let entry = target.uuid().and_then(|uuid| self.objects().entry(uuid));
        entry.is_some_and(|e| e.object_type == ObjectType::Attachment)
            && self.viewer_for(target).is_none()
    }
}
