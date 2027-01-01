//! What the open vault has for the links and pictures of a text: its objects,
//! its attachments and its prefixes.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cerbo_core::git::{self, lfs};
use cerbo_core::http;
use cerbo_core::object::{self, ObjectEntry, ObjectType};
use cerbo_core::prefix_map::PrefixMap;
use cerbo_core::semantic;
use cerbruno_backend::VaultSession;
use cerbruno_shell::{Event, Lane, Shell};
use rune::Image;

use crate::address::Address;
use crate::syntax::extension;

/// Why the file of an attachment is missing, after "is not downloaded".
pub const ON_THE_SERVER: &str =
    "its bytes are still on the LFS server; the next sync downloads it.";
pub const NOT_DOWNLOADED: &str =
    "Not downloaded: its bytes are still on the LFS server; the next sync downloads it";

/// An attachment of the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub title: String,
    pub path: PathBuf,
    /// Its file holds only a pointer to the bytes on the LFS server.
    pub not_downloaded: bool,
}

/// By its extension: what the image viewer opens.
pub fn is_picture(name: &str) -> bool {
    extension(name).is_some_and(|e| {
        let shown = [
            "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "bmp", "ico",
        ];
        shown.contains(&e.as_str())
    })
}

/// Never changes; a new one with a higher revision takes its place.
#[derive(Default)]
pub struct Known {
    pub revision: u64,
    pub vault: String,
    /// The ids of all its objects.
    objects: HashSet<String>,
    /// `None` until they were looked at.
    attachments: Option<HashMap<String, Attachment>>,
    /// `None` until they were read.
    prefixes: Option<BTreeMap<String, String>>,
    /// Where the objects of the vault are.
    folder: PathBuf,
}

/// What a mention names.
#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Known(String),
    /// The vault has no such prefix.
    Unknown(String),
    /// The prefixes are not read yet.
    Unread,
}

impl Known {
    pub fn address(&self, href: &str) -> Address {
        Address::of(href, &self.vault)
    }

    pub fn has_object(&self, uuid: &str) -> bool {
        self.objects.contains(uuid)
    }

    pub fn attachment(&self, uuid: &str) -> Option<&Attachment> {
        self.attachments.as_ref()?.get(uuid)
    }

    pub fn kind(&self, written: &str) -> Kind {
        let Some(prefixes) = &self.prefixes else {
            return Kind::Unread;
        };
        let (prefix, local) = written.split_once(':').unwrap_or((written, ""));
        match prefixes.get(prefix) {
            Some(namespace) => Kind::Known(format!("{namespace}{local}")),
            None => Kind::Unknown(prefix.to_owned()),
        }
    }

    pub fn attachment_named(&self, title: &str) -> Option<&Attachment> {
        let mut all = self.attachments.iter().flat_map(|a| a.values());
        all.find(|a| a.title == title)
    }

    /// The file `name` in the folder of the page `from`; `None` for a path that
    /// would lead out of it.
    pub fn asset(&self, from: &str, name: &str) -> Option<PathBuf> {
        is_file_name(name).then(|| self.folder.join(from).join("assets").join(name))
    }

    /// The attachment a link leads to.
    pub fn attachment_at(&self, address: &Address) -> Option<&Attachment> {
        match address {
            Address::Object(uuid) => self.attachment(uuid),
            Address::Asset(name) => self.attachment_named(name),
            _ => None,
        }
    }

    /// The file behind a picture's address, if it is one of this vault.
    pub fn picture_file(&self, address: &Address, from: Option<&str>) -> Option<PathBuf> {
        match (self.attachment_at(address), address) {
            (Some(attachment), _) => Some(attachment.path.clone()),
            (None, Address::Asset(name)) => self.asset(from?, name),
            _ => None,
        }
    }
}

/// The picture an address in a text of the object `from` leads to. `None`
/// while it is not known, and when its bytes are not here.
pub fn picture(s: &Shell, address: &Address, from: Option<&str>) -> Option<Image> {
    let library = s.get::<Library>();
    let known = &library.now;
    if known
        .attachment_at(address)
        .is_some_and(|a| a.not_downloaded)
    {
        return None;
    }
    if let Address::Outside(address) = address {
        return library.fetched.get(address).cloned();
    }
    let file = known.picture_file(address, from)?;
    let mut read = library.read.borrow_mut();
    let picture = read
        .entry(file)
        .or_insert_with_key(|file| read_file(s, file));
    Some(picture.clone())
}

/// The picture in `file`, which is read beside the window.
fn read_file(s: &Shell, file: &Path) -> Image {
    waited_for(s, s.images().file(file, DRAWN, 1.0))
}

/// The drawing (SVG) in `file`, made `side` points large: more than
/// `ImageCache::file` gives, which stops at 1024.
pub fn read_drawing(s: &Shell, file: &Path, side: f32) -> Image {
    waited_for(s, s.images().file_scaled(file, side, 1.0))
}

fn waited_for(s: &Shell, image: Image) -> Image {
    s.get::<Library>().wait_for(&image);
    image
}

/// Whether pictures were read since the last time: a picture that is there
/// wakes the window, but does not draw it anew.
pub fn are_read(s: &mut Shell) -> bool {
    let waiting = s.get_mut::<Library>().waiting.get_mut();
    let before = waiting.len();
    waiting.retain(|image| !image.is_ready());
    waiting.len() < before
}

/// The side in points that drawings without a size of their own (SVG) are
/// rasterized for.
const DRAWN: f32 = 1024.0;

pub fn not_downloaded(name: &str) -> String {
    let name = if name.is_empty() { "Attachment" } else { name };
    format!("{name}: not downloaded")
}

/// Not a path that leads out of the folder.
fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name != ".." && !name.contains(['/', '\\'])
}

fn attachments(vault: &VaultSession, uuids: &[(String, String)]) -> HashMap<String, Attachment> {
    let in_git = git::is_git_backed(&vault.root);
    let look = |(uuid, title): &(String, String)| {
        let path = object::attachment_file_path(&vault.ctx_for(uuid), uuid).ok()?;
        let attachment = Attachment {
            title: title.clone(),
            not_downloaded: in_git && lfs::is_not_downloaded(&path),
            path,
        };
        Some((uuid.clone(), attachment))
    };
    uuids.iter().filter_map(look).collect()
}

fn prefixes(vault: &VaultSession) -> Result<BTreeMap<String, String>, String> {
    let map = PrefixMap::load_vault(&vault.index_ctx())?;
    Ok(semantic::query_prefixes(&map, &vault.id)
        .into_iter()
        .collect())
}

/// Holds the [`Known`] of now.
#[derive(Default)]
pub struct Library {
    now: Rc<Known>,
    /// The pictures of files, kept so that they are not read again at each frame.
    read: RefCell<HashMap<PathBuf, Image>>,
    /// Those that are on the screen and still being read.
    waiting: RefCell<Vec<Image>>,
    /// Pictures from the web, and the addresses that were asked for.
    fetched: HashMap<String, Image>,
    asked: HashSet<String>,
}

impl Library {
    fn wait_for(&self, image: &Image) {
        if !image.is_ready() {
            self.waiting.borrow_mut().push(image.clone());
        }
    }
}

pub fn known(s: &Shell) -> &Rc<Known> {
    &s.get::<Library>().now
}

/// Put a new [`Known`] in place, made of the old one by `change`.
fn renew(s: &mut Shell, change: impl FnOnce(&mut Known)) {
    let library = s.get_mut::<Library>();
    let old = &library.now;
    let mut new = Known {
        revision: old.revision + 1,
        vault: old.vault.clone(),
        objects: old.objects.clone(),
        attachments: old.attachments.clone(),
        prefixes: old.prefixes.clone(),
        folder: old.folder.clone(),
    };
    change(&mut new);
    library.now = Rc::new(new);
}

pub fn on_event(s: &mut Shell, event: &Event) {
    match event {
        Event::VaultOpened => {
            let vault = s.vault().map(|v| (v.id.clone(), v.ctx()));
            let revision = known(s).revision + 1;
            let (vault, folder) = vault.map_or_else(Default::default, |(id, ctx)| {
                (id, object::objects_dir(&ctx))
            });
            let now = Rc::new(Known {
                revision,
                vault,
                folder,
                ..Known::default()
            });
            s.insert(Library {
                now,
                ..Library::default()
            });
            objects_changed(s);
            read_prefixes(s);
        }
        Event::VaultClosing => {
            // The revision goes on, or a text would be taken for an old one.
            let revision = known(s).revision + 1;
            s.get_mut::<Library>().now = Rc::new(Known {
                revision,
                ..Known::default()
            });
        }
        Event::ObjectsChanged => {
            objects_changed(s);
            read_prefixes(s);
        }
        Event::PrefixesChanged => read_prefixes(s),
        Event::FilesChanged(uuids) => {
            let is_attachment = |uuid: &String| known(s).attachment(uuid).is_some();
            if uuids.iter().any(is_attachment) {
                forget_pictures(s, uuids);
                look_at_attachments(s);
            }
        }
        _ => {}
    }
}

/// The bytes of these attachments changed.
fn forget_pictures(s: &mut Shell, uuids: &[String]) {
    let library = s.get_mut::<Library>();
    let changed = uuids.iter().filter_map(|uuid| library.now.attachment(uuid));
    for attachment in changed {
        library.read.get_mut().remove(&attachment.path);
    }
}

fn objects_changed(s: &mut Shell) {
    let objects = s.objects().iter().map(|e| e.uuid.clone()).collect();
    renew(s, |known| known.objects = objects);
    look_at_attachments(s);
}

fn look_at_attachments(s: &mut Shell) {
    let is_attachment = |e: &&ObjectEntry| e.object_type == ObjectType::Attachment;
    let all = s.objects().iter().filter(is_attachment);
    let uuids: Vec<_> = all.map(|e| (e.uuid.clone(), e.title.clone())).collect();
    s.spawn_vault(
        Lane::Files,
        move |_, vault| attachments(vault, &uuids),
        |s, found, _| {
            if known(s).attachments.as_ref() != Some(&found) {
                renew(s, |known| known.attachments = Some(found));
            }
        },
    );
}

fn read_prefixes(s: &mut Shell) {
    s.spawn_vault(
        Lane::Files,
        |_, vault| prefixes(vault),
        |s, read, _| match read {
            Ok(prefixes) if known(s).prefixes.as_ref() != Some(&prefixes) => {
                renew(s, |known| known.prefixes = Some(prefixes));
            }
            Ok(_) => {}
            Err(e) => s.fail("Could not read the prefixes of the vault", e),
        },
    );
}

/// The largest picture fetched from the web.
const REMOTE_MAX: u64 = 20 * 1024 * 1024;

/// Get the pictures of the open page that are on the web. Only `https`, as in
/// the old app.
pub fn fetch_pictures(s: &mut Shell, pictures: &[String]) {
    for src in pictures.iter().filter(|src| src.starts_with("https:")) {
        if !s.get_mut::<Library>().asked.insert(src.clone()) {
            continue;
        }
        let src = src.clone();
        s.spawn(
            Lane::Free,
            move |_| (http::fetch_bytes(&src, REMOTE_MAX), src),
            |s, (fetched, src), _| {
                // Without it, the page shows the words written for it.
                if let Ok((bytes, _)) = fetched {
                    let image = s.images().load(bytes);
                    let library = s.get_mut::<Library>();
                    library.wait_for(&image);
                    library.fetched.insert(src, image);
                    // The texts with it are drawn again.
                    renew(s, |_| {});
                }
            },
        );
    }
}
