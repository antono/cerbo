//! Objects to test with, the same as in the e2e suite of `cerbo-desktop`
//! (`e2e/fixtures/`). They are written as files, so that they can also hold
//! what Cerbo itself would not write.

use std::io::Write;
use std::path::Path;

use crate::TestVault;

/// A picture of one pixel.
pub const PNG: &[u8] = include_bytes!("../fixtures/dot.png");
/// The size of [`TestVault::large_page`], all ASCII.
pub const LARGE_PAGE_BYTES: usize = 137 * 1024;

const PREFIXES: &str = "@prefix schema: <https://schema.org/> .\n\
                        @prefix cerbo: <cerbo://system/ontology/> .\n";

/// A picture, a PDF with two pages, and a page with links to both.
pub struct Attachments {
    pub image: &'static str,
    pub pdf: &'static str,
    /// "Files"
    pub page: &'static str,
}

/// "Library": the tables `books` (with a reference to `authors`, a number and
/// a page) and `authors`.
pub struct Library {
    pub database: &'static str,
    /// "Reading", with a link to the database.
    pub page: &'static str,
}

/// "Hardware": a table with every type of column, and the vocabulary its
/// columns and pages use.
pub struct Hardware {
    pub ontology: &'static str,
    pub database: &'static str,
    /// "Builds", with a link to the database.
    pub page: &'static str,
    /// "RTX 4090", a `hw:GPU`.
    pub gpu: &'static str,
    /// "Ryzen 9", a `hw:CPU`.
    pub cpu: &'static str,
}

/// "Board": a red group around a text and the note "Dashin" with an edge
/// between them, and a card of an object the vault does not have, with an edge
/// to the group.
pub struct Board {
    pub canvas: &'static str,
    pub dashin: &'static str,
    /// "Ann", a note that is not on the board.
    pub ann: &'static str,
    pub missing: &'static str,
}

/// The ids of the cards and edges in the file of [`Board`].
impl Board {
    pub const GROUP: &str = "g1";
    pub const TEXT: &str = "t1";
    pub const DASHIN: &str = "f1";
    pub const MISSING: &str = "f2";
    pub const EDGE: &str = "e1";
    pub const GROUP_EDGE: &str = "e2";
}

/// "Kitchen", a vocabulary of the vault's own with the prefix `my`; "Pets", an
/// imported one with the prefix `pet`, still stored as a page; and "Pie", a
/// page about a `my:Soup` with links to both.
pub struct Ontologies {
    pub kitchen: &'static str,
    pub pets: &'static str,
    pub pie: &'static str,
}

/// One object of several types: the ontology "Vocab" at the root, "map.png"
/// and the note "Trip" in `img`, the memory "Trip rule" in `Agent memory`.
pub struct Mixed {
    pub ontology: &'static str,
    pub image: &'static str,
    pub trip: &'static str,
    pub memory: &'static str,
}

impl TestVault {
    /// Write an object as another program would. `meta` is what follows its
    /// address in `meta.ttl`, without the last full stop.
    pub fn write_object(&self, uuid: &str, meta: &str, files: &[(&str, &[u8])]) {
        self.write_object_with(uuid, "", meta, files);
    }

    fn write_object_with(&self, uuid: &str, prefix: &str, meta: &str, files: &[(&str, &[u8])]) {
        let folder = self.object(uuid);
        let meta = format!("{PREFIXES}{prefix}<cerbo:///{uuid}> {meta} .\n");
        for (name, content) in files.iter().chain([&("meta.ttl", meta.as_bytes())]) {
            let file = folder.join(name);
            std::fs::create_dir_all(file.parent().expect("it is in a folder")).expect("a folder");
            std::fs::write(file, content).expect("a written file");
        }
    }

    fn write_note(&self, uuid: &str, title: &str, text: &str) {
        let slug = title.to_lowercase().replace(' ', "-");
        let meta = format!(
            "a schema:NoteDigitalDocument ;\n\tschema:name \"{title}\" ;\n\tcerbo:slug \"{slug}\""
        );
        self.write_object(uuid, &meta, &[("page.md", text.as_bytes())]);
    }

    fn write_attachment(&self, uuid: &str, name: &str, format: &str, content: &[u8]) {
        let meta = format!(
            "a schema:MediaObject ;\n\tschema:name \"{name}\" ;\n\tschema:encodingFormat \"{format}\""
        );
        self.write_object(uuid, &meta, &[(name, content)]);
    }

    /// Declare the prefix of an ontology in `cerbo.toml`.
    fn write_prefix(&self, prefix: &str, namespace: &str, ontology: &str) {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(self.path().join("cerbo.toml"))
            .expect("the settings of the vault");
        write!(
            file,
            "\n[prefixes.{prefix}]\nnamespace = \"{namespace}\"\nontology = \"{ontology}\"\n"
        )
        .expect("written settings");
    }

    /// The layout of the sidebar as an earlier build stored it, in a file.
    pub fn leftover_tree(&self) {
        let file = self.path().join("tree.toml");
        std::fs::write(file, "pinned = [\"archive/2025\"]\n").expect("a new file");
    }

    /// Make an old-layout vault older still: from before 30 November 2026, with
    /// its prefixes in JSON, which the migration refuses.
    pub fn too_old(&self) {
        let file = self.path().join(".cerbo/ontology-map.json");
        std::fs::write(file, "{\"version\": 2, \"prefixes\": {}}\n").expect("a new file");
    }

    /// "Large Page": 137 KB with every kind of Markdown; returns its uuid.
    pub fn large_page(&self) -> &'static str {
        let uuid = "00000000-0000-4000-8000-000000137137";
        self.write_note(uuid, "Large Page", &large_page_text(LARGE_PAGE_BYTES));
        uuid
    }

    pub fn attachments(&self) -> Attachments {
        let made = Attachments {
            image: "a7000137-0000-4000-8000-000000000001",
            pdf: "a7000137-0000-4000-8000-000000000002",
            page: "a7000137-0000-4000-8000-000000000003",
        };
        self.write_attachment(made.image, "dot.png", "image/png", PNG);
        self.write_attachment(made.pdf, "paper.pdf", "application/pdf", &pdf(2));
        let text = format!(
            "# Files\n\n- [The dot](cerbo:///{})\n- [The paper](cerbo:///{})\n",
            made.image, made.pdf
        );
        self.write_note(made.page, "Files", &text);
        made
    }

    pub fn library(&self) -> Library {
        let made = Library {
            database: "db000137-0000-4000-8000-000000000137",
            page: "db000137-0000-4000-8000-000000000138",
        };
        let books = include_str!("../fixtures/library/books.csv");
        self.write_object(
            made.database,
            "a schema:Dataset ;\n\tschema:name \"Library\"",
            &[
                (
                    "schema.toml",
                    include_bytes!("../fixtures/library/schema.toml"),
                ),
                (
                    "tables/books.csv",
                    books.replace("{page}", made.page).as_bytes(),
                ),
                (
                    "tables/authors.csv",
                    include_bytes!("../fixtures/library/authors.csv"),
                ),
            ],
        );
        let text = format!(
            "# Reading\n\nMy books: [Library](cerbo:///{}).\n",
            made.database
        );
        self.write_note(made.page, "Reading", &text);
        made
    }

    pub fn hardware(&self) -> Hardware {
        let made = Hardware {
            ontology: "b7000137-0000-4000-8000-000000000001",
            database: "b7000137-0000-4000-8000-000000000002",
            page: "b7000137-0000-4000-8000-000000000003",
            gpu: "b7000137-0000-4000-8000-000000000004",
            cpu: "b7000137-0000-4000-8000-000000000005",
        };
        let namespace = format!("cerbo:///{}#", made.ontology);
        let terms = include_str!("../fixtures/hardware/ontology.ttl");
        self.write_object(
            made.ontology,
            "a schema:DefinedTermSet ;\n\tschema:name \"Hardware\" ;\n\tcerbo:vaultOwned \"true\"",
            &[(
                "ontology.ttl",
                terms.replace("{namespace}", &namespace).as_bytes(),
            )],
        );
        let computers = include_str!("../fixtures/hardware/computers.csv")
            .replace("{gpu}", made.gpu)
            .replace("{cpu}", made.cpu);
        self.write_object(
            made.database,
            "a schema:Dataset ;\n\tschema:name \"Hardware\"",
            &[
                (
                    "schema.toml",
                    include_bytes!("../fixtures/hardware/schema.toml"),
                ),
                ("tables/computers.csv", computers.as_bytes()),
            ],
        );
        let prefix = format!("@prefix hw: <{namespace}> .\n");
        for (uuid, class, title, slug) in [
            (made.gpu, "GPU", "RTX 4090", "rtx-4090"),
            (made.cpu, "CPU", "Ryzen 9", "ryzen-9"),
        ] {
            let meta = format!(
                "a schema:NoteDigitalDocument, hw:{class} ;\n\tschema:name \"{title}\" ;\n\tcerbo:slug \"{slug}\""
            );
            let text = format!("# {title}\n");
            self.write_object_with(uuid, &prefix, &meta, &[("page.md", text.as_bytes())]);
        }
        let text = format!(
            "# Builds\n\nParts and machines: [Hardware](cerbo:///{}).\n",
            made.database
        );
        self.write_note(made.page, "Builds", &text);
        self.write_prefix("hw", &namespace, made.ontology);
        made
    }

    pub fn board(&self) -> Board {
        let made = Board {
            canvas: "ca000137-0000-4000-8000-000000000001",
            dashin: "ca000137-0000-4000-8000-000000000002",
            ann: "ca000137-0000-4000-8000-000000000003",
            missing: "ca000137-0000-4000-8000-000000000137",
        };
        let canvas = include_str!("../fixtures/board.json")
            .replace("{dashin}", made.dashin)
            .replace("{missing}", made.missing);
        self.write_object(
            made.canvas,
            "a cerbo:Canvas ;\n\tschema:name \"Board\"",
            &[("canvas.json", canvas.as_bytes())],
        );
        self.write_note(made.dashin, "Dashin", "# Dashin\n\nA town by the river.\n");
        self.write_note(made.ann, "Ann", "# Ann\n\nAnn writes the plan.\n");
        made
    }

    pub fn ontologies(&self) -> Ontologies {
        let made = Ontologies {
            kitchen: "a7000137-0000-4000-8000-000000000001",
            pets: "a7000137-0000-4000-8000-000000000002",
            pie: "a7000137-0000-4000-8000-000000000003",
        };
        let namespace = format!("cerbo:///{}#", made.kitchen);
        let kitchen = include_str!("../fixtures/ontologies/kitchen.ttl");
        self.write_object(
            made.kitchen,
            "a schema:DefinedTermSet ;\n\tschema:name \"Kitchen\" ;\n\tcerbo:vaultOwned \"true\"",
            &[(
                "ontology.ttl",
                kitchen.replace("{namespace}", &namespace).as_bytes(),
            )],
        );
        self.write_object(
            made.pets,
            "a schema:DefinedTermSet ;\n\tschema:name \"Pets\" ;\n\tschema:url <https://example.org/pets.ttl>",
            &[("page.md", include_bytes!("../fixtures/ontologies/pets.ttl"))],
        );
        let text = format!(
            "# Pie\n\n[Pie]{{my:Soup}} for the winter.\n\nSee [Kitchen](cerbo:///{}) and [Pets](cerbo:///{}).\n",
            made.kitchen, made.pets
        );
        let mentions = format!(
            "{PREFIXES}<cerbo:///{}> schema:mentions [ a <{namespace}Soup> ; schema:name \"Pie\" ] .\n",
            made.pie
        );
        self.write_note(made.pie, "Pie", &text);
        std::fs::write(self.object(made.pie).join("annotations.ttl"), mentions).expect("a file");
        self.write_prefix("my", &namespace, made.kitchen);
        self.write_prefix("pet", "https://example.org/pets#", made.pets);
        made
    }

    pub fn mixed(&self) -> Mixed {
        let made = Mixed {
            ontology: "b7000137-0000-4000-8000-000000000001",
            image: "b7000137-0000-4000-8000-000000000002",
            trip: "b7000137-0000-4000-8000-000000000003",
            memory: "b7000137-0000-4000-8000-000000000004",
        };
        let term =
            b"<https://example.org/vocab#Term> a <http://www.w3.org/2000/01/rdf-schema#Class> .\n";
        self.write_object(
            made.ontology,
            "a schema:DefinedTermSet ;\n\tschema:name \"Vocab\"",
            &[("ontology.ttl", term)],
        );
        self.write_object(
            made.image,
            "a schema:MediaObject ;\n\tschema:name \"map.png\" ;\n\tschema:encodingFormat \"image/png\" ;\n\tcerbo:virtualPath \"img\"",
            &[("map.png", PNG)],
        );
        self.write_object(
            made.trip,
            "a schema:NoteDigitalDocument ;\n\tschema:name \"Trip\" ;\n\tcerbo:slug \"trip\" ;\n\tcerbo:virtualPath \"img\"",
            &[("page.md", b"# Trip\n\nA trip with a map.\n")],
        );
        self.write_object(
            made.memory,
            "a cerbo:AgentMemory ;\n\tschema:name \"Trip rule\" ;\n\tschema:description \"Trips go to img\" ;\n\tcerbo:memoryKind \"feedback\" ;\n\tcerbo:virtualPath \"Agent memory\"",
            &[("page.md", b"# Trip rule\n\nTrips go to img.\n")],
        );
        made
    }
}

/// Folders of other programs to import, for the import dialog.
pub fn import_source(name: &str) -> std::path::PathBuf {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../core/tests/fixtures/import");
    let source = sources.join(name);
    source
        .canonicalize()
        .unwrap_or_else(|e| panic!("{}: {e}", source.display()))
}

/// Markdown of exactly `bytes` ASCII characters.
pub fn large_page_text(bytes: usize) -> String {
    let section = include_str!("../fixtures/large-page-section.md");
    let mut text = "# Large Page\n\n".to_owned();
    let mut i = 1;
    while text.len() < bytes {
        text += &section.replace("{i}", &i.to_string());
        i += 1;
    }
    text.truncate(bytes - 1);
    text + "\n"
}

/// A valid PDF; every page says "Page n".
pub fn pdf(pages: usize) -> Vec<u8> {
    let font = 3 + pages * 2;
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", 3 + i * 2)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            kids.trim_end()
        ),
    ];
    for page in 0..pages {
        let text = format!("BT /F1 48 Tf 72 700 Td (Page {}) Tj ET", page + 1);
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R /Resources << /Font << /F1 {font} 0 R >> >> >>",
            4 + page * 2
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{text}\nendstream",
            text.len()
        ));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned());

    let mut out = "%PDF-1.4\n".to_owned();
    let mut offsets = String::new();
    for (i, object) in objects.iter().enumerate() {
        offsets += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let (size, table) = (objects.len() + 1, out.len());
    out += &format!(
        "xref\n0 {size}\n0000000000 65535 f \n{offsets}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n"
    );
    out.into_bytes()
}
