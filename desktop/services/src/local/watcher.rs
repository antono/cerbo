//! The file watcher of the open vault. `vault_open` starts it.
//!
//! Three workers hear of changes, each on a thread of its own: one keeps the
//! index current (`index.rs`), one reports pages whose text changed, one
//! reports changes to what the lists show. All end when the watcher is dropped.

use super::index::{self, IndexStatus};
use super::lock;
use crate::{AppEvent, EventSink, ServiceResult, Services};
use cerbo_core::CerboContext;
use cerbo_core::object::{self, ObjectMeta, ObjectType};
use notify::event::{AccessKind, AccessMode};
use notify::{EventKind, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Quiet time before page and list changes are reported, so an atomic save
/// (temp file, rename) or a burst of writes becomes one event.
const CHANGE_DEBOUNCE: Duration = Duration::from_millis(200);

/// The vault that is open.
pub(crate) struct OpenVault {
    pub id: String,
    pub status: Arc<Mutex<IndexStatus>>,
    /// Watcher events were lost or an update failed: the next index update
    /// must look at everything. One per opening, so the worker of the vault
    /// before cannot clear it.
    pub full_scan_needed: Arc<AtomicBool>,
    _watcher: notify::RecommendedWatcher,
}

/// The page texts this app wrote and the watcher has not reported yet, by
/// vault and page.
#[derive(Default)]
pub(crate) struct OwnWrites(Mutex<HashMap<(String, String), Vec<String>>>);

impl OwnWrites {
    /// Call before the file is written.
    pub fn expect(&self, vault: &str, uuid: &str, text: String) {
        lock(&self.0).entry((vault.into(), uuid.into())).or_default().push(text);
    }

    /// The save failed: a change of the file is news after all.
    pub fn forget_last(&self, vault: &str, uuid: &str) {
        if let Some(texts) = lock(&self.0).get_mut(&(vault.into(), uuid.into())) {
            texts.pop();
        }
    }

    /// Whether `text`, now on disk, is a save of this app. Saves before it are
    /// forgotten, so going back to an older text counts as an outside change;
    /// after an outside change every save is.
    pub fn is_own(&self, vault: &str, uuid: &str, text: &str) -> bool {
        let mut all = lock(&self.0);
        let key = (vault.to_string(), uuid.to_string());
        let Some(texts) = all.get_mut(&key) else { return false };
        match texts.iter().rposition(|t| t == text) {
            Some(at) => {
                texts.drain(..at);
                true
            }
            None => {
                all.remove(&key);
                false
            }
        }
    }

    fn clear(&self) {
        lock(&self.0).clear();
    }
}

impl Services {
    /// Watch a vault's folder and send `ObjectsChanged` and `ObjectFileChanged`.
    pub fn watch(&self, vault: &str) -> ServiceResult<()> {
        let vault_ctx = self.index_ctx(vault)?;
        let objects_dir = vault_ctx.objects_dir();
        // An empty vault may have no objects folder yet; the watcher needs one.
        std::fs::create_dir_all(&objects_dir)
            .map_err(|e| format!("Failed to create {}: {e}", objects_dir.display()))?;
        // A save that finds the index busy then leaves the object to the
        // index worker, which hears of it from the watcher.
        cerbo_core::semantic::set_sync_watched(true);

        let (index_tx, index_rx) = channel();
        let (page_tx, page_rx) = channel::<String>();
        let (objects_tx, objects_rx) = channel::<Option<String>>();
        let watched = objects_dir.clone();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            // The workers read the files an event names: passing reads on
            // would make every event cause the next one.
            if res.as_ref().is_ok_and(is_read_only) {
                return;
            }
            match res {
                Ok(event) if !event.need_rescan() => {
                    let written = matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_));
                    for path in &event.paths {
                        if let Some(uuid) = page_file_uuid(&watched, path).filter(|_| written) {
                            let _ = page_tx.send(uuid);
                        }
                        if let Some(uuid) = object_uuid(&watched, path) {
                            let _ = objects_tx.send(Some(uuid.clone()));
                            let _ = index_tx.send(index::IndexEvent::Object(uuid));
                        }
                    }
                }
                lost => {
                    if let Err(e) = lost {
                        eprintln!("Warning: file watcher error, the index will rescan: {e}");
                    }
                    let _ = objects_tx.send(None);
                    let _ = index_tx.send(index::IndexEvent::Rescan);
                }
            }
        })
        .map_err(|e| format!("Failed to start file watcher: {e}"))?;
        watcher
            .watch(&objects_dir, RecursiveMode::Recursive)
            .map_err(|e| format!("Failed to watch {}: {e}", objects_dir.display()))?;
        // Read here, not in the worker: a change made right after this call
        // must differ from it.
        let known = list_all(&objects_dir);

        let status = Arc::new(Mutex::new(IndexStatus::Building));
        // A vault just opened starts with a full scan.
        let full_scan_needed = Arc::new(AtomicBool::new(true));
        let worker = index::IndexWorker {
            vault: vault.to_string(),
            vault_ctx,
            sink: Arc::clone(&self.sink),
            gate: Arc::clone(&self.local.gate),
            full_scan_needed: Arc::clone(&full_scan_needed),
            status: Arc::clone(&status),
        };
        spawn("cerbo-index", move || worker.run(index_rx))?;
        let pages = PageChanges {
            vault: vault.to_string(),
            objects_dir: objects_dir.clone(),
            sink: Arc::clone(&self.sink),
            own: Arc::clone(&self.local.own_writes),
        };
        spawn("cerbo-page-changes", move || pages.run(page_rx))?;
        let (sink, id) = (Arc::clone(&self.sink), vault.to_string());
        spawn("cerbo-object-changes", move || report_objects(&sink, &id, &objects_dir, known, objects_rx))?;

        self.local.own_writes.clear();
        *lock(&self.local.open) =
            Some(OpenVault { id: vault.to_string(), status, full_scan_needed, _watcher: watcher });
        Ok(())
    }

    /// Stop watching.
    pub fn unwatch(&self) -> ServiceResult<()> {
        self.close_open_vault();
        Ok(())
    }

    pub(super) fn close_open_vault(&self) {
        let open = lock(&self.local.open).take();
        if open.is_some() {
            // No worker catches the index up any more.
            cerbo_core::semantic::set_sync_watched(false);
            self.local.own_writes.clear();
        }
    }

    pub(super) fn is_open(&self, vault: &str) -> bool {
        lock(&self.local.open).as_ref().is_some_and(|open| open.id == vault)
    }

    /// Let go of the vault before its folder moves.
    pub(super) fn release_vault(&self, vault: &str) {
        if self.is_open(vault) {
            self.close_open_vault();
        }
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new().name(name.into()).spawn(work).map(drop).map_err(|e| format!("start {name}: {e}"))
}

/// The next burst: everything sent until [`CHANGE_DEBOUNCE`] of quiet. `None`
/// when the watcher is gone.
fn burst<T>(rx: &Receiver<T>) -> Option<Vec<T>> {
    let mut batch = vec![rx.recv().ok()?];
    loop {
        match rx.recv_timeout(CHANGE_DEBOUNCE) {
            Ok(next) => batch.push(next),
            Err(RecvTimeoutError::Timeout) => return Some(batch),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

fn unique(mut uuids: Vec<String>) -> Vec<String> {
    uuids.sort();
    uuids.dedup();
    uuids
}

struct PageChanges {
    vault: String,
    objects_dir: PathBuf,
    sink: EventSink,
    own: Arc<OwnWrites>,
}

impl PageChanges {
    fn run(&self, rx: Receiver<String>) {
        while let Some(batch) = burst(&rx) {
            for uuid in unique(batch) {
                // A page that is gone is the lists' news.
                let Ok(bytes) = std::fs::read(self.objects_dir.join(&uuid).join("page.md")) else { continue };
                if !self.own.is_own(&self.vault, &uuid, &String::from_utf8_lossy(&bytes)) {
                    (self.sink)(AppEvent::ObjectFileChanged { vault: self.vault.clone(), uuid });
                }
            }
        }
    }
}

fn report_objects(
    sink: &EventSink,
    vault: &str,
    objects_dir: &Path,
    mut known: HashMap<String, Listed>,
    rx: Receiver<Option<String>>,
) {
    while let Some(batch) = burst(&rx) {
        let changed = if batch.iter().any(Option::is_none) {
            known = list_all(objects_dir);
            true
        } else {
            apply_changes(objects_dir, &mut known, &unique(batch.into_iter().flatten().collect()))
        };
        if changed {
            sink(AppEvent::ObjectsChanged { vault: vault.to_string() });
        }
    }
}

/// The name of the entry directly under `objects_dir` that `path` is in: the
/// object's uuid.
fn object_uuid(objects_dir: &Path, path: &Path) -> Option<String> {
    let first = path.strip_prefix(objects_dir).ok()?.components().next()?;
    first.as_os_str().to_str().map(str::to_string)
}

/// The uuid of the object whose `page.md` `path` is: exactly
/// `<objects_dir>/<uuid>/page.md`.
fn page_file_uuid(objects_dir: &Path, path: &Path) -> Option<String> {
    let mut parts = path.strip_prefix(objects_dir).ok()?.components();
    let uuid = parts.next()?.as_os_str().to_str()?;
    if parts.next()?.as_os_str() != "page.md" || parts.next().is_some() {
        return None;
    }
    (uuid.len() == 36 && uuid::Uuid::try_parse(uuid).is_ok()).then(|| uuid.to_string())
}

/// An event that only reports a file being opened, read or closed unchanged.
fn is_read_only(event: &notify::Event) -> bool {
    matches!(
        event.kind,
        EventKind::Access(
            AccessKind::Open(_)
                | AccessKind::Read
                | AccessKind::Close(AccessMode::Read | AccessMode::Execute | AccessMode::Any)
        )
    ) && !event.need_rescan()
}

/// What the vault's lists show of one object. `dateModified`, which every save
/// stamps, is left out, so saving a page's text changes nothing here.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    has_page: bool,
    /// `None` without a readable `meta.ttl`.
    meta: Option<ListedMeta>,
    /// An attachment whose bytes are still on the LFS server.
    not_downloaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ListedMeta {
    object_type: ObjectType,
    title: String,
    virtual_path: Option<String>,
    slug: Option<String>,
    mime_type: Option<String>,
}

fn listed(objects_dir: &Path, uuid: &str) -> Option<Listed> {
    let dir = objects_dir.join(uuid);
    if !dir.is_dir() {
        return None;
    }
    let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl")).ok().map(|m| ListedMeta {
        object_type: m.object_type,
        title: m.title,
        virtual_path: m.virtual_path,
        slug: m.slug,
        mime_type: m.mime_type,
    });
    let is_attachment = meta.as_ref().is_some_and(|m| m.object_type == ObjectType::Attachment);
    let not_downloaded = is_attachment
        && objects_dir.parent().is_some_and(|root| {
            let ctx = CerboContext { config_dir: root.into(), cache_dir: PathBuf::new() };
            object::attachment_not_downloaded(&ctx, uuid)
        });
    Some(Listed { has_page: dir.join("page.md").is_file(), meta, not_downloaded })
}

fn list_all(objects_dir: &Path) -> HashMap<String, Listed> {
    let Ok(entries) = std::fs::read_dir(objects_dir) else { return HashMap::new() };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|name| !cerbo_core::fsio::is_temp_name(name))
        .filter_map(|uuid| listed(objects_dir, &uuid).map(|l| (uuid, l)))
        .collect()
}

/// Bring `known` up to date with these objects; whether anything changed.
fn apply_changes(objects_dir: &Path, known: &mut HashMap<String, Listed>, uuids: &[String]) -> bool {
    let mut changed = false;
    for uuid in uuids.iter().filter(|u| !cerbo_core::fsio::is_temp_name(u)) {
        let now = listed(objects_dir, uuid);
        if known.get(uuid) != now.as_ref() {
            changed = true;
            match now {
                Some(l) => known.insert(uuid.clone(), l),
                None => known.remove(uuid),
            };
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_page_files_are_page_changes() {
        let objects = Path::new("/v/vault");
        let id = "ba079793-b2ff-4ca6-ba88-8764ce6668c3";
        let obj = objects.join(id);
        assert_eq!(page_file_uuid(objects, &obj.join("page.md")).as_deref(), Some(id));
        assert_eq!(page_file_uuid(objects, &obj.join("meta.ttl")), None);
        assert_eq!(page_file_uuid(objects, &obj.join(".cerbo-tmp-abc")), None);
        assert_eq!(page_file_uuid(objects, &obj), None);
        assert_eq!(page_file_uuid(objects, &obj.join("page.md").join("x")), None);
        assert_eq!(page_file_uuid(objects, &objects.join("not-a-uuid").join("page.md")), None);
        assert_eq!(page_file_uuid(objects, &Path::new("/v/trash").join(id).join("page.md")), None);
    }

    #[test]
    fn only_what_the_lists_show_is_a_change() {
        let tmp = tempfile::tempdir().unwrap();
        let objects = tmp.path();
        let uuid = "a1b2c3d4-0000-4000-8000-000000000137".to_string();
        let dir = objects.join(&uuid);
        let meta = |title: &str, modified: &str| {
            format!(
                "@prefix schema: <https://schema.org/> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\
                 <cerbo:///{uuid}> a schema:NoteDigitalDocument ;\n\tschema:name \"{title}\" ;\n\
                 \tschema:dateModified \"{modified}\"^^xsd:dateTime .\n"
            )
        };
        let mut known = list_all(objects);
        let one = std::slice::from_ref(&uuid);

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("page.md"), "# Imported\n").unwrap();
        std::fs::write(dir.join("meta.ttl"), meta("Imported", "2026-12-19T10:00:00Z")).unwrap();
        assert!(apply_changes(objects, &mut known, one), "a page made outside the app");
        assert_eq!(known, list_all(objects));

        std::fs::write(dir.join("page.md"), "# Imported\n\n137\n").unwrap();
        std::fs::write(dir.join("meta.ttl"), meta("Imported", "2026-12-19T10:01:37Z")).unwrap();
        assert!(!apply_changes(objects, &mut known, one), "a save: new text and date, same title");

        std::fs::write(dir.join("meta.ttl"), meta("Renamed", "2026-12-19T10:02:00Z")).unwrap();
        assert!(apply_changes(objects, &mut known, one), "a rename");
        assert!(!apply_changes(objects, &mut known, &[".cerbo-tmp-137".to_string()]), "a temp file");

        std::fs::remove_dir_all(&dir).unwrap();
        assert!(apply_changes(objects, &mut known, one), "removed");
        assert!(known.is_empty());
        assert!(!apply_changes(objects, &mut known, one));
    }

    #[test]
    fn many_changes_in_a_row_are_one_report() {
        let tmp = tempfile::tempdir().unwrap();
        let objects = tmp.path().to_path_buf();
        let (seen, reported) = channel();
        let sink: EventSink = {
            let seen = Mutex::new(seen);
            Arc::new(move |event| drop(lock(&seen).send(event)))
        };
        let (changes, rx) = channel();
        for n in 0..5 {
            let uuid = format!("a1b2c3d4-0000-4000-8000-00000000000{n}");
            std::fs::create_dir(objects.join(&uuid)).unwrap();
            changes.send(Some(uuid)).unwrap();
        }
        let worker = std::thread::spawn(move || report_objects(&sink, "v", &objects, HashMap::new(), rx));
        let first = reported.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(first, AppEvent::ObjectsChanged { vault: "v".into() });
        drop(changes);
        worker.join().unwrap();
        assert!(reported.recv().is_err(), "one report for all five");
    }

    #[test]
    fn object_uuid_names_the_object_directory() {
        let objects = Path::new("/v/vault");
        let uuid = "a1b2c3d4-0000-4000-8000-000000000137";
        assert_eq!(object_uuid(objects, &objects.join(uuid).join("page.md")), Some(uuid.to_string()));
        assert_eq!(object_uuid(objects, &objects.join(uuid)), Some(uuid.to_string()));
        assert_eq!(object_uuid(objects, Path::new("/v/trash/x")), None);
    }

    #[test]
    fn reading_a_file_is_not_a_change() {
        use notify::Event;
        use notify::event::{CreateKind, DataChange, ModifyKind};
        let access = |kind| Event::new(EventKind::Access(kind));
        assert!(is_read_only(&access(AccessKind::Open(AccessMode::Any))));
        assert!(is_read_only(&access(AccessKind::Close(AccessMode::Read))));
        assert!(is_read_only(&access(AccessKind::Read)));
        assert!(!is_read_only(&access(AccessKind::Close(AccessMode::Write))));
        assert!(!is_read_only(&Event::new(EventKind::Modify(ModifyKind::Data(DataChange::Any)))));
        assert!(!is_read_only(&Event::new(EventKind::Create(CreateKind::File))));
        assert!(!is_read_only(&access(AccessKind::Read).set_flag(notify::event::Flag::Rescan)));
    }

    #[test]
    fn an_own_save_is_known_until_the_file_changes_otherwise() {
        let own = OwnWrites::default();
        own.expect("v", "p", "one".into());
        own.expect("v", "p", "two".into());
        assert!(own.is_own("v", "p", "one"), "the second save is still on its way");
        assert!(own.is_own("v", "p", "two"));
        assert!(own.is_own("v", "p", "two"), "a second event of the same save");
        assert!(!own.is_own("v", "p", "one"), "someone put the older text back");
        assert!(!own.is_own("v", "p", "two"), "and then the newer one");
        assert!(!own.is_own("w", "p", "two"));
    }

    #[test]
    fn a_failed_save_is_not_an_own_one() {
        let own = OwnWrites::default();
        own.expect("v", "p", "one".into());
        own.expect("v", "p", "failed".into());
        own.forget_last("v", "p");
        assert!(own.is_own("v", "p", "one"));
        assert!(!own.is_own("v", "p", "failed"));
    }
}
