//! The vault's guide files, `README.md` for people and `AGENTS.md` for agents
//! (spec `vault-guide-files`, design D4 of `flatten-vault-layout`).
//!
//! Each file holds one Cerbo block between a `<!-- cerbo:begin -->` line and a
//! `<!-- cerbo:end -->` line. Cerbo writes only the lines between the markers;
//! everything else in the file is the user's and is kept byte for byte. A file
//! without markers gets the block appended; a file with markers in any other
//! shape (a begin without an end, two blocks, an end before the begin) is not
//! written at all, and the problem is reported with the file's name.
//!
//! The guide files are not vault objects: they sit at the vault root, beside
//! `vault/`, so no object listing, search or graph ever sees them.

use std::path::Path;

use crate::layout;
use crate::page::PageMeta;

/// The line that opens the Cerbo block.
pub const BEGIN: &str = "<!-- cerbo:begin -->";
/// The line that closes the Cerbo block.
pub const END: &str = "<!-- cerbo:end -->";
/// The README index lists at most this many pages.
pub const README_LIMIT: usize = 1000;

/// The AGENTS block, compiled into the binary and versioned with Cerbo. It
/// holds nothing about the vault's own pages.
pub const AGENTS_BLOCK: &str = "\
# Working in this Cerbo vault

This folder is a Cerbo vault: Markdown pages with RDF metadata, each page
stored under its UUID. A vault folder is named `<name>.cerbo` and its git
repository `<name>.cerbo.git` (a vault inside another repository is exempt);
`cerbo vault rename` renames the vault and its folder together.

## Layout

- `cerbo.toml` - the vault's id and its ontology prefixes (`[prefixes.*]`).
- `vault/<uuid>/` - one folder per object. A page has `page.md` (its text),
  `meta.ttl` (title, type and folder) and `annotations.ttl` (annotations
  taken from the text). Attachments sit in their own object folders; a
  database holds `schema.toml` and `tables/*.csv`, a canvas `canvas.json`, a
  view `view.toml`, a vocabulary `ontology.ttl`.
- `trash/<timestamp>-<uuid>/` - deleted objects, one folder per deletion
  holding the object's files unchanged, until someone restores or removes
  them.
- `cerbo/` - a local tree of symbolic links by title, rebuilt by
  `cerbo symlink`; it is not part of the vault data.
- `README.md` and `AGENTS.md` - guides. Cerbo rewrites only the text between
  its `cerbo:begin` and `cerbo:end` markers.

## Memory

What an agent remembers about this vault is kept here too, as Memory
objects (`rdf:type cerbo:AgentMemory`, in the folder `Agent memory`), so it
travels with the vault. Read and change them with the Cerbo MCP memory tools
(`memory_list`, `memory_read`, `memory_create`, `memory_update`, `memory_delete`), not by hand.

## Links

Pages link to each other with `cerbo:///<uuid>`, for example
`[Groceries](cerbo:///<uuid>)`. Folders and titles live in `meta.ttl`, so a
rename or a move never breaks a link.

## Changing the vault

Change the vault through the `cerbo` command line tool (run `cerbo --help`)
or the Cerbo MCP tools (`cerbo mcp`), not by editing files under `vault/` by
hand. They keep `meta.ttl`, `annotations.ttl`, the search index and
`README.md` in step; a hand edit leaves them out of date.

## Commits

Cerbo writes its own commit messages, with `Cerbo-*` trailers naming the
objects that changed. The format is described in the COMMIT MESSAGES
section of the cerbo manual (`man cerbo`). Do not write `Cerbo-*`
trailers yourself.
";

/// Why a guide file was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockError {
    /// A begin marker with no end marker after it.
    UnclosedBlock,
    /// An end marker with no begin marker before it.
    UnopenedBlock,
    /// More than one begin or end marker.
    SeveralBlocks,
}

impl std::fmt::Display for BlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnclosedBlock => write!(f, "the line {BEGIN} has no {END} after it"),
            Self::UnopenedBlock => write!(f, "the line {END} has no {BEGIN} before it"),
            Self::SeveralBlocks => write!(f, "it holds more than one Cerbo block"),
        }
    }
}

/// The UTF-8 byte order mark some editors put at the start of a file.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// The file split into its byte order mark (empty when it has none) and the
/// rest. Markers are matched on the rest, so a file saved with a BOM keeps
/// both its BOM and its block.
fn split_bom(bytes: &[u8]) -> (&[u8], &[u8]) {
    match bytes.strip_prefix(BOM) {
        Some(rest) => (BOM, rest),
        None => (&[], bytes),
    }
}

/// The file's lines, each with its own line ending (the last may have none).
fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    bytes.split_inclusive(|b| *b == b'\n').collect()
}

/// Whether `line` (with or without its line ending) is the marker `marker`.
fn is_marker(line: &[u8], marker: &str) -> bool {
    line.trim_ascii() == marker.as_bytes()
}

/// `\r\n` when `line` ends with it, otherwise `\n`.
fn eol_of(line: &[u8]) -> &'static [u8] {
    if line.ends_with(b"\r\n") { b"\r\n" } else { b"\n" }
}

/// `body` (lines ending in `\n`) with each line ending in `eol`.
fn body_bytes(body: &str, eol: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + body.len() / 32);
    for line in body.split_inclusive('\n') {
        match line.strip_suffix('\n') {
            Some(text) => {
                out.extend_from_slice(text.strip_suffix('\r').unwrap_or(text).as_bytes());
                out.extend_from_slice(eol);
            }
            None => {
                out.extend_from_slice(line.as_bytes());
                out.extend_from_slice(eol);
            }
        }
    }
    out
}

/// The whole block, markers included.
fn block_bytes(body: &str, eol: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(BEGIN.as_bytes());
    out.extend_from_slice(eol);
    out.extend_from_slice(&body_bytes(body, eol));
    out.extend_from_slice(END.as_bytes());
    out.extend_from_slice(eol);
    out
}

/// `existing` with its Cerbo block holding `body`.
///
/// - Markers found once each, begin before end: only the lines between them
///   are replaced; the marker lines and everything outside stay as they were.
/// - No marker at all: the block is appended at the end, after one blank line
///   (an empty file gets the block alone).
/// - Anything else: an error, and nothing is to be written.
///
/// The block's lines end like the file's: `\r\n` when the begin marker (or,
/// for an appended block, the file's first line) ends with it.
pub fn splice(existing: &[u8], body: &str) -> Result<Vec<u8>, BlockError> {
    let (bom, rest) = split_bom(existing);
    let mut out = bom.to_vec();
    out.extend_from_slice(&splice_lines(rest, body)?);
    Ok(out)
}

/// The line numbers of the one begin and the one end marker, begin first.
fn locate(lines: &[&[u8]]) -> Result<Option<(usize, usize)>, BlockError> {
    let begins: Vec<usize> = (0..lines.len()).filter(|&i| is_marker(lines[i], BEGIN)).collect();
    let ends: Vec<usize> = (0..lines.len()).filter(|&i| is_marker(lines[i], END)).collect();
    match (begins.as_slice(), ends.as_slice()) {
        ([], []) => Ok(None),
        ([begin], [end]) if begin < end => Ok(Some((*begin, *end))),
        ([_], [_]) => Err(BlockError::UnopenedBlock),
        ([_], []) => Err(BlockError::UnclosedBlock),
        ([], [_]) => Err(BlockError::UnopenedBlock),
        _ => Err(BlockError::SeveralBlocks),
    }
}

/// [`splice`] on a file without a byte order mark.
fn splice_lines(existing: &[u8], body: &str) -> Result<Vec<u8>, BlockError> {
    let lines = lines(existing);
    match locate(&lines)? {
        None => {
            let eol = lines.first().map_or(&b"\n"[..], |l| eol_of(l));
            let mut out = existing.to_vec();
            if !out.is_empty() {
                if !out.ends_with(b"\n") {
                    out.extend_from_slice(eol);
                }
                // One blank line before the block, unless the file already
                // ends with one.
                let blank_at_end = lines.len() >= 2 && lines[lines.len() - 1].trim_ascii().is_empty();
                if !blank_at_end {
                    out.extend_from_slice(eol);
                }
            }
            out.extend_from_slice(&block_bytes(body, eol));
            Ok(out)
        }
        Some((begin, end)) => {
            let eol = eol_of(lines[begin]);
            let mut out = Vec::with_capacity(existing.len() + body.len());
            for line in &lines[..=begin] {
                out.extend_from_slice(line);
            }
            // A begin marker on the file's last line, without a line ending,
            // cannot be followed by an end; so the begin line has one here.
            out.extend_from_slice(&body_bytes(body, eol));
            for line in &lines[end..] {
                out.extend_from_slice(line);
            }
            Ok(out)
        }
    }
}

/// The heading Cerbo wrote at the top of the file's block (its Markdown text,
/// without the `# `), when the file has a well-formed block that starts with
/// one.
fn block_heading(existing: &[u8]) -> Option<String> {
    let (_, rest) = split_bom(existing);
    let lines = lines(rest);
    let (begin, end) = locate(&lines).ok()??;
    let first = lines[begin + 1..end].iter().find(|l| !l.trim_ascii().is_empty())?;
    let text = std::str::from_utf8(first).ok()?.trim_end();
    let heading = text.strip_prefix("# ")?.trim();
    (!heading.is_empty()).then(|| heading.to_string())
}

/// Put `body` into the Cerbo block of the file at `path`, creating the file
/// (holding only the block) when it is missing. Writes atomically, and only
/// when the file's bytes change. Returns whether the file was written.
///
/// A file whose markers are broken is left alone; the error names it.
pub fn update_file(path: &Path, body: &str) -> Result<bool, String> {
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let existing = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("{name}: cannot read {}: {e}", path.display())),
    };
    let updated = splice(&existing, body).map_err(|e| format!("{name} was not updated: {e} ({})", path.display()))?;
    if updated == existing {
        return Ok(false);
    }
    crate::fsio::write_atomic(path, &updated).map_err(|e| format!("{name}: cannot write {}: {e}", path.display()))?;
    Ok(true)
}

/// Escape the characters that would change how a title reads in Markdown.
fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '[' | ']' | '<' | '>' | '*' | '_' | '`' | '#' | '|' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// The README block: the vault's name and its pages by folder, each title
/// linking to `vault/<uuid>/page.md` by relative path. Pages at the root come
/// first, then each folder in name order; titles are in name order within a
/// folder. At most [`README_LIMIT`] pages are listed, then a line says how many
/// more there are.
pub fn readme_body(name: &str, pages: &[PageMeta]) -> String {
    readme_body_headed(&escape_markdown(name), pages)
}

/// [`readme_body`] under `heading`, which is Markdown already.
fn readme_body_headed(heading: &str, pages: &[PageMeta]) -> String {
    let mut sorted: Vec<&PageMeta> = pages.iter().collect();
    sorted.sort_by(|a, b| {
        let folder = match (&a.virtual_path, &b.virtual_path) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => crate::tree::compare_names(x, y),
        };
        folder.then_with(|| crate::tree::compare_names(&a.title, &b.title)).then_with(|| a.uuid.cmp(&b.uuid))
    });

    let mut out = format!("# {heading}\n\n");
    if sorted.is_empty() {
        out.push_str("This Cerbo vault has no pages yet.\n");
        return out;
    }
    out.push_str("The pages of this Cerbo vault, by folder. Cerbo keeps this list up to date.\n");

    let mut folder: Option<Option<&str>> = None;
    for page in sorted.iter().take(README_LIMIT) {
        let this = page.virtual_path.as_deref();
        if folder != Some(this) {
            out.push('\n');
            if let Some(path) = this {
                out.push_str(&format!("## {}\n\n", escape_markdown(path)));
            }
            folder = Some(this);
        }
        out.push_str(&format!("- [{}]({}/{}/page.md)\n", escape_markdown(&page.title), layout::OBJECTS_DIR, page.uuid));
    }
    let more = sorted.len().saturating_sub(README_LIMIT);
    if more == 1 {
        out.push_str("\n1 more page is not listed.\n");
    } else if more > 1 {
        out.push_str(&format!("\n{more} more pages are not listed.\n"));
    }
    out
}

/// The vault's name in the README when no registry name is given: the name
/// of its root folder without `.cerbo` (spec `vault-folder-name`). A folder
/// named by the vault's id, as in the vault storage of earlier builds, names
/// nothing, so it gives a generic name instead.
fn vault_name(root: &Path) -> String {
    let named = |p: &Path| {
        crate::vault_folder::stem(p)
            .map(str::to_string)
            .or_else(|| p.file_name().map(|n| n.to_string_lossy().into_owned()))
    };
    let id = crate::vault_identity::read(root).ok().flatten();
    named(root)
        .or_else(|| root.canonicalize().ok().as_deref().and_then(named))
        .filter(|n| id.as_deref() != Some(n.as_str()))
        .unwrap_or_else(|| "Cerbo vault".to_string())
}

/// Bring the README block of the vault at `root` up to date from its pages.
/// Returns whether `README.md` was written.
///
/// The block's heading is kept as it is: the README is committed and synced,
/// and the clones of one vault may sit in folders with different names, so
/// the folder name names the vault only when the block is first written.
pub fn refresh_readme(root: &Path) -> Result<bool, String> {
    refresh_readme_named(root, None)
}

/// [`refresh_readme`], with `name` (the vault's registry name) as the heading
/// when the block is first written. Without it, the folder name without `.cerbo` is used
/// (spec `vault-storage`, design D3).
pub fn refresh_readme_named(root: &Path, name: Option<&str>) -> Result<bool, String> {
    let ctx = crate::CerboContext { config_dir: root.to_path_buf(), cache_dir: root.to_path_buf() };
    let pages = crate::page::page_list(&ctx).map_err(|e| format!("README.md was not updated: {e}"))?;
    let path = root.join(layout::README_FILE);
    let heading = std::fs::read(&path)
        .ok()
        .and_then(|bytes| block_heading(&bytes))
        .unwrap_or_else(|| escape_markdown(&name.map_or_else(|| vault_name(root), str::to_string)));
    update_file(&path, &readme_body_headed(&heading, &pages))
}

/// Head the README block of the vault at `root` with `name`, replacing the
/// heading it has (spec `vault-folder-name`, "Rename a vault with its
/// folder"). Returns whether `README.md` was written.
pub fn rename_readme(root: &Path, name: &str) -> Result<bool, String> {
    let ctx = crate::CerboContext { config_dir: root.to_path_buf(), cache_dir: root.to_path_buf() };
    let pages = crate::page::page_list(&ctx).map_err(|e| format!("README.md was not updated: {e}"))?;
    update_file(&root.join(layout::README_FILE), &readme_body(name, &pages))
}

/// Bring the AGENTS block of the vault at `root` up to the text of this Cerbo.
/// Returns whether `AGENTS.md` was written.
pub fn refresh_agents(root: &Path) -> Result<bool, String> {
    update_file(&root.join(layout::AGENTS_FILE), AGENTS_BLOCK)
}

/// When the vault at `root` is opened (desktop, daemon) or reindexed: bring
/// the AGENTS block up to the text of this Cerbo, so a vault that is only read
/// or edited after a Cerbo upgrade still gets the new guide. The file is
/// written only when its text changed. Returns the warning for a file that
/// could not be updated. Does nothing outside a flat-layout vault.
pub fn refresh_on_open(root: &Path) -> Option<String> {
    if !layout::is_vault(root) {
        return None;
    }
    refresh_agents(root).err()
}

/// Bring both guide files of the vault at `root` up to date. Each is handled
/// on its own: a broken `README.md` does not keep `AGENTS.md` from being
/// written. Returns one message per file that could not be updated.
pub fn refresh(root: &Path) -> Vec<String> {
    refresh_named(root, None)
}

/// [`refresh`], with `name` as the README heading when its block is first
/// written (see [`refresh_readme_named`]).
pub fn refresh_named(root: &Path, name: Option<&str>) -> Vec<String> {
    [refresh_readme_named(root, name), refresh_agents(root)].into_iter().filter_map(Result::err).collect()
}

/// When the vault at `root` is registered as `name`: write its README block
/// headed by `name` if the block is not there yet (design D3). An existing
/// block keeps its heading. Does nothing outside a flat-layout vault; a file
/// that cannot be written is reported like [`after_structure_change`] does.
pub(crate) fn name_new_readme(root: &Path, name: &str) {
    if !layout::is_vault(root) {
        return;
    }
    // A file with broken markers counts as having a block: it is left alone.
    let has_block = std::fs::read(root.join(layout::README_FILE)).is_ok_and(|bytes| {
        let (_, rest) = split_bom(&bytes);
        !matches!(locate(&lines(rest)), Ok(None))
    });
    if has_block {
        return;
    }
    if let Err(warning) = refresh_readme_named(root, Some(name)) {
        report(warning);
    }
}

thread_local! {
    /// Where [`after_structure_change`] puts its warnings while
    /// [`collecting_warnings`] runs on this thread.
    static WARNINGS: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` and return the guide-file warnings raised while it ran, so that a
/// caller without a terminal (the desktop app, the daemon) can show them.
/// Outside such a run the warnings go to stderr.
pub fn collecting_warnings<T>(f: impl FnOnce() -> T) -> (T, Vec<String>) {
    let outer = WARNINGS.with(|w| w.borrow_mut().replace(Vec::new()));
    let out = f();
    let warnings = WARNINGS.with(|w| std::mem::replace(&mut *w.borrow_mut(), outer)).unwrap_or_default();
    (out, warnings)
}

/// Hand `warning` to the running [`collecting_warnings`], or print it.
fn report(warning: String) {
    let unreported = WARNINGS.with(|w| match w.borrow_mut().as_mut() {
        Some(sink) => {
            sink.push(warning);
            None
        }
        None => Some(warning),
    });
    if let Some(warning) = unreported {
        eprintln!("Warning: {warning}");
    }
}

/// After a page was created, renamed, moved, trashed or restored in the vault
/// whose root is `ctx.config_dir`: refresh the guide files. Never fails the
/// change itself; a guide file that cannot be updated is reported through
/// [`collecting_warnings`], or on stderr. Does nothing outside a vault.
pub(crate) fn after_structure_change(ctx: &crate::CerboContext) {
    if !layout::is_vault(&ctx.config_dir) {
        return;
    }
    for warning in refresh(&ctx.config_dir) {
        report(warning);
    }
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn page(uuid: &str, title: &str, folder: Option<&str>) -> PageMeta {
        PageMeta { uuid: uuid.to_string(), title: title.to_string(), virtual_path: folder.map(str::to_string) }
    }

    fn vault() -> (TempDir, std::path::PathBuf, crate::CerboContext) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("Notes");
        crate::layout::make_test_vault(&root);
        let ctx = crate::CerboContext { config_dir: root.clone(), cache_dir: tmp.path().join("cache") };
        (tmp, root, ctx)
    }

    // ── 4.1 block parser and writer ──────────────────────────────

    #[test]
    fn missing_file_holds_only_the_block() {
        assert_eq!(splice(b"", "hi\n").unwrap(), b"<!-- cerbo:begin -->\nhi\n<!-- cerbo:end -->\n");
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("AGENTS.md");
        assert!(update_file(&path, "hi\n").unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "<!-- cerbo:begin -->\nhi\n<!-- cerbo:end -->\n");
    }

    #[test]
    fn text_without_markers_gets_the_block_after_one_blank_line() {
        let user = "# My notes\n\nWelcome.";
        let out = splice(user.as_bytes(), "x\n").unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "# My notes\n\nWelcome.\n\n<!-- cerbo:begin -->\nx\n<!-- cerbo:end -->\n");
        let out = splice(b"Welcome.\n", "x\n").unwrap();
        assert_eq!(out, b"Welcome.\n\n<!-- cerbo:begin -->\nx\n<!-- cerbo:end -->\n");
        // Already ending with a blank line: none is added.
        let out = splice(b"Welcome.\n\n", "x\n").unwrap();
        assert_eq!(out, b"Welcome.\n\n<!-- cerbo:begin -->\nx\n<!-- cerbo:end -->\n");
        assert!(out.starts_with(b"Welcome.\n\n"));
    }

    #[test]
    fn text_above_and_below_the_block_is_kept_byte_for_byte() {
        let above = "# Intro\n\nMy own words  \n\t* with tabs\n\n";
        let below = "\n## Notes\n\ntrailing without newline";
        let file = format!("{above}{BEGIN}\nold index\nmore old\n{END}\n{below}");
        let out = String::from_utf8(splice(file.as_bytes(), "new index\n").unwrap()).unwrap();
        assert_eq!(out, format!("{above}{BEGIN}\nnew index\n{END}\n{below}"));
        // Same body again: same bytes.
        assert_eq!(splice(out.as_bytes(), "new index\n").unwrap(), out.as_bytes());
    }

    #[test]
    fn crlf_file_keeps_its_line_endings_and_user_bytes() {
        let above = "# Intro\r\n\r\nMine\r\n";
        let below = "\r\nAfter\r\n";
        let file = format!("{above}{BEGIN}\r\nold\r\n{END}\r\n{below}");
        let out = splice(file.as_bytes(), "line one\nline two\n").unwrap();
        assert_eq!(String::from_utf8(out.clone()).unwrap(), format!("{above}{BEGIN}\r\nline one\r\nline two\r\n{END}\r\n{below}"));
        // Unchanged body on a CRLF file: nothing to write.
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("README.md");
        fs::write(&path, &out).unwrap();
        assert!(!update_file(&path, "line one\nline two\n").unwrap());
        assert_eq!(fs::read(&path).unwrap(), out);

        // A CRLF file without markers gets a CRLF block.
        let out = splice(b"Hello\r\n", "x\n").unwrap();
        assert_eq!(out, b"Hello\r\n\r\n<!-- cerbo:begin -->\r\nx\r\n<!-- cerbo:end -->\r\n");
    }

    #[test]
    fn non_utf8_user_text_is_kept() {
        let mut file = b"caf\xe9\n".to_vec();
        file.extend_from_slice(format!("{BEGIN}\nold\n{END}\n").as_bytes());
        file.push(0xff);
        let out = splice(&file, "new\n").unwrap();
        assert!(out.starts_with(b"caf\xe9\n"));
        assert!(out.ends_with(&[0xff]));
    }

    #[test]
    fn broken_markers_are_refused_and_the_file_is_left_alone() {
        let cases: [(String, BlockError); 5] = [
            (format!("a\n{BEGIN}\nb\n"), BlockError::UnclosedBlock),
            (format!("a\n{END}\nb\n"), BlockError::UnopenedBlock),
            (format!("{END}\n{BEGIN}\n"), BlockError::UnopenedBlock),
            (format!("{BEGIN}\n{END}\n{BEGIN}\n{END}\n"), BlockError::SeveralBlocks),
            (format!("{BEGIN}\n{BEGIN}\n{END}\n"), BlockError::SeveralBlocks),
        ];
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("README.md");
        for (file, want) in cases {
            assert_eq!(splice(file.as_bytes(), "x\n").unwrap_err(), want, "{file:?}");
            fs::write(&path, &file).unwrap();
            let err = update_file(&path, "x\n").unwrap_err();
            assert!(err.contains("README.md"), "{err}");
            assert_eq!(fs::read_to_string(&path).unwrap(), file);
        }
    }

    #[test]
    fn a_byte_order_mark_is_kept_and_its_markers_found() {
        let file = format!("\u{FEFF}{BEGIN}\nold\n{END}\n");
        let out = splice(file.as_bytes(), "new\n").unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), format!("\u{FEFF}{BEGIN}\nnew\n{END}\n"));
        // A BOM file without markers keeps its BOM in front.
        let out = splice("\u{FEFF}Hello\n".as_bytes(), "x\n").unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), format!("\u{FEFF}Hello\n\n{BEGIN}\nx\n{END}\n"));
        // A file holding only a BOM gets the block after it.
        let out = splice(BOM, "x\n").unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), format!("\u{FEFF}{BEGIN}\nx\n{END}\n"));
        // And the heading is read through the BOM.
        assert_eq!(block_heading(format!("\u{FEFF}{BEGIN}\n# Notes\n{END}\n").as_bytes()).as_deref(), Some("Notes"));
    }

    #[test]
    fn unchanged_block_is_not_written() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("README.md");
        assert!(update_file(&path, "x\n").unwrap());
        let (written, writes) = crate::fsio::audit::recording(|| update_file(&path, "x\n").unwrap());
        assert!(!written);
        assert!(writes.is_empty(), "{writes:?}");
    }

    // ── 4.2 README block ─────────────────────────────────────────

    #[test]
    fn readme_lists_pages_by_folder_with_relative_links() {
        let pages = [
            page("00000000-0000-4000-8000-000000000003", "Trip", Some("Travel/2026")),
            page("00000000-0000-4000-8000-000000000001", "Shopping [list]", None),
            page("00000000-0000-4000-8000-000000000002", "Bread", Some("Kitchen")),
            page("00000000-0000-4000-8000-000000000004", "Apples", None),
        ];
        let body = readme_body("Notes", &pages);
        assert_eq!(
            body,
            "# Notes\n\n\
             The pages of this Cerbo vault, by folder. Cerbo keeps this list up to date.\n\n\
             - [Apples](vault/00000000-0000-4000-8000-000000000004/page.md)\n\
             - [Shopping \\[list\\]](vault/00000000-0000-4000-8000-000000000001/page.md)\n\n\
             ## Kitchen\n\n\
             - [Bread](vault/00000000-0000-4000-8000-000000000002/page.md)\n\n\
             ## Travel/2026\n\n\
             - [Trip](vault/00000000-0000-4000-8000-000000000003/page.md)\n"
        );
        assert!(readme_body("Notes", &[]).contains("no pages yet"));
    }

    #[test]
    fn readme_of_1137_pages_lists_1000_and_says_137_more() {
        let pages: Vec<PageMeta> =
            (0..1137).map(|i| page(&format!("00000000-0000-4000-8000-{i:012}"), &format!("Page {i}"), None)).collect();
        let body = readme_body("Big", &pages);
        assert_eq!(body.lines().filter(|l| l.starts_with("- [")).count(), 1000);
        assert!(body.ends_with("\n137 more pages are not listed.\n"), "{}", &body[body.len() - 80..]);
        // Natural order: "Page 999" is listed, "Page 1000" is not.
        assert!(body.contains("[Page 999]"));
        assert!(!body.contains("[Page 1000]"));
    }

    /// The README block is rendered from every page's `meta.ttl` (design D4),
    /// so a create costs one small read per page. In a vault of 1137 pages a
    /// create, README included, stays well under a second even in a debug
    /// build; the bound is loose so a busy machine does not fail it.
    #[test]
    fn create_in_a_vault_of_1137_pages_refreshes_the_readme_quickly() {
        let (_tmp, root, ctx) = vault();
        let seed = crate::page::page_create(&ctx, "Seed".to_string()).unwrap();
        let seed_dir = layout::object_dir(&root, &seed);
        let page_md = fs::read_to_string(seed_dir.join("page.md")).unwrap();
        let meta = fs::read_to_string(seed_dir.join("meta.ttl")).unwrap();
        for i in 0..1136 {
            let id = format!("00000000-0000-4000-8000-{i:012}");
            let dir = layout::object_dir(&root, &id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("page.md"), &page_md).unwrap();
            fs::write(dir.join("meta.ttl"), meta.replace(&seed, &id).replace("\"Seed\"", &format!("\"Page {i}\""))).unwrap();
        }
        assert!(refresh_readme(&root).unwrap());

        let started = std::time::Instant::now();
        let id = crate::page::page_create(&ctx, "Zebra".to_string()).unwrap();
        let took = started.elapsed();
        eprintln!("create in a vault of 1137 pages took {took:?}");
        let readme = fs::read_to_string(root.join("README.md")).unwrap();
        assert!(readme.contains("138 more pages are not listed."), "{}", &readme[readme.len() - 80..]);
        assert!(!readme.contains(&id), "Zebra sorts after the first 1000");
        assert!(took < std::time::Duration::from_secs(5), "create took {took:?}");
    }

    #[test]
    fn readme_follows_create_rename_move_trash_and_restore() {
        let (_tmp, root, ctx) = vault();
        let readme = || fs::read_to_string(root.join("README.md")).unwrap();

        let id = crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        assert!(readme().contains(&format!("- [Shopping](vault/{id}/page.md)")), "{}", readme());
        assert!(readme().starts_with(&format!("{BEGIN}\n# Notes\n")), "{}", readme());

        crate::page::page_update_title(&ctx, id.clone(), "Groceries".to_string()).unwrap();
        assert!(readme().contains("[Groceries]"));
        assert!(!readme().contains("Shopping"));

        crate::page::page_update_virtual_path(&ctx, id.clone(), Some("Home".to_string())).unwrap();
        assert!(readme().contains("## Home\n\n- [Groceries]"), "{}", readme());

        crate::page::folder_rename(&ctx, "Home", "House").unwrap();
        assert!(readme().contains("## House\n"), "{}", readme());

        crate::object::object_delete(&ctx, &id).unwrap();
        assert!(!readme().contains("Groceries"));
        assert!(readme().contains("no pages yet"));

        crate::trash::restore(&ctx, &id).unwrap();
        assert!(readme().contains("[Groceries]"));
    }

    #[test]
    fn a_clone_in_a_folder_with_another_name_keeps_the_readme() {
        let (tmp, root, ctx) = vault();
        crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        let readme = fs::read(root.join("README.md")).unwrap();
        // The same vault, cloned into a folder with another name.
        let clone = tmp.path().join("work").join("notes-vault");
        fs::create_dir_all(clone.parent().unwrap()).unwrap();
        fs::rename(&root, &clone).unwrap();
        let (written, writes) = crate::fsio::audit::recording(|| refresh_readme(&clone).unwrap());
        assert!(!written);
        assert!(writes.is_empty(), "{writes:?}");
        assert_eq!(fs::read(clone.join("README.md")).unwrap(), readme);
        // A structural change there keeps the heading too.
        let clone_ctx = crate::CerboContext { config_dir: clone.clone(), cache_dir: tmp.path().join("cache2") };
        crate::page::page_create(&clone_ctx, "Bread".to_string()).unwrap();
        let after = fs::read_to_string(clone.join("README.md")).unwrap();
        assert!(after.starts_with(&format!("{BEGIN}\n# Notes\n")), "{after}");
        assert!(after.contains("[Bread]"));
    }

    #[test]
    fn a_heading_the_user_changed_in_the_block_is_kept() {
        let (_tmp, root, ctx) = vault();
        let path = root.join("README.md");
        fs::write(&path, format!("{BEGIN}\n# My \\_notes\\_\r\n\nold\n{END}\n")).unwrap();
        crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        let readme = fs::read_to_string(&path).unwrap();
        assert!(readme.starts_with(&format!("{BEGIN}\n# My \\_notes\\_\n\n")), "{readme}");
        // A block without a heading gets the folder name.
        fs::write(&path, format!("{BEGIN}\nold\n{END}\n")).unwrap();
        refresh_readme(&root).unwrap();
        assert!(fs::read_to_string(&path).unwrap().starts_with(&format!("{BEGIN}\n# Notes\n")));
    }

    #[test]
    fn warnings_are_collected_while_a_change_runs() {
        let (_tmp, root, ctx) = vault();
        fs::write(root.join("README.md"), format!("{BEGIN}\nno end\n")).unwrap();
        let (id, warnings) = collecting_warnings(|| crate::page::page_create(&ctx, "Shopping".to_string()));
        assert!(id.is_ok());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("README.md"), "{warnings:?}");
        // Nested runs keep their own warnings; nothing is left over after.
        let ((_, inner), outer) = collecting_warnings(|| {
            collecting_warnings(|| crate::page::page_create(&ctx, "Bread".to_string()).unwrap())
        });
        assert_eq!(inner.len(), 1);
        assert!(outer.is_empty());
        let (_, none) = collecting_warnings(|| ());
        assert!(none.is_empty());
    }

    #[test]
    fn content_edit_does_not_write_the_readme() {
        let (_tmp, root, ctx) = vault();
        let id = crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        let before = fs::metadata(root.join("README.md")).unwrap().modified().unwrap();
        let (_, writes) = crate::fsio::audit::recording(|| {
            crate::page::page_write(&ctx, id.clone(), "# Shopping\n\nmilk\n".to_string()).unwrap()
        });
        assert!(!writes.iter().any(|w| w.ends_with("README.md") || w.ends_with("AGENTS.md")), "{writes:?}");
        assert_eq!(fs::metadata(root.join("README.md")).unwrap().modified().unwrap(), before);
    }

    #[test]
    fn readme_is_written_only_when_its_text_changes() {
        let (_tmp, root, ctx) = vault();
        crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        // A move to where the page already is changes nothing.
        let (_, writes) = crate::fsio::audit::recording(|| after_structure_change(&ctx));
        assert!(writes.is_empty(), "{writes:?}");
        assert!(root.join("AGENTS.md").exists());
    }

    #[test]
    fn user_text_in_readme_survives_updates() {
        let (_tmp, root, ctx) = vault();
        let path = root.join("README.md");
        fs::write(&path, "# My vault\r\n\r\nWritten by me.\r\n").unwrap();
        crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        let first = fs::read_to_string(&path).unwrap();
        assert!(first.starts_with("# My vault\r\n\r\nWritten by me.\r\n\r\n<!-- cerbo:begin -->\r\n"), "{first:?}");
        let with_notes = format!("{first}\r\nMy notes below.\r\n");
        fs::write(&path, &with_notes).unwrap();
        crate::page::page_create(&ctx, "Bread".to_string()).unwrap();
        let second = fs::read_to_string(&path).unwrap();
        assert!(second.starts_with("# My vault\r\n\r\nWritten by me.\r\n\r\n<!-- cerbo:begin -->\r\n"));
        assert!(second.ends_with("<!-- cerbo:end -->\r\n\r\nMy notes below.\r\n"), "{second:?}");
        assert!(second.contains("[Bread]"));
    }

    #[test]
    fn broken_readme_does_not_stop_a_create_or_the_agents_file() {
        let (_tmp, root, ctx) = vault();
        let broken = format!("mine\n{BEGIN}\nno end\n");
        fs::write(root.join("README.md"), &broken).unwrap();
        crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(), broken);
        let warnings = refresh(&root);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("README.md"), "{warnings:?}");
        assert!(fs::read_to_string(root.join("AGENTS.md")).unwrap().contains(BEGIN));
    }

    // ── 4.3 AGENTS block ─────────────────────────────────────────

    #[test]
    fn agents_block_tells_layout_links_tools_and_commits() {
        for needle in [
            "cerbo.toml",
            "vault/<uuid>/",
            "page.md",
            "meta.ttl",
            "annotations.ttl",
            "trash/",
            "cerbo:///<uuid>",
            "`cerbo` command line tool",
            "MCP",
            "Cerbo-*",
            "man cerbo",
            "COMMIT MESSAGES",
        ] {
            assert!(AGENTS_BLOCK.contains(needle), "missing {needle}");
        }
        assert!(!AGENTS_BLOCK.contains(BEGIN) && !AGENTS_BLOCK.contains(END));
    }

    #[test]
    fn init_writes_both_guide_files() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("Fresh");
        crate::vault::vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
        assert_eq!(agents, format!("{BEGIN}\n{AGENTS_BLOCK}{END}\n"));
        let readme = fs::read_to_string(root.join("README.md")).unwrap();
        assert!(readme.starts_with(&format!("{BEGIN}\n# Fresh\n")), "{readme}");
        assert!(readme.ends_with(&format!("{END}\n")));
        // Re-running init writes nothing new.
        let (_, writes) = crate::fsio::audit::recording(|| {
            crate::vault::vault_init(&tmp.path().join("cache"), &root, false).unwrap()
        });
        assert!(!writes.iter().any(|w| w.ends_with("README.md") || w.ends_with("AGENTS.md")), "{writes:?}");
    }

    #[test]
    fn a_given_name_heads_a_new_readme_block_and_the_folder_name_is_the_fallback() {
        let tmp = TempDir::new().unwrap();
        // Design D3: the registry name heads the block when first written.
        let named = tmp.path().join("some-folder");
        fs::create_dir_all(layout::objects_dir(&named)).unwrap();
        refresh_readme_named(&named, Some("Brain_dump")).unwrap();
        let readme = fs::read_to_string(named.join("README.md")).unwrap();
        assert!(readme.starts_with(&format!("{BEGIN}\n# Brain\\_dump\n")), "{readme}");
        // Once written, the heading stays, whatever name is given later.
        refresh_readme_named(&named, Some("Other")).unwrap();
        assert!(fs::read_to_string(named.join("README.md")).unwrap().contains("# Brain\\_dump\n"));
        // No name: the folder name (`cerbo init` in a folder of the user's choice).
        let plain = tmp.path().join("Plain");
        fs::create_dir_all(layout::objects_dir(&plain)).unwrap();
        refresh_readme_named(&plain, None).unwrap();
        assert!(fs::read_to_string(plain.join("README.md")).unwrap().starts_with(&format!("{BEGIN}\n# Plain\n")));
    }

    #[test]
    fn a_folder_named_by_the_vault_id_never_names_the_vault() {
        // An id-named storage folder of earlier builds (spec `vault-storage`).
        let tmp = TempDir::new().unwrap();
        let id = crate::vault_identity::new_id();
        let root = tmp.path().join(&id);
        fs::create_dir_all(layout::objects_dir(&root)).unwrap();
        crate::vault_identity::write(&root, &id).unwrap();
        refresh_readme(&root).unwrap();
        let readme = fs::read_to_string(root.join("README.md")).unwrap();
        assert!(readme.starts_with(&format!("{BEGIN}\n# Cerbo vault\n")), "{readme}");
        assert!(!readme.contains(&id), "{readme}");
    }

    #[test]
    fn an_outdated_agents_block_is_replaced_and_user_text_kept() {
        let (_tmp, root, _ctx) = vault();
        let path = root.join("AGENTS.md");
        fs::write(&path, format!("Project rules.\n\n{BEGIN}\nold guide\n{END}\n")).unwrap();
        assert!(refresh_agents(&root).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("Project rules.\n\n{BEGIN}\n{AGENTS_BLOCK}{END}\n"));
        assert!(!refresh_agents(&root).unwrap());
    }

    /// After a Cerbo upgrade, opening a vault that nothing else changed
    /// replaces its stale AGENTS block, and leaves the README alone.
    #[test]
    fn opening_a_vault_replaces_a_stale_agents_block() {
        let (_tmp, root, _ctx) = vault();
        let agents = root.join("AGENTS.md");
        fs::write(&agents, format!("Rules.\n\n{BEGIN}\nguide of an older Cerbo\n{END}\n")).unwrap();
        let readme = root.join("README.md");
        let readme_before = fs::read(&readme).ok();
        assert_eq!(refresh_on_open(&root), None);
        assert_eq!(fs::read_to_string(&agents).unwrap(), format!("Rules.\n\n{BEGIN}\n{AGENTS_BLOCK}{END}\n"));
        assert_eq!(fs::read(&readme).ok(), readme_before);

        // Up to date: not written again.
        let mtime = fs::metadata(&agents).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(refresh_on_open(&root), None);
        assert_eq!(fs::metadata(&agents).unwrap().modified().unwrap(), mtime);
    }

    #[test]
    fn opening_reports_broken_agents_markers_and_skips_other_folders() {
        let (tmp, root, _ctx) = vault();
        fs::write(root.join("AGENTS.md"), format!("{BEGIN}\nno end\n")).unwrap();
        let warning = refresh_on_open(&root).expect("broken markers are reported");
        assert!(warning.contains("AGENTS.md"), "{warning}");

        let plain = tmp.path().join("plain");
        fs::create_dir_all(&plain).unwrap();
        assert_eq!(refresh_on_open(&plain), None);
        assert!(!plain.join("AGENTS.md").exists());
    }

    // ── 4.4 guide files are not objects ──────────────────────────

    #[test]
    fn guide_files_are_not_pages() {
        let (_tmp, root, ctx) = vault();
        crate::page::page_create(&ctx, "Shopping".to_string()).unwrap();
        assert!(root.join("README.md").exists() && root.join("AGENTS.md").exists());
        let pages = crate::page::page_list(&ctx).unwrap();
        assert_eq!(pages.len(), 1);
        let objects = crate::vault::list_vault_objects(&ctx, &root).unwrap();
        assert_eq!(objects.len(), 1);
    }
}
