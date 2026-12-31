//! The pictures of the open page: where each comes from, read beside the
//! window.

use std::collections::HashMap;
use std::path::PathBuf;

use cerbo_core::{http, layout, object, uri};
use cerbruno_backend::{Backend, Lane, VaultSession};
use cerbruno_shell::{Images, Shell};
use rune::Image;

use crate::{PAGE_WIDTH, Write};

/// The largest picture fetched from the web.
const FETCH_LIMIT: u64 = 32 * 1024 * 1024;
/// Device pixels per point the pictures are read for.
const SCALE: f32 = 2.0;

pub enum Source {
    /// Nobody knows yet, or there is nothing to show: its Markdown stays.
    Unknown,
    Reading(Image),
    Shown(Image),
    /// An attachment whose bytes are still on the LFS server.
    NotDownloaded,
}

/// The pictures of the open page by the address in its text.
pub type Pictures = HashMap<String, Source>;

enum Found {
    File(PathBuf),
    Bytes(Vec<u8>),
    NotDownloaded,
    Nothing,
}

/// Look up the pictures of the page that nobody looked up yet.
pub fn load(s: &mut Shell) {
    let write = s.get_mut::<Write>();
    let mut wanted = Vec::new();
    for piece in &write.sheet.get_mut().preview().pieces {
        for picture in &piece.shown.pictures {
            if !write.pictures.contains_key(&picture.src) {
                write.pictures.insert(picture.src.clone(), Source::Unknown);
                wanted.push(picture.src.clone());
            }
        }
    }
    let Some(page) = s.doc().map(|d| d.uuid().to_owned()) else {
        return;
    };
    for src in wanted {
        let lane = match src.starts_with("https://") {
            true => Lane::Free,
            false => Lane::Files,
        };
        let from = page.clone();
        s.spawn_vault(
            lane,
            move |backend, vault| (find(backend, vault, &from, &src), src),
            {
                let page = page.clone();
                move |s, (found, src), _| {
                    if s.doc().is_none_or(|d| d.uuid() != page) {
                        return;
                    }
                    let source = source(s.images(), found);
                    s.get_mut::<Write>().pictures.insert(src, source);
                }
            },
        );
    }
}

/// Objects came or changed, such as after a sync: look again at what could not
/// be shown.
pub fn look_again(s: &mut Shell) {
    let pictures = &mut s.get_mut::<Write>().pictures;
    pictures.retain(|_, source| matches!(source, Source::Reading(_) | Source::Shown(_)));
    load(s);
}

/// Show the pictures that were read meanwhile; whether there are any.
pub fn show_read(pictures: &mut Pictures) -> bool {
    let mut any = false;
    for source in pictures.values_mut() {
        if let Source::Reading(image) = source
            && image.is_ready()
        {
            *source = match image.error() {
                None => Source::Shown(image.clone()),
                Some(_) => Source::Unknown,
            };
            any = true;
        }
    }
    any
}

fn source(images: &Images, found: Found) -> Source {
    match found {
        Found::File(path) => Source::Reading(images.file_scaled(path, PAGE_WIDTH, SCALE)),
        Found::Bytes(bytes) => Source::Reading(images.load_scaled(bytes, PAGE_WIDTH, SCALE)),
        Found::NotDownloaded => Source::NotDownloaded,
        Found::Nothing => Source::Unknown,
    }
}

fn find(_: &Backend, vault: &VaultSession, page: &str, src: &str) -> Found {
    if src.starts_with("https://") {
        let fetched = http::fetch_bytes(src, FETCH_LIMIT);
        return fetched.map_or(Found::Nothing, |(bytes, _)| Found::Bytes(bytes));
    }
    if let Some(uuid) = uri::object_uuid_in(src, &vault.id) {
        let ctx = vault.ctx_for(&uuid);
        if object::attachment_not_downloaded(&ctx, &uuid) {
            return Found::NotDownloaded;
        }
        return object::attachment_file_path(&ctx, &uuid).map_or(Found::Nothing, Found::File);
    }
    // Old versions of Cerbo kept the files of a page beside it.
    let file = src.strip_prefix("assets/").map(http::percent_decode);
    let Some(Ok(name)) = file else {
        return Found::Nothing;
    };
    let folder = layout::object_dir(&vault.ctx_for(page).config_dir, page).join("assets");
    let path = folder.join(name);
    // A name with `..` may not lead out of the folder.
    let inside = |path: &PathBuf| {
        let (path, folder) = (path.canonicalize().ok()?, folder.canonicalize().ok()?);
        path.starts_with(folder).then_some(path)
    };
    inside(&path).map_or(Found::Nothing, Found::File)
}
