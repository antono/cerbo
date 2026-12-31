//! Changes of a vault's files made by anybody: another program, an agent, git
//! or cerbruno itself.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use cerbo_core::object::{ObjectMeta, ObjectType};
use cerbo_core::{VaultContext, fsio};
use notify::event::{AccessKind, AccessMode, EventKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::{Backend, Inner, Lane, Notice, index};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    /// How long the vault must be quiet before a change is told: one save is
    /// several events, and an import thousands.
    pub quiet: Duration,
    /// How often changed pages are embedded; the model is slow.
    pub embed: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            quiet: Duration::from_millis(200),
            embed: Duration::from_secs(10 * 60),
        }
    }
}

/// Tell the window about changes of the vault until the watcher is dropped.
/// Nothing that happens after this returns is missed.
pub(crate) fn start(
    backend: &Backend,
    vault: &str,
    ctx: VaultContext,
    timing: Timing,
) -> Result<RecommendedWatcher, String> {
    let objects = ctx.objects_dir();
    // A new vault may not have it yet.
    std::fs::create_dir_all(&objects).map_err(|e| format!("{}: {e}", objects.display()))?;
    let (tell, changes) = channel();
    let root = objects.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        for change in changes_in(&root, event) {
            // The worker is gone only when the whole backend is.
            tell.send(change).ok();
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(&objects, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;
    let worker = Worker {
        backend: Arc::downgrade(&backend.0),
        vault: vault.to_owned(),
        known: list_all(&objects),
        objects,
        ctx,
        timing,
        embed_at: Instant::now() + timing.embed,
    };
    std::thread::Builder::new()
        .name("watcher".into())
        .spawn(move || worker.run(&changes))
        .map_err(|e| e.to_string())?;
    Ok(watcher)
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Object {
        uuid: String,
        /// More than its description in `meta.ttl` changed.
        content: bool,
    },
    /// Events were lost: anything may have changed.
    Lost,
}

fn changes_in(objects: &Path, event: notify::Result<notify::Event>) -> Vec<Change> {
    match event {
        Ok(event) if event.need_rescan() => vec![Change::Lost],
        Ok(event) if is_read(&event.kind) => Vec::new(),
        Ok(event) => event
            .paths
            .iter()
            .filter_map(|p| change_at(objects, p))
            .collect(),
        Err(_) => vec![Change::Lost],
    }
}

/// Looking at files after a change would otherwise be the next change.
fn is_read(kind: &EventKind) -> bool {
    matches!(kind, EventKind::Access(kind) if *kind != AccessKind::Close(AccessMode::Write))
}

/// The change behind an event at `<objects>/<uuid>/<file>`; none for the
/// temporary files of atomic writes.
fn change_at(objects: &Path, path: &Path) -> Option<Change> {
    let mut parts = path.strip_prefix(objects).ok()?.iter();
    let uuid = parts.next()?.to_str()?;
    if fsio::is_temp_name(uuid) || fsio::is_temp_name(path.file_name()?.to_str()?) {
        return None;
    }
    Some(Change::Object {
        uuid: uuid.to_owned(),
        // The folder itself came or was replaced when no file is named.
        content: parts.next().is_none_or(|file| file != "meta.ttl"),
    })
}

/// What the lists of a vault show of one object. A save of a page changes only
/// `dateModified`, which is not here, so typing does not reload the lists.
#[derive(Debug, PartialEq, Eq)]
struct Listed {
    has_page: bool,
    /// `None` without a readable `meta.ttl`.
    meta: Option<ListedMeta>,
}

#[derive(Debug, PartialEq, Eq)]
struct ListedMeta {
    object_type: ObjectType,
    title: String,
    virtual_path: Option<String>,
    slug: Option<String>,
    mime_type: Option<String>,
}

fn listed(objects: &Path, uuid: &str) -> Option<Listed> {
    let dir = objects.join(uuid);
    if !dir.is_dir() {
        return None;
    }
    let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl")).ok();
    Some(Listed {
        has_page: dir.join("page.md").is_file(),
        meta: meta.map(|m| ListedMeta {
            object_type: m.object_type,
            title: m.title,
            virtual_path: m.virtual_path,
            slug: m.slug,
            mime_type: m.mime_type,
        }),
    })
}

fn list_all(objects: &Path) -> HashMap<String, Listed> {
    let entries = std::fs::read_dir(objects).into_iter().flatten().flatten();
    entries
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| !fsio::is_temp_name(name))
        .filter_map(|uuid| listed(objects, &uuid).map(|l| (uuid, l)))
        .collect()
}

struct Worker {
    backend: Weak<Inner>,
    vault: String,
    known: HashMap<String, Listed>,
    objects: PathBuf,
    ctx: VaultContext,
    timing: Timing,
    embed_at: Instant,
}

impl Worker {
    fn run(mut self, changes: &Receiver<Change>) {
        loop {
            let idle = self.embed_at.saturating_duration_since(Instant::now());
            match changes.recv_timeout(idle) {
                Ok(first) => {
                    let mut burst = vec![first];
                    loop {
                        match changes.recv_timeout(self.timing.quiet) {
                            Ok(change) => burst.push(change),
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    self.tell(burst);
                }
                Err(RecvTimeoutError::Timeout) => self.embed(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn tell(&mut self, burst: Vec<Change>) {
        let (list, contents) = self.apply(burst);
        let Some(backend) = self.backend.upgrade().map(Backend) else {
            return;
        };
        if list {
            backend.notify(Notice::ObjectsChanged {
                vault: self.vault.clone(),
            });
        }
        if !contents.is_empty() {
            backend.notify(Notice::FilesChanged {
                vault: self.vault.clone(),
                uuids: contents,
            });
        }
    }

    /// Whether the lists changed, and the objects whose contents did.
    fn apply(&mut self, burst: Vec<Change>) -> (bool, Vec<String>) {
        if burst.contains(&Change::Lost) {
            self.known = list_all(&self.objects);
            return (true, self.known.keys().cloned().collect());
        }
        let mut objects = BTreeMap::new();
        for change in burst {
            if let Change::Object { uuid, content } = change {
                *objects.entry(uuid).or_insert(false) |= content;
            }
        }
        let mut list = false;
        let mut contents = Vec::new();
        for (uuid, content) in objects {
            let now = listed(&self.objects, &uuid);
            let before = self.known.remove(&uuid);
            list |= now != before;
            let Some(now) = now else { continue };
            // A page that is gone has no text to look at.
            if content && (now.has_page || !before.is_some_and(|b| b.has_page)) {
                contents.push(uuid.clone());
            }
            self.known.insert(uuid, now);
        }
        (list, contents)
    }

    /// Embed what changed since the last time, on the `Index` lane.
    fn embed(&mut self) {
        self.embed_at = Instant::now() + self.timing.embed;
        let Some(backend) = self.backend.upgrade().map(Backend) else {
            return;
        };
        let ctx = self.ctx.clone();
        backend.run(Lane::Index, move |_| {
            // Nobody asked for it, and the next pass tries again.
            if let Err(e) = index::embed_changed(&ctx) {
                eprintln!("cerbruno: changed pages were not embedded: {e}");
            }
        });
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // The tests write as another program would.
mod tests {
    use cerbo_core::semantic::{IndexOptions, MOCK_EMBEDDER_ENV, SemanticIndex};
    use cerbruno_testkit::TestHome;
    use notify::event::{CreateKind, DataChange, Flag, ModifyKind};

    use super::*;

    const ID: &str = "a1b2c3d4-0000-4000-8000-000000000137";

    fn object(content: bool) -> Option<Change> {
        let uuid = ID.to_owned();
        Some(Change::Object { uuid, content })
    }

    #[test]
    fn a_path_names_its_object() {
        let objects = Path::new("/v/vault");
        let dir = objects.join(ID);
        assert_eq!(change_at(objects, &dir.join("page.md")), object(true));
        assert_eq!(change_at(objects, &dir.join("table.csv")), object(true));
        assert_eq!(change_at(objects, &dir.join("meta.ttl")), object(false));
        assert_eq!(change_at(objects, &dir), object(true));
        assert_eq!(change_at(objects, &dir.join(".cerbo-tmp-137")), None);
        assert_eq!(change_at(objects, &objects.join(".cerbo-tmp-137")), None);
        assert_eq!(change_at(objects, objects), None);
        assert_eq!(change_at(objects, Path::new("/v/trash/x/page.md")), None);
    }

    #[test]
    fn reading_is_no_change_and_lost_events_are() {
        let objects = Path::new("/v/vault");
        let changes = |kind| {
            let event = notify::Event::new(kind).add_path(objects.join(ID).join("page.md"));
            changes_in(objects, Ok(event)).len()
        };
        assert_eq!(changes(EventKind::Access(AccessKind::Read)), 0);
        let close = |mode| EventKind::Access(AccessKind::Close(mode));
        assert_eq!(changes(close(AccessMode::Read)), 0);
        assert_eq!(changes(close(AccessMode::Write)), 1);
        assert_eq!(changes(EventKind::Create(CreateKind::File)), 1);
        let data = ModifyKind::Data(DataChange::Any);
        assert_eq!(changes(EventKind::Modify(data)), 1);

        let lost = notify::Event::new(EventKind::Other).set_flag(Flag::Rescan);
        assert_eq!(changes_in(objects, Ok(lost)), [Change::Lost]);
        let failed = notify::Error::generic("137");
        assert_eq!(changes_in(objects, Err(failed)), [Change::Lost]);
    }

    #[test]
    fn after_lost_events_everything_may_have_changed() {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let id = vault.page("Plans", "137");
        let objects = vault.path().join("vault");
        let mut worker = Worker {
            backend: Weak::new(),
            vault: vault.entry().id.clone(),
            known: HashMap::new(),
            objects,
            ctx: VaultContext {
                vault_path: vault.path().into(),
                global: home.dirs().clone(),
            },
            timing: Timing::default(),
            embed_at: Instant::now(),
        };
        let (list, contents) = worker.apply(vec![Change::Lost]);
        assert!(list && contents.contains(&id));
        assert!(worker.known[&id].has_page);
    }

    #[test]
    fn changed_pages_are_embedded_again_only_where_embeddings_are_on() {
        let home = TestHome::new();
        // SAFETY: no other thread runs yet.
        unsafe { std::env::set_var(MOCK_EMBEDDER_ENV, "1") };
        let (on, off) = (home.vault("on"), home.vault("off"));
        let berlin = on.page("Berlin", "trains and museums");
        on.page("Oslo", "boats and museums");
        off.page("Berlin", "trains");
        let backend = Backend::start(home.dirs().clone());
        let timing = Timing {
            embed: Duration::from_millis(300),
            ..Timing::default()
        };
        let open = |v: &cerbo_core::vault::Vault| {
            crate::VaultSession::open_with(&backend, v, timing).unwrap()
        };
        let (on_session, off_session) = (open(on.entry()), open(off.entry()));
        index::enable_embeddings(&on_session, &|_| {}).unwrap();
        let lisbon = on.page("Lisbon", "trains and museums");
        assert!(index::links_from(&off_session, "nothing").is_err());

        let similar = || index::similar(&on_session, &berlin, 10).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !similar().iter().any(|hit| hit.uuid == lisbon) {
            assert!(Instant::now() < until, "the new page was never embedded");
            std::thread::sleep(Duration::from_millis(100));
        }
        let ctx = off_session.index_ctx();
        index::sparql(&off_session, "ASK {}").unwrap();
        let index = SemanticIndex::open(&ctx, IndexOptions::default()).unwrap();
        assert!(!index.has_embeddings());
    }
}
