use crate::CerboContext;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use uuid::Uuid;

// ── Object Types ─────────────────────────────────────
//
// The object types of a vault (spec `object-types`): this table is the one
// place that says what a type is called, which of its files are text and
// whether it can be shown as a diff. The daemon and the desktop app take it
// from here.

/// An object type, by its JSON name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectType {
    /// A note: Markdown in `page.md`. Its older names read as a note:
    /// `"Product"`, and `"Source"`, the read-only web page type that is gone.
    #[serde(alias = "Product", alias = "Source")]
    Note,
    Attachment, // Binary file
    Ontology,   // Ontology definition: `ontology.ttl`
    View,       // Alternative sidebar tree over pages (spec `vault-views`): `view.toml`
    Database,   // Tables of rows: `schema.toml` + `tables/*.csv`
    Memory,     // What an agent remembers about the vault (spec `agent-memory`)
    Canvas,     // A board of cards and edges: `canvas.json` in JSON Canvas 1.0
}

/// One row of the type table, as clients read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectTypeInfo {
    #[serde(rename = "type")]
    pub object_type: ObjectType,
    pub label: &'static str,
    pub plural: &'static str,
    pub diffable: bool,
}

impl ObjectType {
    /// Every type, in the table's order.
    pub const ALL: [ObjectType; 7] = [
        ObjectType::Note,
        ObjectType::Memory,
        ObjectType::Database,
        ObjectType::Canvas,
        ObjectType::Ontology,
        ObjectType::View,
        ObjectType::Attachment,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ObjectType::Note => "Note",
            ObjectType::Attachment => "Attachment",
            ObjectType::Ontology => "Ontology",
            ObjectType::View => "View",
            ObjectType::Database => "Database",
            ObjectType::Memory => "Memory",
            ObjectType::Canvas => "Canvas",
        }
    }

    /// The name people see.
    pub fn label(&self) -> &'static str {
        match self {
            ObjectType::Note => "Note",
            ObjectType::Attachment => "Attachment",
            ObjectType::Ontology => "Ontology",
            ObjectType::View => "View",
            ObjectType::Database => "Database",
            ObjectType::Memory => "Agent memory",
            ObjectType::Canvas => "Canvas",
        }
    }

    /// The name of several objects of the type ("Notes").
    pub fn plural(&self) -> &'static str {
        match self {
            ObjectType::Note => "Notes",
            ObjectType::Attachment => "Attachments",
            ObjectType::Ontology => "Ontologies",
            ObjectType::View => "Views",
            ObjectType::Database => "Databases",
            ObjectType::Memory => "Agent memories",
            ObjectType::Canvas => "Canvases",
        }
    }

    /// Whether the type's files are text a word diff can show.
    pub fn diffable(&self) -> bool {
        !matches!(self, ObjectType::Attachment)
    }

    /// The text files of an object of this type, paths relative to its
    /// folder, in the table's order, out of `files` (every file path the
    /// object has, on disk or in a commit). A database's tables follow its
    /// schema, by name. None for a type that is not diffable.
    pub fn text_files<'a>(&self, files: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let files: Vec<&str> = files.into_iter().collect();
        let has = |name: &str| files.contains(&name);
        let one = |name: &str| if has(name) { vec![name.to_string()] } else { Vec::new() };
        match self {
            ObjectType::Note | ObjectType::Memory => one(crate::layout::PAGE_FILE),
            ObjectType::Ontology => one(crate::vocabulary::VOCAB_FILE),
            ObjectType::View => one(crate::view::VIEW_FILE),
            ObjectType::Canvas => one(crate::canvas::CANVAS_FILE),
            ObjectType::Database => {
                let mut out = one(crate::database::SCHEMA_FILE);
                let prefix = format!("{}/", crate::database::TABLES_DIR);
                let mut tables: Vec<String> = files
                    .iter()
                    .filter(|f| f.starts_with(&prefix) && f.ends_with(".csv") && !f[prefix.len()..].contains('/'))
                    .map(|f| f.to_string())
                    .collect();
                tables.sort();
                out.extend(tables);
                out
            }
            ObjectType::Attachment => Vec::new(),
        }
    }

    pub fn info(&self) -> ObjectTypeInfo {
        ObjectTypeInfo { object_type: *self, label: self.label(), plural: self.plural(), diffable: self.diffable() }
    }

    /// The whole table.
    pub fn table() -> Vec<ObjectTypeInfo> {
        Self::ALL.iter().map(|t| t.info()).collect()
    }

    /// The class recorded as this object's `rdf:type`: schema.org, except
    /// for what schema.org has no class for (a memory, `cerbo:AgentMemory`;
    /// a canvas, `cerbo:Canvas`).
    pub fn class_iri(&self) -> oxrdf::NamedNode {
        match self {
            ObjectType::Memory => return crate::rdf::cerbo("AgentMemory"),
            ObjectType::Canvas => return crate::rdf::cerbo("Canvas"),
            _ => {}
        }
        crate::rdf::schema(match self {
            ObjectType::Note => "NoteDigitalDocument",
            ObjectType::Attachment => "MediaObject",
            ObjectType::Ontology => "DefinedTermSet",
            ObjectType::View => "ItemList",
            ObjectType::Database => "Dataset",
            ObjectType::Memory | ObjectType::Canvas => unreachable!("a cerbo: class, returned above"),
        })
    }

    /// The inverse of [`ObjectType::class_iri`]. Any other class — a user's own
    /// `schema:Recipe`, say — is not an object class and yields `None`.
    pub fn from_class_iri(iri: &str) -> Option<Self> {
        // The read-only web page type that is gone (spec `object-types`).
        if iri == "https://schema.org/WebPage" {
            return Some(ObjectType::Note);
        }
        Self::ALL.into_iter().find(|t| t.class_iri().as_str() == iri)
    }
}

// ── Object Metadata (meta.ttl) ──────────────────────────────
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectMeta {
    pub object_type: ObjectType,
    pub title: String,
    pub created: String,
    pub modified: String,
    pub original_url: Option<String>,
    pub mime_type: Option<String>,
    pub slug: Option<String>,
    pub virtual_path: Option<String>,
}

/// Validate a slug: ASCII alphanumeric + dash, no leading/trailing dash, len ≤ 80, non-empty.
pub fn is_valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && !s.contains('/')
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

impl ObjectMeta {
    /// Write `meta.ttl` for the object with this UUID.
    ///
    /// Triples in the file on disk that Cerbo does not model — a user's own
    /// `rdf:type schema:Recipe`, a statement about a linked resource — are
    /// carried over, so a save never deletes what a hand edit or the vocabulary
    /// migration put there.
    pub fn write_to_file(&self, meta_path: &Path, uuid: &str) -> io::Result<()> {
        let extra = fs::read_to_string(meta_path)
            .ok()
            .and_then(|content| crate::rdf::parse(&content).ok())
            .map(|triples| Self::unmodelled_triples(&triples, Some(uuid)))
            .unwrap_or_default();
        crate::fsio::write_atomic_str(meta_path, &self.to_turtle_with(uuid, &extra))
    }

    /// Read `meta.ttl` from Turtle.
    ///
    /// A file that records more than one object class is refused with
    /// `InvalidData`: guessing could make a note a database or vice versa.
    pub fn read_from_file(meta_path: &Path) -> io::Result<Self> {
        let content = fs::read_to_string(meta_path)?;
        // The directory is the object's UUID; it names the object in errors
        // when the file's own subject does not.
        let dir_uuid = meta_path
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned());
        Self::from_turtle(&content, dir_uuid.as_deref())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Serialise as Turtle, with the object's own IRI as the subject.
    pub fn to_turtle(&self, uuid: &str) -> String {
        self.to_turtle_with(uuid, &[])
    }

    /// [`Self::to_turtle`], followed by `extra` — triples Cerbo does not model,
    /// as [`Self::unmodelled_triples`] returns them — in their original order,
    /// each written once.
    pub(crate) fn to_turtle_with(&self, uuid: &str, extra: &[oxrdf::Triple]) -> String {
        use crate::rdf;
        use oxrdf::{Literal, NamedNode, Term, Triple};

        let subject = rdf::object_iri(uuid);
        let text = |v: &str| Term::from(Literal::new_simple_literal(v));

        let mut triples = vec![
            Triple::new(
                subject.clone(),
                rdf::rdf_type(),
                Term::from(self.object_type.class_iri()),
            ),
            Triple::new(subject.clone(), rdf::schema("name"), text(&self.title)),
            Triple::new(
                subject.clone(),
                rdf::schema("dateCreated"),
                Term::from(rdf::date_time(&self.created)),
            ),
            Triple::new(
                subject.clone(),
                rdf::schema("dateModified"),
                Term::from(rdf::date_time(&self.modified)),
            ),
        ];

        // Optional fields keep a fixed order so an unchanged rewrite is byte-stable.
        if let Some(url) = self.original_url.as_deref() {
            // `schema:url` is an IRI. A URL that is not a valid IRI is still the
            // user's source, so it is kept as a literal rather than dropped.
            let object = NamedNode::new(url).map(Term::from).unwrap_or_else(|_| text(url));
            triples.push(Triple::new(subject.clone(), rdf::schema("url"), object));
        }
        for (predicate, value) in [
            (rdf::schema("encodingFormat"), self.mime_type.as_deref()),
            (rdf::cerbo("slug"), self.slug.as_deref()),
            (rdf::cerbo("virtualPath"), self.virtual_path.as_deref()),
        ] {
            if let Some(v) = value {
                triples.push(Triple::new(subject.clone(), predicate, text(v)));
            }
        }

        // A fact stated twice is written once.
        let mut seen = std::collections::HashSet::new();
        triples.extend(extra.iter().filter(|t| seen.insert(*t)).cloned());

        rdf::serialize(&triples)
    }

    /// The triples of a parsed `meta.ttl` that [`Self::from_triples`] does not
    /// turn into a field: anything about another subject, and, about the object
    /// itself, every predicate other than its object class, `schema:name`, the
    /// dates, `schema:url`, `schema:encodingFormat`, `cerbo:slug` and
    /// `cerbo:virtualPath`. Writers carry these over unchanged.
    pub(crate) fn unmodelled_triples(
        triples: &[oxrdf::Triple],
        dir_uuid: Option<&str>,
    ) -> Vec<oxrdf::Triple> {
        let own = own_subject(triples, dir_uuid);
        triples
            .iter()
            .filter(|t| own.as_ref() != Some(&t.subject) || !is_modelled(t))
            .cloned()
            .collect()
    }

    /// Read `meta.ttl` text; `dir_uuid` names the object in errors.
    pub fn from_turtle(content: &str, dir_uuid: Option<&str>) -> Result<Self, String> {
        let triples = crate::rdf::parse(content)
            .map_err(|e| format!("object {}: meta.ttl is not valid Turtle: {e}", dir_uuid.unwrap_or("<unknown>")))?;
        Self::from_triples(&triples, dir_uuid)
    }

    fn empty() -> Self {
        ObjectMeta {
            object_type: ObjectType::Note,
            title: String::new(),
            created: String::new(),
            modified: String::new(),
            original_url: None,
            mime_type: None,
            slug: None,
            virtual_path: None,
        }
    }

    /// Interpret parsed triples. A value is only ever read as a value, so no title
    /// can present itself as a type.
    ///
    /// Only statements about the object itself are read (see [`own_subject`]):
    /// a user's triple about a linked resource — `<https://example.org/137> a
    /// schema:WebPage` — neither changes the object's class nor its title.
    pub(crate) fn from_triples(triples: &[oxrdf::Triple], dir_uuid: Option<&str>) -> Result<Self, String> {
        use crate::rdf::{NS_CERBO, NS_SCHEMA};
        use oxrdf::{NamedOrBlankNode, Term};

        let mut meta = Self::empty();
        let mut classes: Vec<ObjectType> = Vec::new();
        let own = own_subject(triples, dir_uuid);
        let subject_uuid = match &own {
            Some(NamedOrBlankNode::NamedNode(n)) => crate::rdf::uuid_from_object_iri(n.as_str()),
            _ => None,
        };

        for triple in triples.iter().filter(|t| own.as_ref() == Some(&t.subject)) {
            let predicate = triple.predicate.as_str();
            let literal = match &triple.object {
                Term::Literal(l) => Some(l.value()),
                _ => None,
            };

            if triple.predicate == oxrdf::vocab::rdf::TYPE {
                if let Term::NamedNode(n) = &triple.object
                    && let Some(t) = ObjectType::from_class_iri(n.as_str())
                    && !classes.contains(&t)
                {
                    classes.push(t);
                }
                continue;
            }

            if let Some(local) = predicate.strip_prefix(NS_SCHEMA) {
                match local {
                    "name" => {
                        if let Some(v) = literal {
                            meta.title = v.to_string();
                        }
                    }
                    // An IRI since the schema.org switch; a literal before it.
                    "url" => {
                        meta.original_url = match &triple.object {
                            Term::NamedNode(n) => Some(n.as_str().to_string()),
                            _ => literal.map(str::to_string),
                        };
                    }
                    "encodingFormat" => meta.mime_type = literal.map(str::to_string),
                    "dateCreated" => {
                        if let Some(v) = literal {
                            meta.created = v.to_string();
                        }
                    }
                    "dateModified" => {
                        if let Some(v) = literal {
                            meta.modified = v.to_string();
                        }
                    }
                    _ => {}
                }
            } else if let Some(local) = predicate.strip_prefix(NS_CERBO) {
                match local {
                    "slug" => {
                        meta.slug = literal.filter(|v| is_valid_slug(v)).map(str::to_string);
                    }
                    "virtualPath" => {
                        meta.virtual_path = literal
                            .filter(|v| crate::vault::validate_virtual_path(v).is_ok())
                            .map(str::to_string);
                    }
                    _ => {}
                }
            }
        }

        meta.object_type = single_class(&classes, subject_uuid.as_deref().or(dir_uuid))?;
        Ok(meta)
    }

}

/// The object's class from the classes a `meta.ttl` names: none means a note,
/// as it always has; two or more is refused with an error naming the UUID and
/// every class, because guessing could make a note a database or vice versa.
fn single_class(classes: &[ObjectType], uuid: Option<&str>) -> Result<ObjectType, String> {
    match classes {
        [] => Ok(ObjectType::Note),
        [only] => Ok(*only),
        several => {
            let names: Vec<String> = several
                .iter()
                .map(|t| format!("<{}>", t.class_iri().as_str()))
                .collect();
            Err(format!(
                "object {} has more than one object class in meta.ttl: {}",
                uuid.unwrap_or("<unknown>"),
                names.join(", ")
            ))
        }
    }
}

/// The subject a parsed `meta.ttl` describes the object under: the IRI of the
/// directory's UUID when the file uses it, otherwise the first subject in the
/// object store (a copied object keeps its old IRI until its next write).
pub(crate) fn own_subject(triples: &[oxrdf::Triple], dir_uuid: Option<&str>) -> Option<oxrdf::NamedOrBlankNode> {
    use oxrdf::NamedOrBlankNode;

    if let Some(uuid) = dir_uuid {
        let iri = NamedOrBlankNode::from(crate::rdf::object_iri(uuid));
        if triples.iter().any(|t| t.subject == iri) {
            return Some(iri);
        }
    }
    triples
        .iter()
        .find(|t| match &t.subject {
            NamedOrBlankNode::NamedNode(n) => crate::rdf::uuid_from_object_iri(n.as_str()).is_some(),
            _ => false,
        })
        .map(|t| t.subject.clone())
}

/// Whether [`ObjectMeta::from_triples`] reads this triple, about the object
/// itself, into a field — and [`ObjectMeta::to_turtle`] therefore rewrites it.
fn is_modelled(triple: &oxrdf::Triple) -> bool {
    use crate::rdf::{NS_CERBO, NS_SCHEMA};

    if triple.predicate == oxrdf::vocab::rdf::TYPE {
        return matches!(&triple.object, oxrdf::Term::NamedNode(n)
            if ObjectType::from_class_iri(n.as_str()).is_some());
    }
    let predicate = triple.predicate.as_str();
    match (predicate.strip_prefix(NS_SCHEMA), predicate.strip_prefix(NS_CERBO)) {
        (Some(local), _) => matches!(
            local,
            "name" | "dateCreated" | "dateModified" | "url" | "encodingFormat"
        ),
        (_, Some(local)) => matches!(local, "slug" | "virtualPath"),
        _ => false,
    }
}

// ── Core Functions ────────────────────────────────────────────

/// The objects folder of the vault whose root is `ctx.config_dir`.
pub fn objects_dir(ctx: &CerboContext) -> PathBuf {
    crate::layout::objects_dir(&ctx.config_dir)
}

pub fn object_path(ctx: &CerboContext, uuid: &str) -> PathBuf {
    crate::layout::object_dir(&ctx.config_dir, uuid)
}

/// Fail when the vault's root folder is gone, so a writer that outlives its
/// vault (a long-running `cerbo mcp --vault`, say) cannot bring a deleted
/// vault back as a stray `vault/` with one page in it.
fn require_vault_dir(ctx: &CerboContext) -> Result<(), String> {
    if ctx.config_dir.is_dir() {
        Ok(())
    } else {
        Err(format!("Vault is gone: {} does not exist", ctx.config_dir.display()))
    }
}

fn create_object_dir(ctx: &CerboContext, obj_dir: &std::path::Path) -> Result<(), String> {
    require_vault_dir(ctx)?;
    fs::create_dir_all(obj_dir).map_err(|e| format!("Failed to create object dir: {}", e))
}

/// Create a new object with the given type and title.
/// Generates a new UUID if none provided.
pub fn object_create(
    ctx: &CerboContext,
    uuid: Option<String>,
    obj_type: ObjectType,
    title: String,
) -> Result<String, String> {
    let uuid = uuid.unwrap_or_else(|| Uuid::new_v4().to_string());
    let obj_dir = object_path(ctx, &uuid);

    create_object_dir(ctx, &obj_dir)?;

    // Create meta.ttl
    let now = chrono::Utc::now().to_rfc3339();
    let auto_slug = match obj_type {
        ObjectType::Note => {
            let parsed_uuid = Uuid::parse_str(&uuid).unwrap_or_else(|_| Uuid::new_v4());
            Some(crate::slug::slugify(&title, parsed_uuid))
        }
        _ => None,
    };
    let meta = ObjectMeta {
        object_type: obj_type,
        title: title.clone(),
        created: now.clone(),
        modified: now,
        original_url: None,
        mime_type: None,
        slug: auto_slug,
        virtual_path: None,
    };

    let meta_path = obj_dir.join("meta.ttl");
    meta.write_to_file(&meta_path, &uuid)
        .map_err(|e| format!("Failed to write meta.ttl: {}", e))?;

    write_initial_content(&obj_dir, obj_type, &title)?;

    sync_index(ctx, &uuid);
    if !matches!(obj_type, ObjectType::Attachment) {
        crate::guide::after_structure_change(ctx);
    }
    Ok(uuid)
}

/// Create an object with custom metadata (slug and virtual path).
pub fn object_create_with_metadata(
    ctx: &CerboContext,
    uuid: Option<String>,
    obj_type: ObjectType,
    title: String,
    custom_slug: Option<String>,
    virtual_path: Option<String>,
) -> Result<String, String> {
    let uuid = uuid.unwrap_or_else(|| Uuid::new_v4().to_string());
    let obj_dir = object_path(ctx, &uuid);

    create_object_dir(ctx, &obj_dir)?;

    // Create meta.ttl
    let now = chrono::Utc::now().to_rfc3339();
    let slug = match obj_type {
        ObjectType::Note => {
            if let Some(custom) = custom_slug {
                Some(custom)
            } else {
                let parsed_uuid = Uuid::parse_str(&uuid).unwrap_or_else(|_| Uuid::new_v4());
                Some(crate::slug::slugify(&title, parsed_uuid))
            }
        }
        _ => None,
    };
    let meta = ObjectMeta {
        object_type: obj_type,
        title: title.clone(),
        created: now.clone(),
        modified: now,
        original_url: None,
        mime_type: None,
        slug,
        virtual_path,
    };

    let meta_path = obj_dir.join("meta.ttl");
    meta.write_to_file(&meta_path, &uuid)
        .map_err(|e| format!("Failed to write meta.ttl: {}", e))?;

    write_initial_content(&obj_dir, obj_type, &title)?;

    sync_index(ctx, &uuid);
    if !matches!(obj_type, ObjectType::Attachment) {
        crate::guide::after_structure_change(ctx);
    }
    Ok(uuid)
}

/// The first content file of a new object: `page.md` with the title as its
/// heading for text types, an empty `canvas.json` for a canvas, nothing for
/// an attachment or a database (their files come from their own writers).
fn write_initial_content(obj_dir: &Path, obj_type: ObjectType, title: &str) -> Result<(), String> {
    match obj_type {
        ObjectType::Attachment | ObjectType::Database => Ok(()),
        ObjectType::Canvas => crate::fsio::write_atomic_str(
            &obj_dir.join(crate::canvas::CANVAS_FILE),
            &crate::canvas::Canvas::default().to_canonical_json(),
        )
        .map_err(|e| format!("Failed to write {}: {e}", crate::canvas::CANVAS_FILE)),
        ObjectType::Note | ObjectType::Memory | ObjectType::Ontology | ObjectType::View => {
            crate::fsio::write_atomic_str(&obj_dir.join("page.md"), &format!("# {title}\n"))
                .map_err(|e| format!("Failed to write page.md: {e}"))
        }
    }
}

/// Where deleted objects are kept. Nothing prunes it: emptying the trash is the
/// user's call, never Cerbo's.
pub fn trash_dir(ctx: &CerboContext) -> PathBuf {
    crate::layout::trash_dir(&ctx.config_dir)
}

/// Delete an object by UUID.
///
/// The object's directory is moved into `trash/` rather than destroyed,
/// so a mistaken delete is recoverable from the vault itself. Every file inside
/// it is preserved byte-for-byte — the move is a rename, not a copy.
pub fn object_delete(ctx: &CerboContext, uuid: &str) -> Result<(), String> {
    // The default view holds the sidebar layout (spec `vault-tree-view`).
    crate::tree::refuse_default_view(ctx, uuid, crate::view::DEFAULT_VIEW_DELETE_ERROR)?;
    let obj_dir = object_path(ctx, uuid);

    if !obj_dir.exists() {
        return Err(format!("Object not found: {}", uuid));
    }

    // An object whose `meta.ttl` cannot be read is left where it is; the
    // refusal happens before anything is moved.
    let meta_path = obj_dir.join("meta.ttl");
    if meta_path.exists() {
        ObjectMeta::read_from_file(&meta_path).map_err(|e| format!("Failed to read meta.ttl: {}", e))?;
    }

    let trash = trash_dir(ctx);
    fs::create_dir_all(&trash)
        .map_err(|e| format!("Failed to create trash directory: {}", e))?;

    let entry = unique_trash_entry(&trash, uuid);
    fs::rename(&obj_dir, &entry)
        .map_err(|e| format!("Failed to move object to trash: {}", e))?;

    sync_index(ctx, uuid);
    crate::guide::after_structure_change(ctx);
    Ok(())
}

/// `<timestamp>-<uuid>`, so the entry says both which object it was and when it
/// went. A suffix disambiguates the same object deleted twice in one instant.
fn unique_trash_entry(trash: &Path, uuid: &str) -> PathBuf {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%.6fZ");
    let base = format!("{stamp}-{uuid}");

    let mut candidate = trash.join(&base);
    let mut n = 1;
    while candidate.exists() {
        candidate = trash.join(format!("{base}-{n}"));
        n += 1;
    }
    candidate
}

/// Import an ontology URL as an Ontology object (`cerbo import-ontology`):
/// the file is parsed as RDF and stored as `ontology.ttl`
/// ([`crate::ontology::import_with`]); a file that is not RDF creates nothing.
///
/// With `registration = Some((prefix, namespace))`, the vault's
/// `cerbo.toml` (in `ctx.config_dir`) then maps `prefix` to `namespace`
/// and the new object's UUID. Without it the map is left alone. The prefix and
/// namespace are checked before anything is fetched or created. `title`
/// names the object; without it the vocabulary's own title is used.
pub fn object_import_ontology(
    ctx: &CerboContext,
    url: &str,
    registration: Option<(&str, &str)>,
    title: Option<&str>,
) -> Result<String, String> {
    let done = crate::ontology::import_with(ctx, url, registration, title, fetch_url_content)?;
    Ok(done["uuid"].as_str().unwrap_or_default().to_string())
}

/// Largest ontology file `object_import_ontology` takes, in bytes (the
/// bundled schema.org vocabulary is about 1 MB).
const ONTOLOGY_MAX_BYTES: u64 = 20 * 1024 * 1024;

/// Fetch an ontology file over http or https.
fn fetch_url_content(url: &str) -> Result<String, String> {
    crate::http::fetch_text(url, ONTOLOGY_MAX_BYTES, std::time::Duration::from_secs(60))
}

pub fn object_read(ctx: &CerboContext, uuid: &str) -> Result<String, String> {
    let obj_dir = object_path(ctx, uuid);
    let page_path = obj_dir.join("page.md");

    fs::read_to_string(&page_path)
        .map_err(|e| format!("Failed to read page.md: {}", e))
}

/// Write page.md content for an object.
///
/// Only the object's own files are written; the objects it links to are never
/// touched. Its graph in the semantic index is updated afterwards.
pub fn object_write(ctx: &CerboContext, uuid: &str, content: &str) -> Result<(), String> {
    write_page_content(ctx, uuid, content)?;
    sync_index(ctx, uuid);
    Ok(())
}

/// [`object_write`] without the index update, for callers that write more of
/// the object's files first and then call [`sync_index`] once.
pub(crate) fn write_page_content(ctx: &CerboContext, uuid: &str, content: &str) -> Result<(), String> {
    let obj_dir = object_path(ctx, uuid);

    if !obj_dir.exists() {
        return Err(format!("Object not found: {}", uuid));
    }

    // Links into this vault are stored in its own form, `cerbo:///<uuid>`, so
    // the file never carries the vault's id (an agent may paste the absolute
    // IRI a query returned).
    let content = match crate::vault_identity::read(&ctx.config_dir) {
        Ok(Some(vault)) => crate::uri::relativize_text(content, &vault),
        _ => content.to_string(),
    };
    // An object whose `meta.ttl` cannot be read (two object classes, say) is
    // not written: guessing its type could write into the wrong kind.
    let meta_path = obj_dir.join("meta.ttl");
    if meta_path.exists() {
        ObjectMeta::read_from_file(&meta_path).map_err(|e| format!("Failed to read meta.ttl: {}", e))?;
    }
    let page_path = obj_dir.join("page.md");
    // Saving the text the page already holds (an editor saving on leave, an
    // agent writing back what it read) changes nothing: neither page.md nor
    // meta.ttl's dateModified is touched, so a vault in git stays clean.
    if fs::read_to_string(&page_path).is_ok_and(|current| current == content) {
        return Ok(());
    }
    crate::fsio::write_atomic_str(&page_path, &content)
        .map_err(|e| format!("Failed to write page.md: {}", e))?;

    // Update modified timestamp in meta.ttl
    update_modified_date(&meta_path, uuid)?;

    for target in broken_links(ctx, &content) {
        eprintln!("cerbo: broken link in page {uuid}: {target} does not exist");
    }

    Ok(())
}

/// Stamp `schema:dateModified` with the current time.
///
/// Re-serialising from the parsed fields also rewrites a legacy `meta.ttl` as
/// valid Turtle, which is safe now that the reader recovers the real type and
/// title from a damaged file rather than the injected ones.
fn update_modified_date(meta_path: &Path, uuid: &str) -> Result<(), String> {
    if !meta_path.exists() {
        return Ok(());
    }

    let mut meta = ObjectMeta::read_from_file(meta_path)
        .map_err(|e| format!("Failed to read meta.ttl: {}", e))?;
    meta.modified = chrono::Utc::now().to_rfc3339();

    meta.write_to_file(meta_path, uuid)
        .map_err(|e| format!("Failed to update meta.ttl: {}", e))
}

/// The `cerbo://` link targets in `content` that are not live objects — a
/// malformed id, or an object that does not exist — each once. They are
/// reported, never fixed: nothing is written, and no directory is created.
pub fn broken_links(ctx: &CerboContext, content: &str) -> Vec<String> {
    let mut broken = Vec::new();
    for target in crate::links::extract_cerbo_links(content) {
        if !crate::links::is_live_target(ctx, &target) && !broken.contains(&target) {
            broken.push(target);
        }
    }
    broken
}

// ── Semantic index sync ──────────────────────────────────────

/// The vault that `ctx` writes objects into: its `config_dir` is the vault
/// root, holding `cerbo.toml`. Any other context (the global XDG config, a
/// bare test directory) has no semantic index.
pub(crate) fn vault_of(ctx: &CerboContext) -> Option<crate::VaultContext> {
    if !crate::layout::is_vault(&ctx.config_dir) {
        return None;
    }
    Some(crate::VaultContext {
        vault_path: ctx.config_dir.clone(),
        // The index reads only `cache_dir` from the global context.
        global: ctx.clone(),
    })
}

/// Bring the object's graph in the vault's semantic index up to date after its
/// files were written, created or trashed (design D10). Never fails the write;
/// see [`crate::semantic::sync_objects`].
pub(crate) fn sync_index(ctx: &CerboContext, uuid: &str) {
    if let Some(vault_ctx) = vault_of(ctx) {
        crate::semantic::sync_objects(&vault_ctx, &[uuid.to_string()]);
    }
}

// ── Listing, moving and renaming any object ────────────────────

/// One object of the vault, as the sidebar tree lists it (spec `object-tree`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectEntry {
    pub uuid: String,
    pub title: String,
    pub object_type: ObjectType,
    /// `None` at the root or when the stored value is invalid.
    pub virtual_path: Option<String>,
    /// Whether the object has a `page.md`, so it opens in the page editor.
    pub has_page: bool,
    /// An attachment's file name on disk; `None` for other objects.
    pub file: Option<String>,
}

/// List every object of the vault: each directory of `vault/` with a
/// `meta.ttl` or a `page.md`, sorted by title. Leftovers of an interrupted
/// write are skipped, and so is an object whose `meta.ttl` records two object
/// classes (it is neither until the user fixes it). A `page.md` without a
/// `meta.ttl` is an untitled note.
pub fn object_list(ctx: &CerboContext) -> Result<Vec<ObjectEntry>, String> {
    let dir = objects_dir(ctx);
    let mut objects = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(objects),
        Err(e) => return Err(format!("object_list read_dir: {e}")),
    };
    for entry in entries {
        let entry = entry.map_err(|e| format!("object_list entry: {e}"))?;
        let uuid = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if crate::fsio::is_temp_name(&uuid) || !path.is_dir() {
            continue;
        }
        let has_page = path.join("page.md").exists();
        let meta = match ObjectMeta::read_from_file(&path.join("meta.ttl")) {
            Ok(meta) => Some(meta),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                eprintln!("Warning: skipping object {uuid}: {e}");
                continue;
            }
        };
        let Some(meta) = meta else {
            if has_page {
                objects.push(ObjectEntry {
                    uuid,
                    title: "Untitled".to_string(),
                    object_type: ObjectType::Note,
                    virtual_path: None,
                    has_page,
                    file: None,
                });
            }
            continue;
        };
        let file = (meta.object_type == ObjectType::Attachment)
            .then(|| attachment_file_in(&path, &meta.title))
            .flatten()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()));
        let title = Some(meta.title).filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled".to_string());
        objects.push(ObjectEntry {
            uuid,
            title,
            object_type: meta.object_type,
            virtual_path: meta.virtual_path.filter(|p| !p.is_empty()),
            has_page,
            file,
        });
    }
    objects.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.uuid.cmp(&b.uuid)));
    Ok(objects)
}

/// The objects the "All notes" tree shows: every object but views (spec
/// `object-tree`, "Tree lists every object but views").
pub fn tree_objects(ctx: &CerboContext) -> Result<Vec<ObjectEntry>, String> {
    let mut objects = object_list(ctx)?;
    objects.retain(|o| o.object_type != ObjectType::View);
    Ok(objects)
}

/// Read the metadata of `uuid`, naming a missing object plainly.
fn read_meta(ctx: &CerboContext, uuid: &str) -> Result<ObjectMeta, String> {
    match ObjectMeta::read_from_file(&object_path(ctx, uuid).join("meta.ttl")) {
        Ok(meta) => Ok(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(format!("Object not found: {uuid}")),
        Err(e) => Err(format!("Failed to read meta.ttl of {uuid}: {e}")),
    }
}

/// Move any object but a view to the folder `path` of the tree (`None` or
/// empty is the root). Only its `meta.ttl` changes (spec `object-tree`,
/// "Object row actions").
pub fn object_move(ctx: &CerboContext, uuid: &str, path: Option<String>) -> Result<(), String> {
    if read_meta(ctx, uuid)?.object_type == ObjectType::View {
        return Err(format!("{uuid} is a view; views have no folder"));
    }
    crate::page::page_update_virtual_path(ctx, uuid.to_string(), path)
}

/// Rename any object. A page also gets the new title as its first heading; a
/// view or another object changes only its `meta.ttl`, so an attachment keeps
/// its file name. The default view cannot be renamed.
pub fn object_rename(ctx: &CerboContext, uuid: &str, title: &str) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("the title must not be empty".to_string());
    }
    let dir = object_path(ctx, uuid);
    let mut meta = read_meta(ctx, uuid)?;
    if meta.object_type == ObjectType::View && crate::tree::is_default_view_meta(&dir.join("meta.ttl")) {
        return Err("the default view cannot be renamed".to_string());
    }
    if dir.join("page.md").exists() {
        return crate::page::page_update_title(ctx, uuid.to_string(), title.to_string());
    }
    if meta.title == title {
        return Ok(());
    }
    meta.title = title.to_string();
    meta.write_to_file(&dir.join("meta.ttl"), uuid)
        .map_err(|e| format!("Failed to write meta.ttl of {uuid}: {e}"))?;
    sync_index(ctx, uuid);
    crate::guide::after_structure_change(ctx);
    Ok(())
}

/// Create an object of `obj_type` titled `title` in the tree folder
/// `virtual_path`, as the desktop's New menu does (spec `object-creation`).
/// A page gets a `page.md`; a view starts with no nodes and has no folder;
/// a database starts with one table and a canvas with no cards.
/// Other types cannot be created this way yet.
pub fn object_create_typed(
    ctx: &CerboContext,
    obj_type: ObjectType,
    title: &str,
    virtual_path: Option<String>,
    run: crate::view::QueryRunner<'_>,
) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("the title must not be empty".to_string());
    }
    match obj_type {
        ObjectType::Note => {
            let path = virtual_path.filter(|p| !p.is_empty());
            if let Some(p) = &path {
                crate::vault::validate_virtual_path(p).map_err(|e| format!("invalid virtualPath {p:?}: {e}"))?;
            }
            crate::page::page_create_with_metadata(ctx, title.to_string(), None, path)
        }
        ObjectType::View => crate::view::view_create(ctx, title, &[], run),
        ObjectType::Database => crate::database_edit::database_create(ctx, title, virtual_path),
        ObjectType::Canvas => crate::canvas::canvas_create(ctx, title, virtual_path),
        other => Err(format!("a {} cannot be created here", other.as_str())),
    }
}

// ── Attachment Management ──────────────────────────────────────

/// Add an attachment to a page.
/// Creates a type: Attachment object, copies the file, returns UUID. The
/// attachment takes the page's folder in the tree (spec `page-attachments`,
/// "Attachment takes its page's folder"); a page that cannot be read puts it
/// at the root.
pub fn attachment_add(ctx: &CerboContext, page_uuid: &str, file_path: &std::path::Path) -> Result<String, String> {
    let file_name = file_path
        .file_name()
        .ok_or("Invalid file path".to_string())?
        .to_string_lossy()
        .to_string();

    attachment_create(ctx, &file_name, page_folder(ctx, Some(page_uuid)), |dest| {
        crate::fsio::copy_atomic(file_path, dest)
            .map(|_| ())
            .map_err(|e| format!("Failed to copy {}: {}", file_name, e))
    })
}

/// Add an attachment from in-memory bytes (a dropped or pasted fragment).
/// `name` becomes the file name and title; only its last path component is
/// used, so a name can never write outside the new object. Returns the UUID.
pub fn attachment_add_bytes(ctx: &CerboContext, name: &str, bytes: &[u8]) -> Result<String, String> {
    attachment_add_bytes_to_page(ctx, None, name, bytes)
}

/// Add an attachment from in-memory bytes to the page `page_uuid`: as
/// [`attachment_add_bytes`], with the page's folder in the tree.
pub fn attachment_add_bytes_to_page(
    ctx: &CerboContext,
    page_uuid: Option<&str>,
    name: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let file_name = std::path::Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| format!("Invalid attachment name: {:?}", name))?;

    attachment_create(ctx, &file_name, page_folder(ctx, page_uuid), |dest| {
        crate::fsio::write_atomic(dest, bytes).map_err(|e| format!("Failed to write {}: {}", file_name, e))
    })
}

/// Add the file at `source` as an attachment titled `name` in the tree folder
/// `folder` (`None` is the root): what an agent's `attachment_create` does
/// (change `agent-attachment-tools`). Only the last component of `name` is
/// used; the source is kept.
pub fn attachment_add_file_in(
    ctx: &CerboContext,
    source: &std::path::Path,
    name: &str,
    folder: Option<String>,
) -> Result<String, String> {
    let file_name = attachment_name(name)?;
    attachment_create(ctx, &file_name, attachment_folder(folder)?, |dest| {
        crate::fsio::copy_atomic(source, dest).map(|_| ()).map_err(|e| format!("Failed to copy {}: {}", source.display(), e))
    })
}

/// As [`attachment_add_file_in`], from bytes already in memory (a download).
pub fn attachment_add_bytes_in(
    ctx: &CerboContext,
    name: &str,
    folder: Option<String>,
    bytes: &[u8],
) -> Result<String, String> {
    let file_name = attachment_name(name)?;
    attachment_create(ctx, &file_name, attachment_folder(folder)?, |dest| {
        crate::fsio::write_atomic(dest, bytes).map_err(|e| format!("Failed to write {}: {}", file_name, e))
    })
}

/// The file name an attachment called `name` gets: its last path component.
fn attachment_name(name: &str) -> Result<String, String> {
    std::path::Path::new(name.trim())
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| format!("Invalid attachment name: {:?}", name))
}

/// A folder an agent named, checked; empty is the root.
fn attachment_folder(folder: Option<String>) -> Result<Option<String>, String> {
    let folder = folder.map(|f| f.trim().trim_matches('/').to_string()).filter(|f| !f.is_empty());
    if let Some(f) = &folder {
        crate::vault::validate_virtual_path(f).map_err(|e| format!("invalid path {f:?}: {e}"))?;
    }
    Ok(folder)
}

/// Whether `uuid` is an Attachment object; an error says what it is not.
pub fn require_attachment(ctx: &CerboContext, uuid: &str) -> Result<ObjectMeta, String> {
    attachment_meta(ctx, uuid)
}

/// The tree folder of the page `page_uuid`, if it has one and can be read.
fn page_folder(ctx: &CerboContext, page_uuid: Option<&str>) -> Option<String> {
    let uuid = page_uuid.filter(|u| !u.is_empty())?;
    ObjectMeta::read_from_file(&object_path(ctx, uuid).join("meta.ttl"))
        .ok()?
        .virtual_path
        .filter(|p| !p.is_empty())
}

/// Build an Attachment object holding `file_name` (written by `write_file`) in a
/// temporary directory under `objects/`, then rename it into place. A failure
/// at any step drops the temporary directory, so no partial object is left;
/// vault scans skip the temporary name while it exists.
///
/// The object's own files keep their names: an attachment called `meta.ttl` or
/// `page.md` is stored as `attachment-<name>`, as the vault importer does, and
/// keeps its name as the title.
fn attachment_create(
    ctx: &CerboContext,
    file_name: &str,
    virtual_path: Option<String>,
    write_file: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<String, String> {
    let stored_name = attachment_file_name(file_name);

    let uuid = Uuid::new_v4().to_string();
    let objects = objects_dir(ctx);
    require_vault_dir(ctx)?;
    fs::create_dir_all(&objects).map_err(|e| format!("Failed to create objects dir: {}", e))?;

    let staging = tempfile::Builder::new()
        .prefix(crate::fsio::TEMP_PREFIX)
        .tempdir_in(&objects)
        .map_err(|e| format!("Failed to create object dir: {}", e))?;

    let file_path = staging.path().join(&stored_name);
    write_file(&file_path)?;

    // Detect MIME type from file extension
    let mime_type = detect_mime_type(&file_path);

    let now = chrono::Utc::now().to_rfc3339();
    let meta = ObjectMeta {
        object_type: ObjectType::Attachment,
        title: file_name.to_string(),
        created: now.clone(),
        modified: now,
        original_url: None,
        mime_type: Some(mime_type),
        slug: None,
        virtual_path,
    };
    meta.write_to_file(&staging.path().join("meta.ttl"), &uuid)
        .map_err(|e| format!("Failed to write meta.ttl: {}", e))?;

    // No page.md for attachments

    fs::rename(staging.path(), object_path(ctx, &uuid))
        .map_err(|e| format!("Failed to store {}: {}", file_name, e))?;
    // The directory now lives under its UUID; there is nothing left to remove.
    let _ = staging.keep();

    sync_index(ctx, &uuid);
    Ok(uuid)
}

/// The name an attachment titled `title` has on disk. The object's own files
/// keep their names, so an attachment called `meta.ttl` or `page.md` is stored
/// as `attachment-<name>`.
pub fn attachment_file_name(title: &str) -> String {
    if matches!(title, "meta.ttl" | "page.md") {
        format!("attachment-{title}")
    } else {
        title.to_string()
    }
}

/// The metadata of `uuid` when it is an Attachment object; an error naming
/// what it is otherwise. Guards every call that acts on "an attachment", so a
/// page UUID passed by mistake is refused instead of acted on.
fn attachment_meta(ctx: &CerboContext, uuid: &str) -> Result<ObjectMeta, String> {
    let meta_path = object_path(ctx, uuid).join("meta.ttl");
    let meta = match ObjectMeta::read_from_file(&meta_path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(format!("Object not found: {uuid}")),
        Err(e) => return Err(format!("Failed to read meta.ttl: {e}")),
    };
    if meta.object_type != ObjectType::Attachment {
        return Err(format!("Not an attachment: {uuid}"));
    }
    Ok(meta)
}

/// Delete an attachment object (it goes to the vault trash). Pages that link
/// to it are not edited. Anything that is not an Attachment is refused.
pub fn attachment_delete(ctx: &CerboContext, attachment_uuid: &str) -> Result<(), String> {
    attachment_meta(ctx, attachment_uuid)?;
    object_delete(ctx, attachment_uuid)
}

/// The file of an attachment object, for opening it outside the app.
pub fn attachment_file_path(ctx: &CerboContext, attachment_uuid: &str) -> Result<PathBuf, String> {
    let meta = attachment_meta(ctx, attachment_uuid)?;
    let dir = object_path(ctx, attachment_uuid);
    Ok(attachment_file_in(&dir, &meta.title).unwrap_or_else(|| dir.join(attachment_file_name(&meta.title))))
}

/// The file of the attachment in `dir` titled `title`: the file named after
/// the title when there is one, else the only file that is not one of the
/// object's own (`meta.ttl`, `annotations.ttl`), so a renamed attachment keeps
/// its file. `None` when neither is found.
pub(crate) fn attachment_file_in(dir: &Path, title: &str) -> Option<PathBuf> {
    let by_title = dir.join(attachment_file_name(title));
    if by_title.is_file() {
        return Some(by_title);
    }
    let mut files = fs::read_dir(dir).ok()?.filter_map(Result::ok).filter(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        e.path().is_file()
            && !matches!(name.as_ref(), "meta.ttl" | "annotations.ttl")
            && !crate::fsio::is_temp_name(&name)
    });
    let only = files.next()?;
    files.next().is_none().then(|| only.path())
}

/// Whether the attachment `attachment_uuid` of a git-backed vault was never
/// downloaded: its file still holds the LFS pointer (spec `vault-git-lfs`
/// "Missing attachment content"). Such a file is never served as the
/// attachment's content.
pub fn attachment_not_downloaded(ctx: &CerboContext, attachment_uuid: &str) -> bool {
    match attachment_file_path(ctx, attachment_uuid) {
        Ok(path) => crate::git::lfs::is_not_downloaded(&path) && crate::git::is_git_backed(&ctx.config_dir),
        Err(_) => false,
    }
}

/// When the attachment `attachment_uuid` is [not
/// downloaded](attachment_not_downloaded), the error to give instead of its
/// content.
pub fn not_downloaded_error(ctx: &CerboContext, attachment_uuid: &str) -> Option<String> {
    if !attachment_not_downloaded(ctx, attachment_uuid) {
        return None;
    }
    let title = attachment_meta(ctx, attachment_uuid).map(|m| m.title).unwrap_or_else(|_| attachment_uuid.to_string());
    Some(format!(
        "{title} is not downloaded: its bytes are still on the vault's LFS server; the next sync downloads it"
    ))
}

/// What the desktop shows for one attachment of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttachmentInfo {
    pub uuid: String,
    /// The file's original name.
    pub title: String,
    pub mime_type: Option<String>,
    /// Its bytes were never downloaded ([`attachment_not_downloaded`]).
    pub not_downloaded: bool,
}

/// List the attachments a page uses: the `cerbo://` links in its `page.md`
/// whose target is an Attachment, each once, in order of first appearance.
/// Read from the page itself, so it needs no index.
pub fn attachment_list(ctx: &CerboContext, page_uuid: &str) -> Result<Vec<String>, String> {
    Ok(attachment_infos(ctx, page_uuid)?.into_iter().map(|a| a.uuid).collect())
}

/// [`attachment_list`] with each attachment's title and MIME type.
pub fn attachment_infos(ctx: &CerboContext, page_uuid: &str) -> Result<Vec<AttachmentInfo>, String> {
    let page_path = object_path(ctx, page_uuid).join("page.md");
    let content = match fs::read_to_string(&page_path) {
        Ok(content) => content,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Failed to read page.md: {}", e)),
    };

    let mut attachments: Vec<AttachmentInfo> = Vec::new();
    let mut git_backed: Option<bool> = None;
    for target in crate::links::extract_cerbo_links(&content) {
        if attachments.iter().any(|a| a.uuid == target) || !crate::links::is_live_target(ctx, &target) {
            continue;
        }
        let meta_path = object_path(ctx, &target).join("meta.ttl");
        match ObjectMeta::read_from_file(&meta_path) {
            Ok(meta) if meta.object_type == ObjectType::Attachment => {
                let dir = object_path(ctx, &target);
                let file = attachment_file_in(&dir, &meta.title).unwrap_or_else(|| dir.join(attachment_file_name(&meta.title)));
                let not_downloaded = crate::git::lfs::is_not_downloaded(&file)
                    && *git_backed.get_or_insert_with(|| crate::git::is_git_backed(&ctx.config_dir));
                attachments.push(AttachmentInfo { uuid: target, title: meta.title, mime_type: meta.mime_type, not_downloaded })
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("Warning: skipping linked object {target}: {e}"),
        }
    }

    Ok(attachments)
}

/// Detect MIME type from file extension.
pub(crate) fn detect_mime_type(file_path: &std::path::Path) -> String {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "png" => "image/png".to_string(),
        "jpg" | "jpeg" => "image/jpeg".to_string(),
        "gif" => "image/gif".to_string(),
        "webp" => "image/webp".to_string(),
        "svg" => "image/svg+xml".to_string(),
        "bmp" => "image/bmp".to_string(),
        "pdf" => "application/pdf".to_string(),
        "txt" => "text/plain".to_string(),
        "md" => "text/markdown".to_string(),
        "html" | "htm" => "text/html".to_string(),
        _ => "application/octet-stream".to_string(),
    }
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use crate::CerboContext;
    use std::fs;

    /// A vault of its own for each test. The returned `TempDir` guard must stay
    /// alive for the whole test — dropping it removes the directory.
    fn create_test_context() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        fs::create_dir_all(crate::layout::objects_dir(&dir)).unwrap();
        let ctx = CerboContext {
            config_dir: dir.clone(),
            cache_dir: dir.join("cache"),
        };
        (tmp, ctx)
    }

    #[test]
    fn create_refuses_a_vault_whose_cerbo_folder_is_gone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let gone = tmp.path().join("deleted-vault");
        let ctx = CerboContext { config_dir: gone.clone(), cache_dir: tmp.path().join("cache") };
        let err = object_create(&ctx, None, ObjectType::Note, "Index".into()).unwrap_err();
        assert!(err.contains("Vault is gone"), "{err}");
        assert!(!gone.exists(), "a deleted vault must not come back");
    }

    #[test]
    fn writing_the_same_text_leaves_page_and_meta_untouched() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, None, ObjectType::Note, "Notes".to_string()).unwrap();
        let dir = object_path(&ctx, &uuid);
        let meta_before = fs::read_to_string(dir.join("meta.ttl")).unwrap();
        let page_mtime = fs::metadata(dir.join("page.md")).unwrap().modified().unwrap();

        // What the editor saves when the page was only viewed.
        let same = object_read(&ctx, &uuid).unwrap();
        crate::annotations::page_write_with_annotations(&ctx, &uuid, &same).unwrap();
        object_write(&ctx, &uuid, &same).unwrap();

        assert_eq!(fs::read_to_string(dir.join("meta.ttl")).unwrap(), meta_before);
        assert_eq!(fs::metadata(dir.join("page.md")).unwrap().modified().unwrap(), page_mtime);

        // A real edit still stamps dateModified.
        std::thread::sleep(std::time::Duration::from_millis(10));
        object_write(&ctx, &uuid, "# Notes\n\n137\n").unwrap();
        assert_eq!(object_read(&ctx, &uuid).unwrap(), "# Notes\n\n137\n");
        assert_ne!(fs::read_to_string(dir.join("meta.ttl")).unwrap(), meta_before);
    }

    #[test]
    fn test_object_create_and_read() {
        let (_tmp, ctx) = create_test_context();

        // Create a note
        let uuid = object_create(&ctx, None, ObjectType::Note, "Test Page".to_string()).unwrap();
        assert!(!uuid.is_empty());

        // Read page.md
        let content = object_read(&ctx, &uuid).unwrap();
        assert!(content.contains("# Test Page"));

        // Cleanup
        let _ = object_delete(&ctx, &uuid);
    }

    #[test]
    fn test_object_create_with_specific_uuid() {
        let (_tmp, ctx) = create_test_context();

        let test_uuid = "test-uuid-1234";
        let uuid = object_create(&ctx, Some(test_uuid.to_string()), ObjectType::Note, "Another Page".to_string()).unwrap();
        assert_eq!(uuid, test_uuid);

        let _ = object_delete(&ctx, test_uuid);
    }

    #[test]
    fn test_object_read_nonexistent() {
        let (_tmp, ctx) = create_test_context();

        let result = object_read(&ctx, "non-existent-uuid");
        assert!(result.is_err());

    }

    #[test]
    fn test_object_delete_nonexistent() {
        let (_tmp, ctx) = create_test_context();

        let result = object_delete(&ctx, "non-existent-uuid");
        assert!(result.is_err());

    }

    #[test]
    fn test_object_write_and_read() {
        let (_tmp, ctx) = create_test_context();

        let uuid = object_create(&ctx, None, ObjectType::Note, "Editable Page".to_string()).unwrap();

        // Write new content
        let new_content = "# Editable Page\n\nThis is updated content.";
        object_write(&ctx, &uuid, new_content).unwrap();

        // Read back
        let content = object_read(&ctx, &uuid).unwrap();
        assert!(content.contains("This is updated content."));

        let _ = object_delete(&ctx, &uuid);
    }

    #[test]
    fn test_object_type_attachment() {
        let (_tmp, ctx) = create_test_context();

        // Create an Attachment object (no page.md)
        let uuid = object_create(&ctx, None, ObjectType::Attachment, "image.png".to_string()).unwrap();

        let obj_dir = object_path(&ctx, &uuid);
        assert!(obj_dir.exists());
        assert!(!obj_dir.join("page.md").exists()); // No page.md for attachments

        let _ = object_delete(&ctx, &uuid);
    }

    #[test]
    fn test_object_type_ontology() {
        let (_tmp, ctx) = create_test_context();

        // Create an Ontology object
        let uuid = object_create(&ctx, None, ObjectType::Ontology, "Schema.org".to_string()).unwrap();

        let obj_dir = object_path(&ctx, &uuid);
        assert!(obj_dir.join("page.md").exists()); // Has page.md
        assert!(obj_dir.join("meta.ttl").exists());

        let _ = object_delete(&ctx, &uuid);
    }

    #[test]
    fn test_meta_ttl_creation() {
        let (_tmp, ctx) = create_test_context();

        let uuid = object_create(&ctx, None, ObjectType::Note, "Meta Test".to_string()).unwrap();

        let obj_dir = object_path(&ctx, &uuid);
        let meta_path = obj_dir.join("meta.ttl");
        assert!(meta_path.exists());

        let content = fs::read_to_string(&meta_path).unwrap();
        assert!(content.contains("schema:NoteDigitalDocument"), "{content}");
        assert!(content.contains(r#"schema:name "Meta Test""#), "{content}");
        assert!(content.contains("schema:dateModified"), "{content}");
        assert!(content.contains("@prefix schema: <https://schema.org/>"), "{content}");
        assert!(crate::rdf::parse(&content).is_ok(), "meta.ttl must be valid Turtle:\n{content}");

        let _ = object_delete(&ctx, &uuid);
    }

    #[test]
    fn test_object_create_product_has_slug() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, None, ObjectType::Note, "My Test Page".to_string()).unwrap();
        let meta = ObjectMeta::read_from_file(&object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
        assert!(meta.slug.is_some(), "a note should have an auto-generated slug");
        let slug = meta.slug.unwrap();
        assert!(slug.contains("my-test-page"), "slug: {slug}");
        let _ = object_delete(&ctx, &uuid);
    }

    #[test]
    fn test_object_meta_slug_roundtrip() {
        let tmp = tempfile::TempDir::new().unwrap();
        let meta_path = tmp.path().join("meta.ttl");
        let now = chrono::Utc::now().to_rfc3339();
        let original = ObjectMeta {
            object_type: ObjectType::Note,
            title: "Round Trip".to_string(),
            created: now.clone(),
            modified: now,
            original_url: None,
            mime_type: None,
            slug: Some("round-trip".to_string()),
            virtual_path: Some("notes/rust".to_string()),
        };
        original.write_to_file(&meta_path, "f7e435db-9740-4a2a-8e57-b439c4f8bb18").unwrap();
        let loaded = ObjectMeta::read_from_file(&meta_path).unwrap();
        assert_eq!(loaded.slug.as_deref(), Some("round-trip"));
        assert_eq!(loaded.virtual_path.as_deref(), Some("notes/rust"));
    }

    #[test]
    fn test_object_meta_optional_slug_missing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let meta_path = tmp.path().join("meta.ttl");
        let now = chrono::Utc::now().to_rfc3339();
        let original = ObjectMeta {
            object_type: ObjectType::Note,
            title: "No Slug".to_string(),
            created: now.clone(),
            modified: now,
            original_url: None,
            mime_type: None,
            slug: None,
            virtual_path: None,
        };
        original.write_to_file(&meta_path, "f7e435db-9740-4a2a-8e57-b439c4f8bb18").unwrap();
        let loaded = ObjectMeta::read_from_file(&meta_path).unwrap();
        assert!(loaded.slug.is_none());
        assert!(loaded.virtual_path.is_none());
    }

    #[test]
    fn test_invalid_slug_ignored_on_parse() {
        let tmp = tempfile::TempDir::new().unwrap();
        let meta_path = tmp.path().join("meta.ttl");
        let mut meta = ObjectMeta::empty();
        meta.title = "Test".into();
        meta.slug = Some("valid-slug".into());
        let doc = meta
            .to_turtle("f7e435db-9740-4a2a-8e57-b439c4f8bb18")
            .replace(r#"cerbo:slug "valid-slug""#, r#"cerbo:slug "/invalid/slug/""#);
        fs::write(&meta_path, doc).unwrap();

        let loaded = ObjectMeta::read_from_file(&meta_path).unwrap();
        assert!(loaded.slug.is_none(), "invalid slug should be silently ignored");
    }

    // ── Trash ─────────────────────────────────────────────────────────────

    fn trash_entries(ctx: &CerboContext) -> Vec<std::path::PathBuf> {
        let trash = trash_dir(ctx);
        if !trash.is_dir() {
            return Vec::new();
        }
        let mut entries: Vec<_> = fs::read_dir(&trash).unwrap().flatten().map(|e| e.path()).collect();
        entries.sort();
        entries
    }

    #[test]
    fn delete_moves_the_object_to_trash_intact() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, None, ObjectType::Note, "Doomed".into()).unwrap();

        let obj_dir = object_path(&ctx, &uuid);
        let page_before = fs::read(obj_dir.join("page.md")).unwrap();
        let meta_before = fs::read(obj_dir.join("meta.ttl")).unwrap();
        fs::write(obj_dir.join("extra.bin"), [0u8, 137, 255]).unwrap();

        object_delete(&ctx, &uuid).unwrap();

        assert!(!obj_dir.exists(), "the live object directory must be gone");
        let entries = trash_entries(&ctx);
        assert_eq!(entries.len(), 1);

        let entry = &entries[0];
        let name = entry.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.contains(&uuid), "trash entry must name its object: {name}");
        assert!(name.starts_with("20"), "trash entry must be timestamped: {name}");

        assert_eq!(fs::read(entry.join("page.md")).unwrap(), page_before);
        assert_eq!(fs::read(entry.join("meta.ttl")).unwrap(), meta_before);
        assert_eq!(fs::read(entry.join("extra.bin")).unwrap(), [0u8, 137, 255]);
    }

    #[test]
    fn deleting_the_same_uuid_twice_keeps_both_entries() {
        let (_tmp, ctx) = create_test_context();
        let uuid = "77777777-7777-7777-7777-777777777777".to_string();

        object_create(&ctx, Some(uuid.clone()), ObjectType::Note, "First".into()).unwrap();
        object_write(&ctx, &uuid, "# First\n").unwrap();
        object_delete(&ctx, &uuid).unwrap();

        object_create(&ctx, Some(uuid.clone()), ObjectType::Note, "Second".into()).unwrap();
        object_write(&ctx, &uuid, "# Second\n").unwrap();
        object_delete(&ctx, &uuid).unwrap();

        let entries = trash_entries(&ctx);
        assert_eq!(entries.len(), 2, "each deletion needs its own entry: {entries:?}");

        let mut contents: Vec<String> = entries
            .iter()
            .map(|e| fs::read_to_string(e.join("page.md")).unwrap())
            .collect();
        contents.sort();
        assert_eq!(contents, ["# First\n", "# Second\n"]);
    }

    #[test]
    fn a_trashed_object_disappears_from_listings_and_does_not_resolve() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, None, ObjectType::Note, "Gone".into()).unwrap();
        object_delete(&ctx, &uuid).unwrap();

        let listed = crate::page::page_list(&ctx).unwrap();
        assert!(listed.is_empty(), "trashed object still listed: {listed:?}");
        assert!(object_read(&ctx, &uuid).is_err(), "a trashed object must not resolve");
    }

    #[test]
    fn attachment_list_reads_the_pages_links() {
        let (tmp, ctx) = create_test_context();
        let file = tmp.path().join("photo.png");
        fs::write(&file, b"png").unwrap();
        let attachment = attachment_add(&ctx, "", &file).unwrap();
        let old_form = attachment_add(&ctx, "", &file).unwrap();
        let note = object_create(&ctx, None, ObjectType::Note, "Note".into()).unwrap();
        let page = object_create(&ctx, None, ObjectType::Note, "Page".into()).unwrap();
        let missing = "deadbeef-0000-4000-8000-000000000137";
        object_write(
            &ctx,
            &page,
            &format!(
                "![a](cerbo:///{attachment}) [n](cerbo:///{note}) \
                 cerbo:///{attachment} cerbo:///{missing} cerbo://objects/{old_form}"
            ),
        )
        .unwrap();

        assert_eq!(attachment_list(&ctx, &page).unwrap(), vec![attachment.clone()]);
        assert!(attachment_list(&ctx, &note).unwrap().is_empty());
        assert!(!object_path(&ctx, missing).exists());
    }

    #[test]
    fn attachment_infos_carry_title_and_mime_type() {
        let (tmp, ctx) = create_test_context();
        let file = tmp.path().join("photo.png");
        fs::write(&file, b"png").unwrap();
        let attachment = attachment_add(&ctx, "", &file).unwrap();
        let page = object_create(&ctx, None, ObjectType::Note, "Page".into()).unwrap();
        object_write(&ctx, &page, &format!("![a](cerbo:///{attachment})")).unwrap();

        assert_eq!(
            attachment_infos(&ctx, &page).unwrap(),
            vec![AttachmentInfo {
                uuid: attachment.clone(),
                title: "photo.png".into(),
                mime_type: Some("image/png".into()),
                not_downloaded: false,
            }]
        );
        assert_eq!(
            attachment_file_path(&ctx, &attachment).unwrap(),
            object_path(&ctx, &attachment).join("photo.png")
        );
    }

    #[test]
    fn attachment_file_path_follows_the_stored_name() {
        let (_tmp, ctx) = create_test_context();
        let attachment = attachment_add_bytes(&ctx, "page.md", b"text").unwrap();
        let path = attachment_file_path(&ctx, &attachment).unwrap();
        assert_eq!(path, object_path(&ctx, &attachment).join("attachment-page.md"));
        assert!(path.is_file());
    }

    /// The attachments panel once passed the open page's UUID here.
    #[test]
    fn attachment_delete_and_open_refuse_a_page() {
        let (_tmp, ctx) = create_test_context();
        let page = object_create(&ctx, None, ObjectType::Note, "Page".into()).unwrap();

        assert_eq!(attachment_delete(&ctx, &page), Err(format!("Not an attachment: {page}")));
        assert_eq!(attachment_file_path(&ctx, &page), Err(format!("Not an attachment: {page}")));
        assert!(object_path(&ctx, &page).is_dir(), "the page must still be there");

        let missing = "deadbeef-0000-4000-8000-000000000137";
        assert_eq!(attachment_delete(&ctx, missing), Err(format!("Object not found: {missing}")));
    }

    #[test]
    fn attachment_delete_moves_the_attachment_to_the_trash() {
        let (_tmp, ctx) = create_test_context();
        let attachment = attachment_add_bytes(&ctx, "note.txt", b"text").unwrap();
        let page = object_create(&ctx, None, ObjectType::Note, "Page".into()).unwrap();
        let text = format!("[note.txt](cerbo:///{attachment})");
        object_write(&ctx, &page, &text).unwrap();

        attachment_delete(&ctx, &attachment).unwrap();

        assert!(!object_path(&ctx, &attachment).exists());
        assert!(attachment_list(&ctx, &page).unwrap().is_empty());
        assert_eq!(fs::read_to_string(object_path(&ctx, &page).join("page.md")).unwrap(), text);
    }

    /// Names of the entries directly under `objects/`.
    fn object_dir_names(ctx: &CerboContext) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(objects_dir(ctx))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn attachment_add_bytes_creates_an_attachment_object() {
        let (_tmp, ctx) = create_test_context();

        let uuid = attachment_add_bytes(&ctx, "photo.png", b"\x89PNG137").unwrap();

        let dir = object_path(&ctx, &uuid);
        assert_eq!(fs::read(dir.join("photo.png")).unwrap(), b"\x89PNG137");
        let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl")).unwrap();
        assert_eq!(meta.object_type, ObjectType::Attachment);
        assert_eq!(meta.title, "photo.png");
        assert_eq!(meta.mime_type.as_deref(), Some("image/png"));
        assert!(!dir.join("page.md").exists(), "attachments have no page.md");
        assert_eq!(object_dir_names(&ctx), vec![uuid], "no staging directory left behind");
    }

    #[test]
    fn an_attachment_is_added_from_a_file_into_a_folder() {
        let (_dir, ctx) = create_test_context();
        let source = ctx.config_dir.join("source 137.png");
        fs::write(&source, [137u8, 80, 78, 71]).unwrap();
        let uuid = attachment_add_file_in(&ctx, &source, "Berlin map.png", Some("trips/berlin/".into())).unwrap();
        let meta = require_attachment(&ctx, &uuid).unwrap();
        assert_eq!((meta.title.as_str(), meta.virtual_path.as_deref()), ("Berlin map.png", Some("trips/berlin")));
        assert_eq!(meta.mime_type.as_deref(), Some("image/png"));
        assert_eq!(fs::read(attachment_file_path(&ctx, &uuid).unwrap()).unwrap(), [137u8, 80, 78, 71]);
        assert!(source.exists(), "the source is kept");

        let bytes = attachment_add_bytes_in(&ctx, "a/b/notes.txt", None, b"137").unwrap();
        assert_eq!(require_attachment(&ctx, &bytes).unwrap().title, "notes.txt");
        assert!(attachment_add_bytes_in(&ctx, "x.png", Some("../up".into()), b"1").is_err());
        assert!(attachment_add_file_in(&ctx, &ctx.config_dir.join("gone.png"), "gone.png", None).is_err());
    }

    #[test]
    fn attachment_add_bytes_detects_mime_types() {
        let (_tmp, ctx) = create_test_context();
        for (name, mime) in [
            ("Screenshot.PNG", "image/png"),
            ("clip.html", "text/html"),
            ("selection.txt", "text/plain"),
            ("report.pdf", "application/pdf"),
            ("blob", "application/octet-stream"),
        ] {
            let uuid = attachment_add_bytes(&ctx, name, b"137").unwrap();
            let meta = ObjectMeta::read_from_file(&object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
            assert_eq!(meta.mime_type.as_deref(), Some(mime), "{name}");
        }
    }

    /// Only the last path component is used: a name cannot escape the object.
    #[test]
    fn attachment_add_bytes_keeps_only_the_file_name() {
        let (tmp, ctx) = create_test_context();

        let uuid = attachment_add_bytes(&ctx, "../../escape.txt", b"137").unwrap();

        assert!(object_path(&ctx, &uuid).join("escape.txt").exists());
        assert!(!tmp.path().join("escape.txt").exists());
        assert!(!tmp.path().parent().unwrap().join("escape.txt").exists());
    }

    #[test]
    fn attachment_add_bytes_refuses_empty_names() {
        let (_tmp, ctx) = create_test_context();
        for name in ["", "..", "/", "  "] {
            assert!(attachment_add_bytes(&ctx, name, b"137").is_err(), "{name:?} accepted");
        }
        assert!(object_dir_names(&ctx).is_empty(), "a refused name left an object");
    }

    /// An attachment named like the object's own files must not replace them.
    #[test]
    fn an_attachment_named_meta_ttl_keeps_the_objects_metadata() {
        let (_tmp, ctx) = create_test_context();

        let uuid = attachment_add_bytes(&ctx, "meta.ttl", b"137").unwrap();

        let dir = object_path(&ctx, &uuid);
        assert_eq!(fs::read(dir.join("attachment-meta.ttl")).unwrap(), b"137");
        let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl")).unwrap();
        assert_eq!(meta.object_type, ObjectType::Attachment);
        assert_eq!(meta.title, "meta.ttl");
    }

    /// A copy that fails part-way must leave no object, not even a directory.
    #[test]
    fn a_failed_attachment_copy_leaves_no_partial_object() {
        let (tmp, ctx) = create_test_context();

        let err = attachment_add(&ctx, "", &tmp.path().join("missing.pdf")).unwrap_err();

        assert!(err.contains("missing.pdf"), "error does not name the file: {err}");
        assert!(object_dir_names(&ctx).is_empty(), "partial object left: {:?}", object_dir_names(&ctx));
    }

    /// An unwritable vault fails the upload before anything appears in it.
    #[test]
    #[cfg(unix)]
    fn attachment_add_bytes_into_a_read_only_vault_leaves_nothing() {
        use std::os::unix::fs::PermissionsExt;

        let (_tmp, ctx) = create_test_context();
        let objects = objects_dir(&ctx);
        fs::set_permissions(&objects, fs::Permissions::from_mode(0o555)).unwrap();
        // Root ignores permissions; the check means nothing there.
        if tempfile::tempdir_in(&objects).is_ok() {
            fs::set_permissions(&objects, fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }

        let result = attachment_add_bytes(&ctx, "photo.png", b"137");
        fs::set_permissions(&objects, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(result.is_err());
        assert!(object_dir_names(&ctx).is_empty());
    }

    #[test]
    fn attachment_add_copies_and_keeps_the_source() {
        let (tmp, ctx) = create_test_context();
        let file = tmp.path().join("report.pdf");
        fs::write(&file, b"%PDF-137").unwrap();

        let uuid = attachment_add(&ctx, "", &file).unwrap();

        assert_eq!(fs::read(object_path(&ctx, &uuid).join("report.pdf")).unwrap(), b"%PDF-137");
        assert_eq!(fs::read(&file).unwrap(), b"%PDF-137", "the source must stay untouched");
        let meta = ObjectMeta::read_from_file(&object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
        assert_eq!(meta.mime_type.as_deref(), Some("application/pdf"));
    }

    /// A live page that still links to a trashed object must not bring it back.
    #[test]
    fn saving_a_link_to_a_trashed_object_does_not_resurrect_it() {
        let (_tmp, ctx) = create_test_context();
        let target = object_create(&ctx, None, ObjectType::Note, "Target".into()).unwrap();
        let source = object_create(&ctx, None, ObjectType::Note, "Source".into()).unwrap();
        object_delete(&ctx, &target).unwrap();

        object_write(&ctx, &source, &format!("cerbo:///{target}"))
            .expect("a broken link must not fail the save");

        assert_eq!(broken_links(&ctx, &format!("cerbo:///{target}")), vec![target.clone()]);
        assert!(
            !object_path(&ctx, &target).exists(),
            "the trashed object was recreated under vault/"
        );
    }

    /// The metadata stamp runs *after* `page.md` has been written, so a failure
    /// here is exactly the "content written, metadata not" case. It must be
    /// reported, never swallowed.
    #[test]
    #[cfg(unix)]
    fn a_failing_metadata_update_is_reported_not_swallowed() {
        use std::os::unix::fs::PermissionsExt;

        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, None, ObjectType::Note, "Locked".into()).unwrap();
        let obj_dir = object_path(&ctx, &uuid);
        let meta_path = obj_dir.join("meta.ttl");

        fs::set_permissions(&obj_dir, fs::Permissions::from_mode(0o500)).unwrap();
        let result = update_modified_date(&meta_path, &uuid);
        fs::set_permissions(&obj_dir, fs::Permissions::from_mode(0o700)).unwrap();

        if result.is_ok() {
            // Running as root defeats the mode bits.
            return;
        }
        let message = result.unwrap_err();
        assert!(
            message.contains("meta.ttl"),
            "the error must say which part failed: {message}"
        );
    }

    /// And an unwritable object fails the whole save rather than half-succeeding.
    #[test]
    #[cfg(unix)]
    fn an_unwritable_object_fails_the_save() {
        use std::os::unix::fs::PermissionsExt;

        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, None, ObjectType::Note, "Locked".into()).unwrap();
        let obj_dir = object_path(&ctx, &uuid);
        let before = fs::read(obj_dir.join("page.md")).unwrap();

        fs::set_permissions(&obj_dir, fs::Permissions::from_mode(0o500)).unwrap();
        let result = object_write(&ctx, &uuid, "# Locked\n\nnew body\n");
        fs::set_permissions(&obj_dir, fs::Permissions::from_mode(0o700)).unwrap();

        if result.is_ok() {
            return;
        }
        let message = result.unwrap_err();
        assert!(message.contains("page.md"), "the error must name the failed part: {message}");
        assert_eq!(fs::read(obj_dir.join("page.md")).unwrap(), before, "content must survive");
    }

    // ── Turtle correctness ────────────────────────────────────────────────

    fn roundtrip(meta: &ObjectMeta) -> ObjectMeta {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("meta.ttl");
        meta.write_to_file(&path, "f7e435db-9740-4a2a-8e57-b439c4f8bb18").unwrap();
        ObjectMeta::read_from_file(&path).unwrap()
    }

    #[test]
    fn subject_is_the_objects_own_iri() {
        let doc = ObjectMeta::empty().to_turtle("f7e435db-9740-4a2a-8e57-b439c4f8bb18");
        assert!(
            doc.contains("<cerbo:///f7e435db-9740-4a2a-8e57-b439c4f8bb18>"),
            "subject must be the object's own IRI:\n{doc}"
        );
        assert!(!doc.contains("<uuid>"), "placeholder subject left in output:\n{doc}");
    }

    /// A title that reads like a type assertion must stay a title — the defect
    /// that used to brick a page permanently.
    #[test]
    fn title_that_looks_like_a_type_assertion_round_trips() {
        let (_tmp, ctx) = create_test_context();
        let title = "RDF :type :Source notes".to_string();
        let uuid = object_create(&ctx, None, ObjectType::Note, title.clone()).unwrap();

        let meta = ObjectMeta::read_from_file(&object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
        assert_eq!(meta.object_type, ObjectType::Note, "title injected a type");
        assert_eq!(meta.title, title);

        // …and the page stays usable.
        object_write(&ctx, &uuid, "# still writable\n").unwrap();
        object_delete(&ctx, &uuid).unwrap();
    }

    #[test]
    fn titles_with_awkward_characters_round_trip() {
        for title in [
            r#"He said "hi""#,
            "first line\nsecond line",
            r"C:\temp — заметки 🎉",
        ] {
            let mut meta = ObjectMeta::empty();
            meta.title = title.to_string();
            assert_eq!(roundtrip(&meta).title, title, "lost characters in {title:?}");
        }
    }

    #[test]
    fn rewriting_unchanged_metadata_is_byte_stable() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("meta.ttl");

        let mut meta = ObjectMeta::empty();
        meta.title = r#"Quotes "and" a — dash"#.into();
        meta.created = "2024-01-01T00:00:00Z".into();
        meta.modified = "2024-01-02T00:00:00Z".into();
        meta.slug = Some("quotes-and-a-dash".into());
        meta.virtual_path = Some("notes/rust".into());
        meta.write_to_file(&path, "f7e435db-9740-4a2a-8e57-b439c4f8bb18").unwrap();

        let first = fs::read(&path).unwrap();
        let reread = ObjectMeta::read_from_file(&path).unwrap();
        reread.write_to_file(&path, "f7e435db-9740-4a2a-8e57-b439c4f8bb18").unwrap();

        assert_eq!(first, fs::read(&path).unwrap(), "unchanged rewrite must be byte-identical");
    }

    // ── Standard vocabulary ───────────────────────────────────────────────

    const UUID_137: &str = "aaaaaaaa-0000-0000-0000-000000000137";

    /// The `rdf:type` objects and the triples of `meta.ttl` as parsed.
    fn parsed_meta(content: &str) -> (Vec<String>, Vec<oxrdf::Triple>) {
        let triples = crate::rdf::parse(content).expect("meta.ttl must be valid Turtle");
        let types = triples
            .iter()
            .filter(|t| t.predicate == crate::rdf::rdf_type())
            .map(|t| match &t.object {
                oxrdf::Term::NamedNode(n) => n.as_str().to_string(),
                other => panic!("rdf:type must be an IRI, got {other:?}"),
            })
            .collect();
        (types, triples)
    }

    fn object_of(triples: &[oxrdf::Triple], predicate: &str) -> Option<oxrdf::Term> {
        triples
            .iter()
            .find(|t| t.predicate.as_str() == predicate)
            .map(|t| t.object.clone())
    }

    #[test]
    fn page_meta_uses_schema_org_classes_and_properties() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, None, ObjectType::Note, "Index".into()).unwrap();
        let content = fs::read_to_string(object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
        let (types, triples) = parsed_meta(&content);

        assert_eq!(types, ["https://schema.org/NoteDigitalDocument"], "{content}");
        assert!(
            types.iter().all(|t| !t.starts_with(crate::rdf::NS_CERBO)),
            "no cerbo:// class may be written:\n{content}"
        );
        assert_eq!(
            object_of(&triples, "https://schema.org/name"),
            Some(oxrdf::Term::from(oxrdf::Literal::new_simple_literal("Index")))
        );
        for date in ["dateCreated", "dateModified"] {
            match object_of(&triples, &format!("https://schema.org/{date}")) {
                Some(oxrdf::Term::Literal(l)) => {
                    assert_eq!(l.datatype(), crate::rdf::xsd("dateTime").as_ref(), "{date}")
                }
                other => panic!("{date} must be an xsd:dateTime literal, got {other:?}"),
            }
        }
        // The subject is the page, so `?s a schema:NoteDigitalDocument ; schema:name ?n`
        // finds it with standard tools.
        assert!(
            triples
                .iter()
                .all(|t| t.subject.to_string() == format!("<cerbo:///{uuid}>")),
            "{content}"
        );
    }

    #[test]
    fn a_legacy_web_page_reads_as_a_note() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("meta.ttl");
        fs::write(&path, format!("<cerbo:///{UUID_137}> a <https://schema.org/WebPage> .\n")).unwrap();
        assert_eq!(ObjectMeta::read_from_file(&path).unwrap().object_type, ObjectType::Note);
        for old in ["\"Source\"", "\"Product\""] {
            assert_eq!(serde_json::from_str::<ObjectType>(old).unwrap(), ObjectType::Note, "{old}");
        }
        assert_eq!(serde_json::to_string(&ObjectType::Note).unwrap(), "\"Note\"");
    }

    #[test]
    fn the_type_table_lists_every_type_with_its_label_and_diff_flag() {
        let table: Vec<(&str, &str, &str, bool)> = ObjectType::table()
            .iter()
            .map(|t| (t.object_type.as_str(), t.label, t.plural, t.diffable))
            .collect();
        assert_eq!(
            table,
            [
                ("Note", "Note", "Notes", true),
                ("Memory", "Agent memory", "Agent memories", true),
                ("Database", "Database", "Databases", true),
                ("Canvas", "Canvas", "Canvases", true),
                ("Ontology", "Ontology", "Ontologies", true),
                ("View", "View", "Views", true),
                ("Attachment", "Attachment", "Attachments", false),
            ]
        );
        let json = serde_json::to_value(ObjectType::Note.info()).unwrap();
        assert_eq!(json, serde_json::json!({ "type": "Note", "label": "Note", "plural": "Notes", "diffable": true }));
    }

    #[test]
    fn text_files_follow_the_table_order() {
        let files = ["meta.ttl", "tables/Tasks.csv", "schema.toml", "tables/Bugs.csv", "annotations.ttl", "tables/x/y.csv"];
        assert_eq!(
            ObjectType::Database.text_files(files),
            ["schema.toml", "tables/Bugs.csv", "tables/Tasks.csv"]
        );
        assert_eq!(ObjectType::Note.text_files(["meta.ttl", "page.md"]), ["page.md"]);
        assert_eq!(ObjectType::Ontology.text_files(["ontology.ttl", "meta.ttl"]), ["ontology.ttl"]);
        assert_eq!(ObjectType::View.text_files(["view.toml"]), ["view.toml"]);
        assert_eq!(ObjectType::Canvas.text_files(["meta.ttl", "canvas.json", "annotations.ttl"]), ["canvas.json"]);
        assert!(ObjectType::Attachment.text_files(["photo.png", "meta.ttl"]).is_empty());
        assert!(ObjectType::Note.text_files(["meta.ttl"]).is_empty());
    }

    #[test]
    fn attachment_meta_is_a_media_object_with_an_encoding_format() {
        let mut meta = ObjectMeta::empty();
        meta.object_type = ObjectType::Attachment;
        meta.title = "image.png".into();
        meta.mime_type = Some("image/png".into());
        let content = meta.to_turtle(UUID_137);
        let (types, triples) = parsed_meta(&content);

        assert_eq!(types, ["https://schema.org/MediaObject"]);
        assert_eq!(
            object_of(&triples, "https://schema.org/encodingFormat"),
            Some(oxrdf::Term::from(oxrdf::Literal::new_simple_literal("image/png")))
        );
        assert_eq!(roundtrip(&meta).mime_type.as_deref(), Some("image/png"));
    }

    #[test]
    fn ontology_meta_is_a_defined_term_set() {
        let mut meta = ObjectMeta::empty();
        meta.object_type = ObjectType::Ontology;
        let (types, _) = parsed_meta(&meta.to_turtle(UUID_137));
        assert_eq!(types, ["https://schema.org/DefinedTermSet"]);
        assert_eq!(roundtrip(&meta).object_type, ObjectType::Ontology);
    }

    #[test]
    fn a_url_literal_is_accepted_on_read() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("meta.ttl");
        fs::write(
            &path,
            format!(
                "<cerbo:///{UUID_137}> a <https://schema.org/WebPage> ;\n  <https://schema.org/url> \"https://example.org/137\" .\n"
            ),
        )
        .unwrap();
        let meta = ObjectMeta::read_from_file(&path).unwrap();
        assert_eq!(meta.object_type, ObjectType::Note);
        assert_eq!(meta.original_url.as_deref(), Some("https://example.org/137"));
    }

    #[test]
    fn ambiguous_object_class_is_refused_and_names_the_uuid_and_classes() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, Some(UUID_137.into()), ObjectType::Note, "Both".into())
            .unwrap();
        let path = object_path(&ctx, &uuid).join("meta.ttl");
        let mut content = fs::read_to_string(&path).unwrap();
        content.push_str(&format!(
            "<cerbo:///{uuid}> a <https://schema.org/Dataset> .\n"
        ));
        fs::write(&path, &content).unwrap();
        let page_before = fs::read(object_path(&ctx, &uuid).join("page.md")).unwrap();

        let err = ObjectMeta::read_from_file(&path).unwrap_err().to_string();
        assert!(err.contains(&uuid), "error must name the UUID: {err}");
        assert!(err.contains("https://schema.org/NoteDigitalDocument"), "{err}");
        assert!(err.contains("https://schema.org/Dataset"), "{err}");

        // Neither class wins: the object is not written.
        let write = object_write(&ctx, &uuid, "# changed\n").unwrap_err();
        assert!(write.contains(&uuid), "{write}");
        assert_eq!(fs::read(object_path(&ctx, &uuid).join("page.md")).unwrap(), page_before);
        assert_eq!(fs::read_to_string(&path).unwrap(), content, "meta.ttl must be untouched");
    }

    #[test]
    fn extra_unrelated_class_keeps_a_note_a_note() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, Some(UUID_137.into()), ObjectType::Note, "Soup".into())
            .unwrap();
        let path = object_path(&ctx, &uuid).join("meta.ttl");
        let mut content = fs::read_to_string(&path).unwrap();
        content.push_str(&format!("<cerbo:///{uuid}> a <https://schema.org/Recipe> .\n"));
        fs::write(&path, content).unwrap();

        let meta = ObjectMeta::read_from_file(&path).unwrap();
        assert_eq!(meta.object_type, ObjectType::Note);
        assert_eq!(meta.title, "Soup");
        object_write(&ctx, &uuid, "# Soup\n\nstill a note\n").unwrap();
    }

    #[test]
    fn saving_keeps_the_triples_cerbo_does_not_model() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, Some(UUID_137.into()), ObjectType::Note, "Soup".into())
            .unwrap();
        let path = object_path(&ctx, &uuid).join("meta.ttl");
        let mut content = fs::read_to_string(&path).unwrap();
        content.push_str(&format!(
            "<cerbo:///{uuid}> a <https://schema.org/Recipe> ;\n  <https://example.org/rating> \"137\" .\n\
             <https://example.org/137> <https://schema.org/name> \"Linked\" .\n"
        ));
        fs::write(&path, content).unwrap();

        object_write(&ctx, &uuid, "# Soup\n\nedited\n").unwrap();
        crate::page::page_update_title(&ctx, uuid.clone(), "Stew".into()).unwrap();

        let (types, triples) = parsed_meta(&fs::read_to_string(&path).unwrap());
        assert!(types.contains(&"https://schema.org/Recipe".to_string()), "{types:?}");
        assert!(types.contains(&"https://schema.org/NoteDigitalDocument".to_string()));
        assert!(
            triples.iter().any(|t| t.predicate.as_str() == "https://example.org/rating"),
            "unmodelled triple lost: {triples:?}"
        );
        assert!(
            triples.iter().any(|t| t.object == oxrdf::Literal::new_simple_literal("Linked").into()),
            "triple about another resource lost: {triples:?}"
        );
        let meta = ObjectMeta::read_from_file(&path).unwrap();
        assert_eq!(meta.title, "Stew");

        // Carrying them over is still byte-stable.
        let first = fs::read(&path).unwrap();
        meta.write_to_file(&path, &uuid).unwrap();
        assert_eq!(first, fs::read(&path).unwrap());
    }

    #[test]
    fn a_class_given_to_another_resource_is_not_the_objects_class() {
        let (_tmp, ctx) = create_test_context();
        let uuid = object_create(&ctx, Some(UUID_137.into()), ObjectType::Note, "Links".into())
            .unwrap();
        let path = object_path(&ctx, &uuid).join("meta.ttl");
        let mut content = fs::read_to_string(&path).unwrap();
        content.push_str(
            "<https://example.org/137> a <https://schema.org/WebPage> ;\n  <https://schema.org/name> \"Elsewhere\" .\n",
        );
        fs::write(&path, content).unwrap();

        let meta = ObjectMeta::read_from_file(&path).unwrap();
        assert_eq!(meta.object_type, ObjectType::Note);
        assert_eq!(meta.title, "Links");
        object_write(&ctx, &uuid, "# Links\n").unwrap();
    }

    /// Legacy (pre-Turtle) `meta.ttl` is no longer read: it is an error that
    /// names the object, and reading it leaves the file as it is.
    #[test]
    fn a_pre_turtle_meta_is_an_error_naming_the_uuid() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join(UUID_137);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("meta.ttl");
        fs::write(
            &path,
            concat!(
                "@prefix : <cerbo://ontology/> .\n",
                "<cerbo://objects/placeholder>\n",
                "    :type :Source ;\n",
                "    :title \"Both\" .\n",
                "    cerbo:slug \"both\" .\n",
            ),
        )
        .unwrap();
        let before = fs::read(&path).unwrap();

        let err = ObjectMeta::read_from_file(&path).unwrap_err().to_string();
        assert!(err.contains(UUID_137), "{err}");
        assert!(err.contains("not valid Turtle"), "{err}");
        assert_eq!(before, fs::read(&path).unwrap(), "reading must not rewrite the file");
    }


    // ── object_list, object_move, object_rename, object_create_typed ──────

    /// A vault with a `cerbo.toml`, so views and the default view work.
    fn test_vault() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("v");
        crate::layout::make_test_vault(&dir);
        let ctx = CerboContext { config_dir: dir.clone(), cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    fn no_queries(_: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    fn entry<'a>(list: &'a [ObjectEntry], uuid: &str) -> &'a ObjectEntry {
        list.iter().find(|o| o.uuid == uuid).unwrap()
    }

    #[test]
    fn object_list_lists_every_type_and_skips_leftovers() {
        let (_tmp, ctx) = test_vault();
        let page = object_create_with_metadata(&ctx, None, ObjectType::Note, "Note".into(), None, Some("notes".into())).unwrap();
        let onto = object_create(&ctx, None, ObjectType::Ontology, "Vocab".into()).unwrap();
        let db = object_create(&ctx, None, ObjectType::Database, "Library".into()).unwrap();
        let file = attachment_add_bytes(&ctx, "map.png", b"png").unwrap();
        fs::create_dir_all(objects_dir(&ctx).join(format!("{}leftover", crate::fsio::TEMP_PREFIX))).unwrap();
        fs::create_dir_all(objects_dir(&ctx).join("empty-dir")).unwrap();

        let list = object_list(&ctx).unwrap();

        assert_eq!(list.len(), 4, "{list:?}");
        let p = entry(&list, &page);
        assert_eq!((p.object_type, p.virtual_path.as_deref(), p.has_page), (ObjectType::Note, Some("notes"), true));
        assert!(entry(&list, &onto).has_page, "an ontology keeps its text in page.md");
        assert_eq!((entry(&list, &db).object_type, entry(&list, &db).has_page), (ObjectType::Database, false));
        let f = entry(&list, &file);
        assert_eq!((f.object_type, f.file.as_deref(), f.has_page), (ObjectType::Attachment, Some("map.png"), false));
        assert!(list.windows(2).all(|w| w[0].title <= w[1].title), "sorted by title");
    }

    #[test]
    fn tree_objects_leave_out_views() {
        let (_tmp, ctx) = test_vault();
        let page = crate::page::page_create(&ctx, "Note".into()).unwrap();
        let view = crate::view::view_create(&ctx, "Reading", &[], &no_queries).unwrap();

        let uuids: Vec<String> = tree_objects(&ctx).unwrap().into_iter().map(|o| o.uuid).collect();

        assert!(uuids.contains(&page));
        assert!(!uuids.contains(&view));
    }

    #[test]
    fn object_move_changes_only_the_virtual_path() {
        let (_tmp, ctx) = test_vault();
        let onto = object_create(&ctx, None, ObjectType::Ontology, "Vocab".into()).unwrap();
        let page_md = fs::read_to_string(object_path(&ctx, &onto).join("page.md")).unwrap();

        object_move(&ctx, &onto, Some("meta".into())).unwrap();

        let meta = ObjectMeta::read_from_file(&object_path(&ctx, &onto).join("meta.ttl")).unwrap();
        assert_eq!((meta.virtual_path.as_deref(), meta.title.as_str()), (Some("meta"), "Vocab"));
        assert_eq!(fs::read_to_string(object_path(&ctx, &onto).join("page.md")).unwrap(), page_md);
        object_move(&ctx, &onto, None).unwrap();
        assert_eq!(entry(&object_list(&ctx).unwrap(), &onto).virtual_path, None);
    }

    #[test]
    fn object_move_refuses_a_view() {
        let (_tmp, ctx) = test_vault();
        let view = crate::view::view_create(&ctx, "Reading", &[], &no_queries).unwrap();
        assert!(object_move(&ctx, &view, Some("x".into())).unwrap_err().contains("view"));
        assert!(object_move(&ctx, "00000000-0000-4000-8000-000000000137", None).unwrap_err().contains("not found"));
    }

    #[test]
    fn renaming_an_attachment_keeps_its_file() {
        let (_tmp, ctx) = test_vault();
        let file = attachment_add_bytes(&ctx, "map.png", b"png").unwrap();

        object_rename(&ctx, &file, "Berlin map").unwrap();

        let meta = ObjectMeta::read_from_file(&object_path(&ctx, &file).join("meta.ttl")).unwrap();
        assert_eq!(meta.title, "Berlin map");
        let path = attachment_file_path(&ctx, &file).unwrap();
        assert_eq!(path, object_path(&ctx, &file).join("map.png"));
        assert_eq!(fs::read(path).unwrap(), b"png");
        assert_eq!(entry(&object_list(&ctx).unwrap(), &file).file.as_deref(), Some("map.png"));
    }

    #[test]
    fn renaming_a_page_also_changes_its_heading() {
        let (_tmp, ctx) = test_vault();
        let page = crate::page::page_create(&ctx, "Old".into()).unwrap();

        object_rename(&ctx, &page, "  New  ").unwrap();

        assert_eq!(fs::read_to_string(object_path(&ctx, &page).join("page.md")).unwrap(), "# New\n");
        assert!(object_rename(&ctx, &page, " ").unwrap_err().contains("empty"));
    }

    #[test]
    fn renaming_a_view_keeps_its_tree() {
        let (_tmp, ctx) = test_vault();
        let page = crate::page::page_create(&ctx, "Note".into()).unwrap();
        let nodes = vec![crate::view::ViewNode::Object { uuid: page.clone() }];
        let view = crate::view::view_create(&ctx, "Untitled view", &nodes, &no_queries).unwrap();

        object_rename(&ctx, &view, "Reading").unwrap();

        assert_eq!(crate::view::view_nodes(&ctx, &view).unwrap(), nodes);
        let titles: Vec<String> = crate::view::view_list(&ctx).unwrap().into_iter().map(|v| v.title).collect();
        assert!(titles.contains(&"Reading".to_string()), "{titles:?}");
    }

    #[test]
    fn object_create_typed_makes_pages_views_and_databases() {
        let (_tmp, ctx) = test_vault();

        let page = object_create_typed(&ctx, ObjectType::Note, "Untitled", Some("projects/2026".into()), &no_queries).unwrap();
        let view = object_create_typed(&ctx, ObjectType::View, "Untitled view", Some("ignored".into()), &no_queries).unwrap();

        let list = object_list(&ctx).unwrap();
        assert_eq!(entry(&list, &page).virtual_path.as_deref(), Some("projects/2026"));
        assert!(entry(&list, &page).has_page);
        assert_eq!(entry(&list, &view).object_type, ObjectType::View);
        assert!(crate::view::view_nodes(&ctx, &view).unwrap().is_empty());
        let db = object_create_typed(&ctx, ObjectType::Database, "Untitled database", Some("data".into()), &no_queries).unwrap();
        assert_eq!(entry(&object_list(&ctx).unwrap(), &db).virtual_path.as_deref(), Some("data"));
        let canvas = object_create_typed(&ctx, ObjectType::Canvas, "Untitled canvas", Some("boards".into()), &no_queries).unwrap();
        let c = entry(&object_list(&ctx).unwrap(), &canvas).clone();
        assert_eq!((c.object_type, c.virtual_path.as_deref(), c.has_page), (ObjectType::Canvas, Some("boards"), false));
        assert!(object_create_typed(&ctx, ObjectType::Attachment, "x", None, &no_queries).unwrap_err().contains("Attachment"));
        assert!(object_create_typed(&ctx, ObjectType::Note, "x", Some("/bad".into()), &no_queries).is_err());
        assert!(object_create_typed(&ctx, ObjectType::Note, "  ", None, &no_queries).is_err());
    }

    #[test]
    fn an_attachment_takes_its_pages_folder() {
        let (_tmp, ctx) = test_vault();
        let in_folder = object_create_with_metadata(&ctx, None, ObjectType::Note, "Trip".into(), None, Some("trips/berlin".into())).unwrap();
        let at_root = crate::page::page_create(&ctx, "Root".into()).unwrap();
        let src = _tmp.path().join("map.png");
        fs::write(&src, b"png").unwrap();

        let a = attachment_add(&ctx, &in_folder, &src).unwrap();
        let b = attachment_add(&ctx, &at_root, &src).unwrap();
        let c = attachment_add_bytes_to_page(&ctx, Some(&in_folder), "pasted.png", b"png").unwrap();
        let d = attachment_add_bytes_to_page(&ctx, None, "loose.png", b"png").unwrap();

        let list = object_list(&ctx).unwrap();
        assert_eq!(entry(&list, &a).virtual_path.as_deref(), Some("trips/berlin"));
        assert_eq!(entry(&list, &b).virtual_path, None);
        assert_eq!(entry(&list, &c).virtual_path.as_deref(), Some("trips/berlin"));
        assert_eq!(entry(&list, &d).virtual_path, None);

        crate::page::page_update_virtual_path(&ctx, in_folder, Some("archive".into())).unwrap();
        assert_eq!(entry(&object_list(&ctx).unwrap(), &a).virtual_path.as_deref(), Some("trips/berlin"), "the page moves alone");
    }
}

