//! Status in vault terms (design D3, spec `vault-git` "Status in vault
//! terms"): uncommitted changes as Cerbo objects, not as raw paths.
//!
//! Status is computed here rather than taken from
//! [`git2::Repository::statuses`], because attachments are committed as LFS
//! pointers while the working tree holds their bytes: git would show every one
//! of them as modified. A path is unchanged when its index entry still matches
//! the file's size and modification time, is older than the index file itself
//! (git's racy-git rule), and holds the blob HEAD has; else the file is hashed
//! (SHA-256 against the LFS pointer for an attachment, the git blob id for
//! everything else).
//!
//! Changed paths are grouped by object folder, `vault/<uuid>/` or
//! `trash/<timestamp>-<uuid>/`. An object's state in HEAD and in the working
//! tree is where it lives (live, trashed or gone), and its changes come from
//! the transition between the two plus a comparison of its files: triples of
//! `meta.ttl` (`schema:name` renamed, `rdf:type` retyped, `cerbo:virtualPath`
//! moved, anything else edited), `annotations.ttl` (annotated) and every other
//! file (`page.md`, a view, an attachment's bytes: edited).

use super::{collect_files, index_file_mtime, is_racy, lfs, stat_entry, GitError, OtherFile, VaultRepo};
use crate::layout;
use crate::object::{ObjectMeta, ObjectType};
use git2::{ObjectType as GitObjectType, Oid, Repository, TreeWalkMode, TreeWalkResult};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The kind of a Cerbo object, as status and commit trailers name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    Page,
    Attachment,
    View,
    Ontology,
    Database,
    Memory,
    Canvas,
}

impl ObjectKind {
    /// The lowercase name (`page`, `attachment`, `view`, `ontology`, `database`, `memory`, `canvas`).
    pub fn as_str(&self) -> &'static str {
        match self {
            ObjectKind::Page => "page",
            ObjectKind::Attachment => "attachment",
            ObjectKind::View => "view",
            ObjectKind::Ontology => "ontology",
            ObjectKind::Database => "database",
            ObjectKind::Memory => "memory",
            ObjectKind::Canvas => "canvas",
        }
    }

    /// The kind of an object with this class: notes and imported web pages
    /// are both pages.
    pub fn from_object_type(t: ObjectType) -> Self {
        match t {
            ObjectType::Note => ObjectKind::Page,
            ObjectType::Attachment => ObjectKind::Attachment,
            ObjectType::View => ObjectKind::View,
            ObjectType::Ontology => ObjectKind::Ontology,
            ObjectType::Database => ObjectKind::Database,
            ObjectType::Memory => ObjectKind::Memory,
            ObjectType::Canvas => ObjectKind::Canvas,
        }
    }
}

/// One change to an object. The order of the variants is the order the
/// commit message spec lists changes in, so a sorted list is in that order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Created,
    Edited,
    Renamed,
    Moved,
    Retyped,
    Annotated,
    Trashed,
    Restored,
    /// Deleted for good: emptied from the trash, or its folder removed.
    Deleted,
}

impl Change {
    /// The lowercase name (`created`, `edited`, …).
    pub fn as_str(&self) -> &'static str {
        match self {
            Change::Created => "created",
            Change::Edited => "edited",
            Change::Renamed => "renamed",
            Change::Moved => "moved",
            Change::Retyped => "retyped",
            Change::Annotated => "annotated",
            Change::Trashed => "trashed",
            Change::Restored => "restored",
            Change::Deleted => "deleted",
        }
    }
}

/// An object with uncommitted changes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ObjectStatus {
    pub uuid: String,
    pub kind: ObjectKind,
    /// The current title; for a trashed or deleted object the one HEAD has.
    pub title: String,
    /// Sorted, without duplicates, never empty.
    pub changes: Vec<Change>,
    /// The title in HEAD, only when the object was renamed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_title: Option<String>,
}

/// How a vault file outside the objects changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileChange {
    Created,
    Edited,
    Deleted,
}

impl FileChange {
    pub fn as_str(&self) -> &'static str {
        match self {
            FileChange::Created => "created",
            FileChange::Edited => "edited",
            FileChange::Deleted => "deleted",
        }
    }
}

/// A changed vault file that is not part of an object (`cerbo.toml`,
/// `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes`, `mcp.toml`, or a stray file
/// under `vault/` or `trash/` outside any object folder).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FileStatus {
    /// Path relative to the vault root, `/` separators.
    pub path: String,
    pub change: FileChange,
}

/// Uncommitted changes of a git-backed vault, in vault terms.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub struct VaultStatus {
    /// Changed objects, sorted by title, then uuid.
    pub objects: Vec<ObjectStatus>,
    /// Changed vault files outside objects, sorted by path.
    pub files: Vec<FileStatus>,
    /// Files that are not vault data: listed, never committed, never blocking.
    pub other_files: Vec<OtherFile>,
}

impl VaultStatus {
    /// Whether there is nothing to commit. Files that are not vault data do
    /// not count.
    pub fn is_clean(&self) -> bool {
        self.objects.is_empty() && self.files.is_empty()
    }
}

/// Where an object folder of a path is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// `vault/<uuid>/`.
    Live(String),
    /// `trash/<entry>/`, the entry's name.
    Trash { uuid: String, entry: String },
}

impl Place {
    fn uuid(&self) -> &str {
        match self {
            Place::Live(uuid) | Place::Trash { uuid, .. } => uuid,
        }
    }

    /// The folder, relative to the vault root, with a trailing `/`.
    fn dir(&self) -> String {
        match self {
            Place::Live(uuid) => format!("{}/{uuid}/", layout::OBJECTS_DIR),
            Place::Trash { entry, .. } => format!("{}/{entry}/", layout::TRASH_DIR),
        }
    }
}

/// The object folder `rel` lies in, if any.
fn place_of(rel: &str) -> Option<Place> {
    let mut parts = rel.splitn(3, '/');
    let (top, folder, rest) = (parts.next()?, parts.next()?, parts.next()?);
    if rest.is_empty() {
        return None;
    }
    if top == layout::OBJECTS_DIR {
        // Only the canonical (lowercase, hyphenated) form names an object.
        if uuid::Uuid::parse_str(folder).ok()?.hyphenated().to_string() != folder {
            return None;
        }
        Some(Place::Live(folder.to_string()))
    } else if top == layout::TRASH_DIR {
        let uuid = crate::trash::uuid_of(folder)?;
        Some(Place::Trash { uuid, entry: folder.to_string() })
    } else {
        None
    }
}

/// The uuid of the object whose folder (`vault/<uuid>/` or
/// `trash/<timestamp>-<uuid>/`) holds `rel`, if any.
pub(super) fn object_uuid_of(rel: &str) -> Option<String> {
    place_of(rel).map(|place| place.uuid().to_string())
}

/// Every blob of vault data in `tree`, by path.
pub(super) fn tree_blobs(tree: &git2::Tree<'_>) -> Result<BTreeMap<String, Oid>, GitError> {
    let mut out = BTreeMap::new();
    tree.walk(TreeWalkMode::PreOrder, |dir, entry| {
        if entry.kind() == Some(GitObjectType::Blob)
            && let Ok(name) = entry.name()
        {
            let path = format!("{dir}{name}");
            if layout::is_vault_data(&path) {
                out.insert(path, entry.id());
            }
        }
        TreeWalkResult::Ok
    })?;
    Ok(out)
}

/// Compares working-tree files with blobs of HEAD.
struct Comparer<'r> {
    repo: &'r Repository,
    /// Stage-0 index entries by path: (blob id, size, mtime).
    index: HashMap<String, (Oid, u32, git2::IndexTime)>,
    /// When the index file was written, for the racy-git rule ([`is_racy`]).
    index_written: Option<git2::IndexTime>,
}

impl Comparer<'_> {
    /// Whether the working-tree file `abs`, at `rel`, holds what the blob
    /// `head` holds (as an LFS pointer for an attachment).
    fn same(&self, rel: &str, abs: &Path, head: Oid) -> Result<bool, GitError> {
        let meta = std::fs::metadata(abs).map_err(|e| GitError::Other(format!("cannot read {}: {e}", abs.display())))?;
        if let Some((id, size, mtime)) = self.index.get(rel) {
            let stat = stat_entry(rel, &meta);
            if *id == head && *size == stat.file_size && *mtime == stat.mtime && !is_racy(*mtime, self.index_written) {
                return Ok(true);
            }
        }
        if layout::is_lfs_path(rel) {
            let blob = self.repo.find_blob(head)?;
            if let Some(pointer) = lfs::Pointer::parse(blob.content()) {
                return Ok(lfs::pointer_of(abs)? == pointer);
            }
        }
        Ok(Oid::hash_file(GitObjectType::Blob, abs)? == head)
    }
}

/// The newer side of a comparison: the working tree (status) or a tree (the
/// changes a merge brings).
trait NewSide {
    /// Every vault-data path on this side.
    fn paths(&self) -> Vec<&String>;
    fn has(&self, rel: &str) -> bool;
    /// Whether this side's file at `rel` holds what the blob `old` holds.
    fn same(&self, rel: &str, old: Oid) -> Result<bool, GitError>;
    fn read(&self, rel: &str) -> Result<Option<Vec<u8>>, GitError>;
}

/// The working tree's vault data.
struct WorkSide<'r> {
    files: BTreeMap<String, PathBuf>,
    comparer: Comparer<'r>,
}

impl NewSide for WorkSide<'_> {
    fn paths(&self) -> Vec<&String> {
        self.files.keys().collect()
    }
    fn has(&self, rel: &str) -> bool {
        self.files.contains_key(rel)
    }
    fn same(&self, rel: &str, old: Oid) -> Result<bool, GitError> {
        match self.files.get(rel) {
            Some(abs) => self.comparer.same(rel, abs, old),
            None => Ok(false),
        }
    }
    fn read(&self, rel: &str) -> Result<Option<Vec<u8>>, GitError> {
        match self.files.get(rel) {
            Some(path) => std::fs::read(path)
                .map(Some)
                .map_err(|e| GitError::Other(format!("cannot read {}: {e}", path.display()))),
            None => Ok(None),
        }
    }
}

/// The vault data of a tree.
struct TreeSide<'r> {
    repo: &'r Repository,
    blobs: BTreeMap<String, Oid>,
}

impl NewSide for TreeSide<'_> {
    fn paths(&self) -> Vec<&String> {
        self.blobs.keys().collect()
    }
    fn has(&self, rel: &str) -> bool {
        self.blobs.contains_key(rel)
    }
    fn same(&self, rel: &str, old: Oid) -> Result<bool, GitError> {
        Ok(self.blobs.get(rel) == Some(&old))
    }
    fn read(&self, rel: &str) -> Result<Option<Vec<u8>>, GitError> {
        match self.blobs.get(rel) {
            Some(oid) => Ok(Some(self.repo.find_blob(*oid)?.content().to_vec())),
            None => Ok(None),
        }
    }
}

/// The triples of a `meta.ttl` sorted into what status tells apart.
#[derive(Debug, PartialEq, Eq)]
struct MetaFacets {
    names: BTreeSet<String>,
    types: BTreeSet<String>,
    folders: BTreeSet<String>,
    /// Every other triple except `schema:dateModified` of the object, which
    /// changes with any edit and is no change of its own.
    others: BTreeSet<String>,
}

fn meta_facets(content: &[u8], uuid: &str) -> Option<MetaFacets> {
    let triples = crate::rdf::parse(std::str::from_utf8(content).ok()?).ok()?;
    let own = crate::object::own_subject(&triples, Some(uuid));
    let mut facets = MetaFacets {
        names: BTreeSet::new(),
        types: BTreeSet::new(),
        folders: BTreeSet::new(),
        others: BTreeSet::new(),
    };
    for t in &triples {
        let mine = own.as_ref() == Some(&t.subject);
        let p = &t.predicate;
        let value = t.object.to_string();
        if mine && *p == crate::rdf::schema("name") {
            facets.names.insert(value);
        } else if mine && *p == oxrdf::vocab::rdf::TYPE {
            facets.types.insert(value);
        } else if mine && *p == crate::rdf::cerbo("virtualPath") {
            facets.folders.insert(value);
        } else if !(mine && *p == crate::rdf::schema("dateModified")) {
            facets.others.insert(t.to_string());
        }
    }
    Some(facets)
}

/// The triples of an `annotations.ttl`; a missing file has none. `None` when
/// it does not parse.
fn annotation_triples(content: Option<&[u8]>) -> Option<BTreeSet<String>> {
    let Some(content) = content else { return Some(BTreeSet::new()) };
    let triples = crate::rdf::parse(std::str::from_utf8(content).ok()?).ok()?;
    Some(triples.iter().map(ToString::to_string).collect())
}

/// The changes a `meta.ttl` diff makes: renamed, moved, retyped, or edited
/// for any other triple. A file that does not parse on either side is an edit.
fn meta_changes(old: &[u8], new: &[u8], uuid: &str) -> Vec<Change> {
    let (Some(old), Some(new)) = (meta_facets(old, uuid), meta_facets(new, uuid)) else {
        return vec![Change::Edited];
    };
    let mut out = Vec::new();
    if old.names != new.names {
        out.push(Change::Renamed);
    }
    if old.types != new.types {
        out.push(Change::Retyped);
    }
    if old.folders != new.folders {
        out.push(Change::Moved);
    }
    if old.others != new.others {
        out.push(Change::Edited);
    }
    out
}

pub(super) fn parse_meta(content: &[u8], uuid: &str) -> Option<ObjectMeta> {
    let triples = crate::rdf::parse(std::str::from_utf8(content).ok()?).ok()?;
    ObjectMeta::from_triples(&triples, Some(uuid)).ok()
}

impl VaultRepo {
    /// Uncommitted changes in vault terms (spec "Status in vault terms").
    /// Reads only: the index and the working tree are not changed.
    pub fn status(&self) -> Result<VaultStatus, GitError> {
        let repo = &self.repo;
        let head: BTreeMap<String, Oid> = match repo.head() {
            Ok(h) => tree_blobs(&h.peel_to_tree()?)?,
            Err(e) if e.code() == git2::ErrorCode::UnbornBranch => BTreeMap::new(),
            Err(e) => return Err(e.into()),
        };
        let index = repo.index()?;
        let comparer = Comparer {
            repo,
            index: index
                .iter()
                .filter(|e| (e.flags >> 12) & 0x3 == 0)
                .map(|e| (String::from_utf8_lossy(&e.path).into_owned(), (e.id, e.file_size, e.mtime)))
                .collect(),
            index_written: index_file_mtime(repo),
        };

        // The working tree's vault data, as `cerbo git commit` would stage it.
        let mut files = Vec::new();
        for name in layout::VAULT_DATA_FILES {
            let path = self.root.join(name);
            if path.is_file() {
                files.push((name.to_string(), path));
            }
        }
        for dir in layout::VAULT_DATA_DIRS {
            collect_files(&self.root, &self.root.join(dir), &mut files)?;
        }
        let work: BTreeMap<String, PathBuf> = files
            .into_iter()
            .filter(|(_, path)| !path.file_name().is_some_and(|n| crate::fsio::is_temp_name(&n.to_string_lossy())))
            .filter(|(rel, _)| {
                head.contains_key(rel) || comparer.index.contains_key(rel) || !repo.is_path_ignored(rel).unwrap_or(false)
            })
            .collect();

        let work = WorkSide { files: work, comparer };
        let (objects, files) = self.changes(&head, &work)?;
        Ok(VaultStatus { objects, files, other_files: self.other_files()? })
    }

    /// The objects and vault files that differ between the trees `old`
    /// (`None`: no tree, as before a first commit) and `new`, in vault terms:
    /// what a merge brings, for its message's trailers.
    pub fn tree_changes(
        &self,
        old: Option<&git2::Tree<'_>>,
        new: &git2::Tree<'_>,
    ) -> Result<(Vec<ObjectStatus>, Vec<FileStatus>), GitError> {
        let old = match old {
            Some(tree) => tree_blobs(tree)?,
            None => BTreeMap::new(),
        };
        let new = TreeSide { repo: &self.repo, blobs: tree_blobs(new)? };
        self.changes(&old, &new)
    }

    /// Changed objects (sorted by title, then uuid) and vault files (sorted
    /// by path) from the blobs `head` to `new`.
    fn changes(
        &self,
        head: &BTreeMap<String, Oid>,
        new: &dyn NewSide,
    ) -> Result<(Vec<ObjectStatus>, Vec<FileStatus>), GitError> {
        // Changed paths: object folders by uuid, everything else by path.
        let mut objects: BTreeSet<String> = BTreeSet::new();
        let mut files = Vec::new();
        let all: BTreeSet<&String> = head.keys().chain(new.paths()).collect();
        for rel in all {
            let change = match (head.get(rel), new.has(rel)) {
                (Some(oid), true) => {
                    if new.same(rel, *oid)? {
                        continue;
                    }
                    FileChange::Edited
                }
                (Some(_), false) => FileChange::Deleted,
                (None, true) => FileChange::Created,
                (None, false) => continue,
            };
            match place_of(rel) {
                Some(place) => {
                    objects.insert(place.uuid().to_string());
                }
                None => files.push(FileStatus { path: rel.clone(), change }),
            }
        }

        let mut out = Vec::new();
        for uuid in &objects {
            if let Some(object) = self.object_status(uuid, head, new)? {
                out.push(object);
            }
        }
        out.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.uuid.cmp(&b.uuid)));
        Ok((out, files))
    }

    /// The status of one object whose files changed.
    fn object_status(
        &self,
        uuid: &str,
        head: &BTreeMap<String, Oid>,
        work: &dyn NewSide,
    ) -> Result<Option<ObjectStatus>, GitError> {
        // Every folder of the object, the live one first, then its trash
        // entries oldest first (entry names start with the time of deletion).
        fn places<'a>(uuid: &str, paths: impl Iterator<Item = &'a String>) -> Vec<Place> {
            let mut live = false;
            let mut trash = BTreeSet::new();
            for place in paths.filter_map(|p| place_of(p)).filter(|p| p.uuid() == uuid) {
                match place {
                    Place::Live(_) => live = true,
                    Place::Trash { entry, .. } => {
                        trash.insert(entry);
                    }
                }
            }
            let live = live.then(|| Place::Live(uuid.to_string()));
            live.into_iter()
                .chain(trash.into_iter().map(|entry| Place::Trash { uuid: uuid.to_string(), entry }))
                .collect()
        }
        // Where the object is: live, else its newest trash entry, else gone.
        fn primary(places: &[Place]) -> Option<Place> {
            places.iter().find(|p| matches!(p, Place::Live(_))).or(places.last()).cloned()
        }
        let old_places = places(uuid, head.keys());
        let new_places = places(uuid, work.paths().into_iter());
        let (old, new) = (primary(&old_places), primary(&new_places));

        let read_head = |rel: &str| -> Result<Option<Vec<u8>>, GitError> {
            match head.get(rel) {
                Some(oid) => Ok(Some(self.repo.find_blob(*oid)?.content().to_vec())),
                None => Ok(None),
            }
        };
        let read_work = |rel: &str| work.read(rel);

        let mut changes: BTreeSet<Change> = BTreeSet::new();
        match (&old, &new) {
            (None, None) => return Ok(None),
            (None, Some(Place::Live(_))) => {
                changes.insert(Change::Created);
            }
            (None, Some(Place::Trash { .. })) => {
                changes.extend([Change::Created, Change::Trashed]);
            }
            (Some(_), None) => {
                changes.insert(Change::Deleted);
            }
            (Some(from), Some(to)) => {
                match (from, to) {
                    (Place::Live(_), Place::Trash { .. }) => {
                        changes.insert(Change::Trashed);
                    }
                    (Place::Trash { .. }, Place::Live(_)) => {
                        changes.insert(Change::Restored);
                    }
                    _ => {}
                }
                // Each folder is compared with the same folder: the live one
                // with the live one, a trash entry with the entry of the same
                // name. Only a folder the object moved to (trashed or
                // restored) is compared with the one it came from: the live
                // folder, else the newest trash entry that is gone.
                let mut pairs: Vec<(&Place, &Place)> =
                    old_places.iter().filter(|p| new_places.contains(p)).map(|p| (p, p)).collect();
                let mut removed: Vec<&Place> = old_places.iter().filter(|p| !new_places.contains(p)).collect();
                if !old_places.contains(to) {
                    let source = removed.iter().position(|p| matches!(p, Place::Live(_))).or(removed.len().checked_sub(1));
                    if let Some(i) = source {
                        pairs.push((removed.remove(i), to));
                    }
                }
                for (from, to) in pairs {
                    let (from_dir, to_dir) = (from.dir(), to.dir());
                    let names: BTreeSet<&str> = head
                        .keys()
                        .filter_map(|p| p.strip_prefix(&from_dir))
                        .chain(work.paths().into_iter().filter_map(|p| p.strip_prefix(&to_dir)))
                        .collect();
                    for name in names {
                        let (old_rel, new_rel) = (format!("{from_dir}{name}"), format!("{to_dir}{name}"));
                        let differs = match head.get(&old_rel) {
                            Some(oid) if work.has(&new_rel) => !work.same(&new_rel, *oid)?,
                            _ => true,
                        };
                        if !differs {
                            continue;
                        }
                        if name == layout::META_FILE {
                            let old_bytes = read_head(&old_rel)?.unwrap_or_default();
                            let new_bytes = read_work(&new_rel)?.unwrap_or_default();
                            changes.extend(meta_changes(&old_bytes, &new_bytes, uuid));
                        } else if name == layout::ANNOTATIONS_FILE {
                            // Annotated when the triples differ: a save that
                            // writes an empty file where there was none, or
                            // reformats it, annotates nothing.
                            let old_set = annotation_triples(read_head(&old_rel)?.as_deref());
                            let new_set = annotation_triples(read_work(&new_rel)?.as_deref());
                            if old_set.is_none() || new_set.is_none() || old_set != new_set {
                                changes.insert(Change::Annotated);
                            }
                        } else {
                            changes.insert(Change::Edited);
                        }
                    }
                }
                if changes.is_empty() {
                    // The object still exists, so nothing here is a deletion:
                    // another of its trash entries was emptied or added, or
                    // only `dateModified` was touched. That is an edit.
                    changes.insert(Change::Edited);
                }
            }
        }

        // Kind and title: from the working tree, or from HEAD for an object
        // that was trashed or deleted.
        let meta_at = |place: &Option<Place>, from_head: bool| -> Result<Option<ObjectMeta>, GitError> {
            let Some(place) = place else { return Ok(None) };
            let rel = format!("{}{}", place.dir(), layout::META_FILE);
            let bytes = if from_head { read_head(&rel)? } else { read_work(&rel)? };
            Ok(bytes.and_then(|b| parse_meta(&b, uuid)))
        };
        let old_meta = meta_at(&old, true)?;
        let new_meta = meta_at(&new, false)?;
        let prefer_head = old.is_some() && (changes.contains(&Change::Trashed) || changes.contains(&Change::Deleted));
        let meta = if prefer_head { old_meta.as_ref().or(new_meta.as_ref()) } else { new_meta.as_ref().or(old_meta.as_ref()) };
        let kind = meta.map(|m| ObjectKind::from_object_type(m.object_type)).unwrap_or(ObjectKind::Page);
        // An object without a readable title is named by its uuid.
        let title = meta.map(|m| m.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| uuid.to_string());
        let previous_title = if changes.contains(&Change::Renamed) {
            old_meta.as_ref().map(|m| m.title.clone())
        } else {
            None
        };
        Ok(Some(ObjectStatus { uuid: uuid.to_string(), kind, title, changes: changes.into_iter().collect(), previous_title }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const U: &str = "7f3a9c1e-0000-4000-8000-000000000137";

    #[test]
    fn places_are_object_folders_only() {
        assert_eq!(place_of(&format!("vault/{U}/page.md")), Some(Place::Live(U.into())));
        let entry = format!("20261205T101010.123456Z-{U}");
        assert_eq!(
            place_of(&format!("trash/{entry}/meta.ttl")),
            Some(Place::Trash { uuid: U.into(), entry: entry.clone() })
        );
        assert_eq!(place_of("vault/notes.txt"), None);
        assert_eq!(place_of("vault/not-a-uuid/page.md"), None);
        assert_eq!(place_of("README.md"), None);
        assert_eq!(place_of("trash/junk/page.md"), None);
    }

    /// A page's `meta.ttl` (`schema:` is pre-declared for parsing).
    fn meta(title: &str, extra: &str) -> Vec<u8> {
        format!(
            "<cerbo:///{U}> a schema:NoteDigitalDocument ; schema:name \"{title}\" ;\n\
             schema:dateModified \"2026-12-05T10:00:00Z\" {extra} .\n"
        )
        .into_bytes()
    }

    #[test]
    fn meta_diffs_name_their_changes() {
        let base = meta("Shopping", "");
        assert_eq!(meta_changes(&base, &meta("Groceries", ""), U), vec![Change::Renamed]);
        assert_eq!(meta_changes(&base, &meta("Shopping", "; a schema:Recipe"), U), vec![Change::Retyped]);
        assert_eq!(
            meta_changes(&base, &meta("Shopping", "; <cerbo://system/ontology/virtualPath> \"Lists\""), U),
            vec![Change::Moved]
        );
        assert_eq!(meta_changes(&base, &meta("Shopping", "; schema:keywords \"x\""), U), vec![Change::Edited]);
        // Only `dateModified` touched: no change of its own.
        let touched = String::from_utf8(base.clone()).unwrap().replace("10:00:00", "11:00:00");
        assert!(meta_changes(&base, touched.as_bytes(), U).is_empty());
        assert!(meta_changes(&base, &base, U).is_empty());
        assert_eq!(meta_changes(&base, b"not turtle {", U), vec![Change::Edited]);
    }
}
