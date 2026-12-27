mod agent;
mod credentials;
mod daemon;

use cerbo_core::CerboContext;
use cerbo_core::context::CoreContext;
use cerbo_core::rpc::Call;
use clap::{Parser, Subcommand};
use serde::Serialize;

/// `cerbo folder list`: folders as `name/`, pages as `Title  <uuid>`, other
/// objects as `Title [Type]  <uuid>`.
fn print_tree(nodes: &[cerbo_core::tree::TreeNode], depth: usize) {
    use cerbo_core::tree::TreeNode;
    let indent = "  ".repeat(depth);
    for node in nodes {
        match node {
            TreeNode::Folder { name, children, .. } => {
                println!("{indent}{name}/");
                print_tree(children, depth + 1);
            }
            TreeNode::Page { uuid, title } => println!("{indent}{title}  {uuid}"),
            TreeNode::Object { uuid, title, object_type } => {
                println!("{indent}{title} [{}]  {uuid}", object_type.as_str())
            }
        }
    }
}

fn print_json<T: Serialize>(value: &T) {
    println!("{}", serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string()));
}

fn print_json_success(message: &str) {
    println!("{}", serde_json::json!({"success": true, "message": message}));
}

fn print_json_error(message: &str) {
    println!("{}", serde_json::json!({"error": true, "message": message}));
}

// Print pages in the template specified by the user:
// Pages in "Vault Name" (<vault_uuid>):
// <uuid>: Page Title
fn print_pages_template(
    global_ctx: &CerboContext,
    eff_ctx: &CerboContext,
    pages: &[cerbo_core::page::PageMeta],
) -> Result<(), String> {
    use cerbo_core::vault;

    // Identify which vault we're displaying by matching eff_ctx.config_dir against registry.
    let reg = vault::vault_list(global_ctx)?;
    let vault_path = vault_root_of(eff_ctx);
    let matched = reg.vaults.iter().find(|v| {
        std::fs::canonicalize(&v.path).ok()
            == std::fs::canonicalize(vault_path).ok()
    });

    let (vault_name, vault_id) = if let Some(v) = matched {
        (v.name.clone(), v.id.clone())
    } else {
        // Unregistered vault: use directory name as display name
        let name = vault_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "(unknown)".to_string());
        (name, "<unregistered>".to_string())
    };

    println!("Pages in \"{}\" ({}):", vault_name, vault_id);
    for p in pages {
        match &p.virtual_path {
            Some(path) => println!("{}: {} [{}]", p.uuid, p.title, path),
            None => println!("{}: {}", p.uuid, p.title),
        }
    }

    Ok(())
}

// Print vaults in a compact template similar to pages. Shows (current) next to the
// vault name when it is the active vault, and (auto) for auto-registered vaults.
fn print_vaults_template(ctx: &CerboContext, vaults_file: &cerbo_core::vault::VaultsFile) -> Result<(), String> {
    use cerbo_core::state;

    let st = state::load_state(ctx)?;
    let active = st.active_vault_id;

    for v in &vaults_file.vaults {
        let auto_marker = if v.is_auto { " (auto)" } else { "" };
        let current_marker = if Some(v.id.clone()) == active { " (current)" } else { "" };
        let missing_marker = if cerbo_core::vault::is_missing(v) { " (missing)" } else { "" };
        println!("{}: {}{}{}{}", v.id, v.name, auto_marker, current_marker, missing_marker);
    }

    Ok(())
}

#[derive(Serialize)]
struct PageJson {
    uuid: String,
    title: String,
}

/// A `cerbo page backlinks` entry: a page, or a view that lists the page.
#[derive(Serialize)]
struct BacklinkJson {
    uuid: String,
    title: String,
    #[serde(rename = "objectType")]
    object_type: String,
}

#[derive(Parser)]
#[command(name = "cerbo")]
#[command(version = env!("CERBO_VERSION"))]
#[command(
    about = "Semantic knowledge management tool for agents and humans",
    long_about = "Cerbo is a local-first markdown wiki: every page is an object stored by UUID \
under vault/, linked with cerbo:///<uuid> and annotated with [Text]{prefix:Type}.\n\n\
Commands find the vault like Git, by walking up from the current directory to a folder \
holding cerbo.toml, so --vault is rarely needed. Most commands take --json for scripting.\n\n\
Full reference: man cerbo"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new vault NAME in ./<slug>.cerbo (cerbo.toml, vault/, trash/, Schema.org and FOAF); without NAME, bring the vault around the current directory up to date
    Init {
        /// Name of the new vault; its folder is <slug>.cerbo in the current directory ("My Notes" -> my-notes.cerbo)
        name: Option<String>,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Convert a vault from the old .cerbo/ layout to the flat layout (cerbo.toml, vault/, trash/); resumes an interrupted run
    Migrate {
        /// The vault folder (default: walk up from the current directory)
        path: Option<String>,
        /// Create a git repository at the vault root when it has none, commit the old layout first, then commit the migration
        #[arg(long)]
        git: bool,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Manage registered vaults (workspaces)
    Vault {
        #[command(subcommand)]
        action: VaultCommands,
    },
    /// Create, read, write, delete pages and list their backlinks
    Page {
        #[command(subcommand)]
        action: PageCommands,
    },
    /// Start, stop and inspect the daemon (cerboid) that owns the vaults
    Daemon {
        #[command(subcommand)]
        action: DaemonCommands,
    },
    /// Run an MCP server on stdin and stdout so an agent CLI can work with one vault
    Mcp {
        /// The vault to expose: a name or ID from `cerbo vault list`, or a vault path
        #[arg(long)]
        vault: String,
        /// Name shown in the change log and approval prompts (default: the MCP client's own name)
        #[arg(long)]
        name: Option<String>,
        /// Connect to this socket (an agent session socket) instead of the daemon's; never starts a daemon. Default: $CERBO_SOCKET
        #[arg(long)]
        socket: Option<std::path::PathBuf>,
    },
    /// Run an agent CLI (OpenCode or Claude Code) on a vault without a window, list and stop agent sessions
    Agent {
        #[command(subcommand)]
        action: AgentCommands,
    },
    /// Answer the changes agents wait to make (vaults set to `approve`) and read the agent change log
    Approvals {
        #[command(subcommand)]
        action: ApprovalCommands,
    },
    /// Resolve an object UUID to its local filesystem path
    Resolve {
        /// UUID of the object
        uuid: String,
        /// Output the result as JSON ({"path"})
        #[arg(long)]
        json: bool,
    },
    /// Show the config dir, cache dir and registered vaults
    Info {
        /// Output the result as JSON ({"config_dir", "cache_dir", "vaults"})
        #[arg(long)]
        json: bool,
    },
    /// Import an ontology file as an Ontology object (rdf:type schema:DefinedTermSet)
    ImportOntology {
        /// URL of the ontology file (e.g. Schema.org or FOAF)
        url: String,
        /// Annotation prefix to register for this ontology (needs --namespace)
        #[arg(long, requires = "namespace")]
        prefix: Option<String>,
        /// Namespace IRI the prefix expands to, e.g. https://example.org/vocab# (needs --prefix)
        #[arg(long, requires = "prefix")]
        namespace: Option<String>,
        /// Output the result as JSON ({"uuid", "url", "prefix", "namespace"})
        #[arg(long)]
        json: bool,
    },
    /// Import an Obsidian or Tolaria vault (a folder of Markdown notes) as pages; the folder is only read
    #[command(group = clap::ArgGroup::new("target").args(["vault", "new"]))]
    ImportVault {
        /// The folder to import (the Obsidian or Tolaria vault)
        dir: std::path::PathBuf,
        /// Source format, when detection fails or guesses wrong: obsidian or tolaria
        #[arg(long, value_name = "FORMAT")]
        from: Option<cerbo_core::vault_import::Format>,
        /// Import into this registered vault (an ID from `cerbo vault list`)
        #[arg(long, value_name = "ID")]
        vault: Option<String>,
        /// Create a new vault in this empty folder (as `cerbo init` does), register it and import into it
        #[arg(long, value_name = "PATH")]
        new: Option<std::path::PathBuf>,
        /// Name of the vault created by --new (default: the source folder name)
        #[arg(long, requires = "new")]
        name: Option<String>,
        /// Import again even though this folder was already imported into the vault (makes a second copy)
        #[arg(long)]
        force: bool,
        /// Print the report without asking for a vault or writing anything
        #[arg(long)]
        dry_run: bool,
        /// Print only the report, as one JSON object
        #[arg(long)]
        json: bool,
    },
    /// Rebuild page metadata (annotations.ttl) and the semantic index of every vault, and report broken links
    Index {
        /// Index only this page (incremental); cannot be combined with --vault
        #[arg(long)]
        page: Option<String>,
        /// Index only this vault: a vault ID, or a vault path (default: every registered vault)
        #[arg(long)]
        vault: Option<String>,
        /// Skip backfilling missing cerbo:slug values
        #[arg(long)]
        no_backfill_slug: bool,
        /// Also embed every page whose content changed and refresh the similarity links
        #[arg(long)]
        embeddings: bool,
        /// Output the statistics as JSON
        #[arg(long)]
        json: bool,
    },
    /// Find pages by their words and by meaning (meaning needs `cerbo index --embeddings` once)
    Search {
        /// What to look for, in any language; in double quotes, an exact string (words mode)
        text: String,
        /// How to rank the pages: hybrid fuses words and meaning, meaning and words use one ranking
        #[arg(long, value_enum, default_value_t = SearchMode::Hybrid)]
        mode: SearchMode,
        #[command(flatten)]
        filters: SearchArgs,
    },
    /// Find the pages closest in meaning to a page (needs `cerbo index --embeddings` once)
    Similar {
        /// UUID of the page
        uuid: String,
        #[command(flatten)]
        filters: SearchArgs,
    },
    /// Run a read-only SPARQL query against the vault's semantic index
    Sparql {
        /// The query, or `-` to read it from stdin
        #[arg(required_unless_present = "file", conflicts_with = "file")]
        query: Option<String>,
        /// Read the query from this file
        #[arg(long)]
        file: Option<std::path::PathBuf>,
        /// Explicit vault path (default: discover from CWD like Git)
        #[arg(long)]
        vault: Option<String>,
        /// Print SPARQL Results JSON (SELECT, ASK) or JSON-LD (CONSTRUCT, DESCRIBE)
        #[arg(long)]
        json: bool,
    },
    /// Work with the folders of the virtual tree: list, create, delete, order, rename
    Folder {
        #[command(subcommand)]
        action: FolderCommands,
    },
    /// Work with views, alternative sidebar trees over the same pages: list, show, create, set, delete
    View {
        /// The vault: a registered vault's ID
        #[arg(long, global = true)]
        vault: Option<String>,
        #[command(subcommand)]
        action: ViewCommands,
    },
    /// Keep the vault in a git repository of its own, rooted at the vault folder
    Git {
        /// The vault: a registered vault's ID, or its path (default: discover from CWD like Git)
        #[arg(long, global = true)]
        vault: Option<String>,
        #[command(subcommand)]
        action: GitCommands,
    },
    /// Build (or rebuild) the human-readable symlink tree at <vault>/cerbo/
    Symlink {
        /// Explicit vault path (default: discover from CWD like Git)
        #[arg(long)]
        vault: Option<String>,
        /// Output the statistics as JSON ({"objects_scanned", "leaves_created", "dirs_created"})
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum GitCommands {
    /// Make the vault a git repository and commit its data (Cerbo-Trigger: init); fetches a vault that is an uninitialised submodule
    Init {
        /// Set `origin` to this URL (https, or SSH like git@host:owner/repo.git)
        #[arg(long)]
        remote: Option<String>,
        /// Output the result as JSON ({"branch", "commit", "remote", "other_files"} or {"submodule_fetched"})
        #[arg(long)]
        json: bool,
    },
    /// Show the remote origin, or set it to URL (https or SSH; URLs with a password or token are refused); nothing is pushed
    Remote {
        /// The new URL of origin; without it, origin is shown
        url: Option<String>,
        /// Output as JSON ({"remote"} when showing, {"remote", "changed"} when setting)
        #[arg(long)]
        json: bool,
    },
    /// Show uncommitted changes as Cerbo objects (created, edited, renamed, moved, retyped, annotated, trashed, restored, deleted)
    Status {
        /// Output as JSON ({"clean", "objects": [{"uuid", "kind", "title", "changes", "previous_title"?}], "files": [{"path", "change"}], "other_files": [{"path"}]})
        #[arg(long)]
        json: bool,
    },
    /// Commit every uncommitted change to vault data (Cerbo-Trigger: user); subject and trailers are built by Cerbo
    Commit {
        /// The message body, between the subject and the trailers (lines starting with Cerbo- or Co-authored-by: are removed)
        #[arg(short = 'm', long = "message", value_name = "BODY")]
        body: Option<String>,
        /// Output as JSON ({"committed": false} or {"committed": true, "commit", "branch", "subject", "message", "objects", "files", "other_files"})
        #[arg(long)]
        json: bool,
    },
    /// Show the vault's history with the Cerbo objects each commit changed
    Log {
        /// Only commits that changed this object (its UUID)
        #[arg(long, value_name = "UUID")]
        object: Option<String>,
        /// Show at most this many commits
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u64).range(1..))]
        limit: u64,
        /// Output as JSON ([{"commit", "parents", "author", "email", "time", "date", "subject", "body"?, "trailers": {"format"?, "trigger"?, "objects", "files", "resolved"?, "co_authors"?}}])
        #[arg(long)]
        json: bool,
    },
    /// Sync with origin: fetch, merge (fast-forward when possible), push; refused while there are uncommitted changes
    Sync {
        /// Output as JSON ({"status": "merged", "outcome", "head", "remote_commits", "merge_commit"?, "needs_push", "pushed"?, "retried"} or {"status": "conflicts", "conflicts": [...]})
        #[arg(long)]
        json: bool,
    },
    /// Resolve a conflict of a sync that stopped on conflicts: keep ours, take theirs, or give new page text
    Resolve {
        /// The conflicted object's UUID (or the path of a vault file outside the objects)
        object: String,
        /// Keep this machine's side (ours) or take the remote's (theirs)
        #[arg(value_parser = ["ours", "theirs"], required_unless_present = "content", conflicts_with = "content")]
        resolution: Option<String>,
        /// Resolve a text conflict with the text of FILE ("-" reads standard input)
        #[arg(long, value_name = "FILE")]
        content: Option<String>,
        /// Only the conflict of this kind, when the object has several
        #[arg(long, value_parser = ["text", "title", "property", "deleted"])]
        kind: Option<String>,
        /// Output as JSON ({"resolved", "remaining", "sync"?})
        #[arg(long)]
        json: bool,
    },
    /// Abort a sync that stopped on conflicts: the vault goes back to how it was before sync started
    Abort {
        /// Output as JSON ({"branch", "head"})
        #[arg(long)]
        json: bool,
    },
    /// Merge driver for meta.ttl and annotations.ttl: merge BASE, OURS and THEIRS as sets of triples into OURS
    MergeTtl {
        /// The common ancestor (git's %O)
        base: std::path::PathBuf,
        /// This side (git's %A); the merged file is written here
        ours: std::path::PathBuf,
        /// The other side (git's %B)
        theirs: std::path::PathBuf,
    },
    /// Forget the user name and token stored for a git host; the next push or fetch asks again
    Logout {
        /// The host, like forge.example (or the remote's https:// URL)
        host: String,
        /// Output as JSON ({"host", "removed"})
        #[arg(long)]
        json: bool,
    },
}

/// `cerbo git commit`: through the daemon when it runs and serves the vault
/// (its write queue and agent journal), else on the files. Answers the same
/// JSON either way: `{"committed": false, ...}` or the commit report with
/// `"committed": true`.
fn git_commit(ctx: &CerboContext, root: &std::path::Path, body: Option<String>) -> Result<serde_json::Value, String> {
    use cerbo_core::git;
    if let Some(answer) =
        daemon::vault_call(ctx, root, |v| cerbo_core::rpc::Call::GitCommit { vault: v, body: body.clone(), exit: false, expected: None, deadline_ms: None })
    {
        return answer;
    }
    let journal = match cerbo_core::vault_identity::read(root) {
        Ok(Some(id)) => Some(git::journal::journal_path(&ctx.cache_dir, &id)),
        _ => None,
    };
    let fallback = git::cerbo_identity(&ctx.config_dir);
    let request = git::CommitRequest {
        trigger: git::Trigger::User,
        body: body.as_deref(),
        journal: journal.as_deref(),
        fallback_identity: fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str())),
        deadline: None,
    };
    match git::commit(root, &request)? {
        git::CommitOutcome::NothingToCommit { other_files } => {
            Ok(serde_json::json!({ "committed": false, "other_files": other_files }))
        }
        git::CommitOutcome::Committed(report) => {
            let mut value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
            value["committed"] = serde_json::Value::Bool(true);
            Ok(value)
        }
    }
}

/// `cerbo vault clone`: clone, download the attachments, register (spec
/// `vault-git`, "Add a vault by cloning"). An old-layout repository is kept
/// and not registered; the output points at `cerbo migrate --git`.
/// Without `path` the clone goes into the vault storage, `<storage>/<id>`
/// (spec `vault-storage`, "Clone into storage").
fn vault_clone(ctx: &CerboContext, url: &str, path: Option<&str>, name: Option<String>, json: bool) -> Result<(), String> {
    use cerbo_core::git::{self, CloneOptions, CloneOutcome};
    let mut creds = credentials::cli_credentials();
    let options = CloneOptions { name, init_empty: true, register_old_layout: false, progress: None };
    let outcome = match path {
        Some(path) => git::clone_vault(ctx, url, std::path::Path::new(path), &options, &mut creds),
        None => git::clone_vault_to_storage(ctx, url, &options, &mut creds),
    };
    for note in creds.notes() {
        eprintln!("Note: {note}");
    }
    let shown_url = git::redact_credentials(url.trim());
    // A repository not named `<slug>.cerbo.git` still clones (spec
    // `vault-folder-name`, "Warning for a repository without the suffix").
    let warning = cerbo_core::vault_folder::url_warning(url);
    if let (Some(warning), false) = (&warning, json) {
        eprintln!("Warning: {warning}");
    }
    match outcome.map_err(String::from)? {
        CloneOutcome::Cloned { vault, initialised, lfs, .. } => {
            if let Some(error) = &lfs.error
                && !lfs.not_downloaded.is_empty()
            {
                eprintln!(
                    "Warning: {} attachment(s) not downloaded ({error}); the next sync downloads them",
                    lfs.not_downloaded.len()
                );
            }
            if json {
                print_json(&serde_json::json!({
                    "outcome": "cloned",
                    "id": vault.id,
                    "name": vault.name,
                    "path": vault.path.to_string_lossy(),
                    "initialised": initialised,
                    "not_downloaded": lfs.not_downloaded,
                    "warning": warning,
                }));
            } else {
                if initialised {
                    println!(
                        "The repository {shown_url} is empty: initialised a new vault in {}; the changes are not committed yet (cerbo git commit)",
                        vault.path.display()
                    );
                } else {
                    println!("Cloned {shown_url} into {}", vault.path.display());
                }
                println!("{}: {}", vault.id, vault.name);
            }
        }
        CloneOutcome::OldLayout { path, .. } => {
            let migrate = format!("cerbo migrate --git {}", path.display());
            if json {
                print_json(&serde_json::json!({
                    "outcome": "old_layout",
                    "path": path.to_string_lossy(),
                    "migrate": migrate,
                    "warning": warning,
                }));
            } else {
                println!("Cloned {shown_url} into {}", path.display());
                println!(
                    "It holds a vault in the old layout (.cerbo/), so it was kept but not registered. Migrate it with:\n  {migrate}\nthen register it with: cerbo vault add NAME {}; the next sync pushes the migration commit",
                    path.display()
                );
            }
        }
        CloneOutcome::EmptyRepository => unreachable!("the CLI initialises an empty repository"),
    }
    Ok(())
}

/// Print `why` (as `{"error": ...}` with `--json`) and exit 1.
fn exit_with_error(why: &str, json: bool) -> ! {
    if json {
        print_json_error(why);
    } else {
        eprintln!("Error: {why}");
    }
    std::process::exit(1);
}

/// `cerbo vault create NAME [--path PATH]` (spec `vault-storage`, "Create a
/// vault in storage"): a new flat vault in `<storage>/<id>`, or in `PATH`.
fn vault_create(ctx: &CerboContext, name: String, path: Option<&std::path::Path>, json: bool) -> Result<(), String> {
    let (vault, init) = cerbo_core::vault::vault_create_named(ctx, name, path, true)?;
    for warning in &init.guide_warnings {
        eprintln!("Warning: {warning}");
    }
    for (bundle, result) in &init.bundled {
        if let Err(e) = result {
            eprintln!("Warning: Failed to bundle {bundle}: {e}");
        }
    }
    if json {
        print_json(&VaultJson {
            id: vault.id,
            name: vault.name,
            path: vault.path.to_string_lossy().to_string(),
            is_auto: vault.is_auto,
            missing: None,
        });
    } else {
        println!("Created vault in {}", vault.path.display());
        let active = cerbo_core::state::load_state(ctx)?.active_vault_id;
        let marker = if active.as_deref() == Some(vault.id.as_str()) { " (current)" } else { "" };
        println!("{}: {}{marker}", vault.id, vault.name);
    }
    Ok(())
}

/// `cerbo vault move VAULT [PATH]` (spec `vault-storage`, "Move a vault"). A
/// running daemon is asked to close the vault first and keeps it closed until
/// the move ends; this is done even with `CERBO_NO_DAEMON`, since moving the
/// folder behind a running daemon's back would break its write queue.
fn vault_move(ctx: &CerboContext, selector: &str, path: Option<&std::path::Path>, json: bool) -> Result<(), String> {
    let paths = daemon::paths(ctx);
    #[cfg(unix)]
    let close = |id: &str, _from: &std::path::Path| cerbo_core::vault_move::close_in_daemon(&paths, id);
    #[cfg(not(unix))]
    let close = |_id: &str, _from: &std::path::Path| {
        let _ = &paths;
        Ok::<(), String>(())
    };
    let (report, name) = match daemon::find_vault_unique(ctx, selector) {
        Ok(vault) => (cerbo_core::vault_move::move_vault(ctx, &vault.id, path, close)?, vault.name),
        // A vault folder that is not registered because it lacks `.cerbo`
        // (spec `vault-storage`, scenario "Rename in place").
        Err(e) => {
            let folder = std::path::Path::new(selector);
            if cerbo_core::layout::detect(folder) != cerbo_core::layout::Layout::Flat {
                return Err(e.to_string());
            }
            cerbo_core::vault_move::move_unregistered(ctx, folder, path, close)?
        }
    };
    let vault = cerbo_core::vault::Vault { id: report.id.clone(), name, path: report.to.clone(), is_auto: false };
    if json {
        let mut value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
        value["name"] = serde_json::Value::String(vault.name);
        print_json(&value);
    } else {
        let how = if report.resumed { "Finished moving" } else { "Moved" };
        println!("{how} {} from {} to {}", vault.name, report.from.display(), report.to.display());
        println!("{}: {}", report.id, vault.name);
    }
    Ok(())
}

/// [`cerbo_core::vault_move::rename_id_folders`], asking a running daemon to
/// close each vault first; what was renamed is said on stderr.
fn rename_id_folders(ctx: &CerboContext) {
    let paths = daemon::paths(ctx);
    #[cfg(unix)]
    let close = |id: &str, _from: &std::path::Path| cerbo_core::vault_move::close_in_daemon(&paths, id);
    #[cfg(not(unix))]
    let close = |_id: &str, _from: &std::path::Path| {
        let _ = &paths;
        Ok::<(), String>(())
    };
    let (renamed, warnings) = cerbo_core::vault_move::rename_id_folders(ctx, close);
    for line in renamed {
        eprintln!("Note: renamed the vault folder {line}");
    }
    for warning in warnings {
        eprintln!("Warning: {warning}");
    }
}

/// After `cerbo migrate`: a vault folder without `.cerbo` is not opened
/// until it is renamed (spec `vault-folder-name`); say how.
fn print_suffix_hint(ctx: &CerboContext, root: &std::path::Path) {
    let name = cerbo_core::vault::registered_name(ctx, root);
    if let Err(why) = cerbo_core::vault_folder::require(root, name.as_deref()) {
        println!("Note: {why}");
    }
}

/// `cerbo vault rename VAULT NAME` (spec `vault-folder-name`, "Rename a
/// vault with its folder"). Like a move, a running daemon is asked to close
/// the vault while its folder is renamed.
fn vault_rename(ctx: &CerboContext, selector: &str, name: &str, json: bool) -> Result<(), String> {
    let vault = daemon::find_vault_unique(ctx, selector).map_err(|e| e.to_string())?;
    let paths = daemon::paths(ctx);
    #[cfg(unix)]
    let close = |id: &str, _from: &std::path::Path| cerbo_core::vault_move::close_in_daemon(&paths, id);
    #[cfg(not(unix))]
    let close = |_id: &str, _from: &std::path::Path| {
        let _ = &paths;
        Ok::<(), String>(())
    };
    let report = cerbo_core::vault_move::rename_vault(ctx, &vault.id, name, close)?;
    if json {
        print_json(&report);
    } else {
        if report.from == report.to {
            println!("Renamed {} to {}; its folder stays {}", report.previous_name, report.name, report.to.display());
        } else {
            println!("Renamed {} to {}, folder {} to {}", report.previous_name, report.name, report.from.display(), report.to.display());
        }
        println!("{}: {}", report.id, report.name);
    }
    Ok(())
}

/// `cerbo git sync`: the network steps run here with the CLI's credentials
/// (stored, `CERBO_GIT_USERNAME`/`CERBO_GIT_TOKEN`, or asked on the terminal);
/// the merge runs through the daemon's write queue when the daemon serves the
/// vault, else on the files.
fn git_sync(ctx: &CerboContext, root: &std::path::Path) -> Result<serde_json::Value, String> {
    use cerbo_core::git::{self, GitError, MergeStep};
    let creds = std::cell::RefCell::new(credentials::cli_credentials());
    let fallback = git::cerbo_identity(&ctx.config_dir);
    let fallback = fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
    let start = std::cell::Cell::new(None::<git::git2::Oid>);
    let report = git::run_sync(
        || {
            start.set(git::open(root)?.sync_precheck()?);
            Ok(())
        },
        || {
            git::fetch::fetch_with(root, &mut creds.borrow_mut())?;
            Ok(())
        },
        || {
            let call = |vault| Call::GitSync { vault, merge_only: true, start: start.get().map(|o| o.to_string()), auth: None, ssh: None };
            if let Some(answer) = daemon::vault_call(ctx, root, call) {
                let value = answer.map_err(GitError::Other)?;
                return serde_json::from_value::<MergeStep>(value)
                    .map_err(|e| GitError::Other(format!("the daemon's answer cannot be read: {e}")));
            }
            let repo = git::open(root)?;
            let auth = repo.remote_url()?.and_then(|url| creds.borrow_mut().lookup(&url));
            repo.merge_remote(start.get(), fallback, auth.as_ref())
        },
        || git::open(root)?.push_with(&mut creds.borrow_mut()),
    );
    for note in creds.borrow().notes() {
        eprintln!("Note: {note}");
    }
    let report = report.map_err(String::from)?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

/// `cerbo git resolve`: through the daemon when it serves the vault, else on
/// the files. When no conflict remains, the sync goes on (merge commit and
/// push); its report is under `"sync"`.
fn git_resolve(
    ctx: &CerboContext,
    root: &std::path::Path,
    object: String,
    resolution: Option<String>,
    content: Option<String>,
    kind: Option<String>,
) -> Result<serde_json::Value, String> {
    use cerbo_core::git::{self, Choice, ConflictKind};
    let kind = match kind.as_deref() {
        None => None,
        Some("text") => Some(ConflictKind::Text),
        Some("title") => Some(ConflictKind::Title),
        Some("property") => Some(ConflictKind::Property),
        Some("deleted") => Some(ConflictKind::Deleted),
        Some(other) => return Err(format!("unknown conflict kind: {other}")),
    };
    let content = match content.as_deref() {
        None => None,
        Some("-") => {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).map_err(|e| format!("cannot read standard input: {e}"))?;
            Some(text)
        }
        Some(file) => Some(std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?),
    };
    let call = |vault| Call::GitResolve {
        vault,
        object: object.clone(),
        resolution: resolution.clone(),
        content: content.clone(),
        kind,
    };
    let mut report = match daemon::vault_call(ctx, root, call) {
        Some(answer) => answer?,
        None => {
            let choice = match (resolution.as_deref(), content.clone()) {
                (_, Some(text)) => Choice::Content(text),
                (Some("theirs"), None) => Choice::Theirs,
                _ => Choice::Ours,
            };
            let report = git::open(root).and_then(|repo| repo.resolve(&object, kind, &choice, None))?;
            serde_json::to_value(&report).map_err(|e| e.to_string())?
        }
    };
    if report["remaining"].as_array().is_some_and(|r| r.is_empty()) {
        report["sync"] = git_sync(ctx, root)?;
    }
    Ok(report)
}

/// `cerbo git abort`: through the daemon when it serves the vault, else on
/// the files.
fn git_abort(ctx: &CerboContext, root: &std::path::Path) -> Result<serde_json::Value, String> {
    if let Some(answer) = daemon::vault_call(ctx, root, |vault| Call::GitAbort { vault }) {
        return answer;
    }
    let report = cerbo_core::git::open(root).and_then(|repo| repo.abort_sync())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

/// `cerbo git remote URL` (spec `vault-git`, "Set the remote"): through the
/// daemon when it runs and serves the vault (its write queue), else on the
/// files. Nothing is fetched or pushed. Answers `{"remote", "changed"}`.
fn git_set_remote(ctx: &CerboContext, root: &std::path::Path, url: &str) -> Result<serde_json::Value, String> {
    use cerbo_core::git;
    if let Some(answer) = daemon::vault_call(ctx, root, |vault| Call::GitRemote { vault, url: url.to_string() }) {
        return answer;
    }
    let change = git::set_remote(root, url)?;
    if change.changed
        && let Ok(Some(id)) = cerbo_core::vault_identity::read(root)
        && let Err(e) = git::fetch::forget_announced(ctx, &id)
    {
        eprintln!("Warning: cannot reset the announced remote head: {e}");
    }
    Ok(serde_json::json!({ "remote": change.remote, "changed": change.changed }))
}

/// `cerbo git merge-ttl BASE OURS THEIRS`, git's merge driver for Cerbo's
/// Turtle files: the triple-level merge is written to OURS. `Ok(true)` when
/// it is clean; `Ok(false)` when single-valued properties conflict (OURS
/// then holds this side's values, and git reports the file as conflicted).
fn git_merge_ttl(base: &std::path::Path, ours: &std::path::Path, theirs: &std::path::Path) -> Result<bool, String> {
    let read = |path: &std::path::Path| std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()));
    let base_text = read(base)?;
    let merged = cerbo_core::git::ttl_merge(
        if base_text.trim().is_empty() { None } else { Some(base_text.as_str()) },
        &read(ours)?,
        &read(theirs)?,
    )?;
    cerbo_core::fsio::write_atomic(ours, merged.text.as_bytes()).map_err(|e| format!("cannot write {}: {e}", ours.display()))?;
    for conflict in &merged.conflicts {
        eprintln!(
            "Conflict: {} {} was changed on both sides (local: {}; remote: {})",
            conflict.subject,
            conflict.predicate,
            conflict.ours.join(", "),
            conflict.theirs.join(", ")
        );
    }
    Ok(merged.is_clean())
}

/// One conflict as a line of text.
fn describe_conflict(conflict: &serde_json::Value) -> String {
    let title = conflict["title"].as_str().unwrap_or_default();
    let object = conflict["object"].as_str().unwrap_or_default();
    let what = match (conflict["kind"].as_str().unwrap_or_default(), conflict["deleted_on"].as_str()) {
        ("deleted", Some("ours")) => {
            "trashed or deleted on this machine, edited on the remote: 'ours' trashes it, 'theirs' keeps the edited page"
                .to_string()
        }
        ("deleted", _) => {
            "edited on this machine, trashed or deleted on the remote: 'ours' keeps the edited page, 'theirs' trashes it"
                .to_string()
        }
        ("title", _) => "title changed differently on both sides".to_string(),
        ("property", _) => "a property changed differently on both sides".to_string(),
        ("text", _) => "text changed on both sides".to_string(),
        (other, _) => other.to_string(),
    };
    let resolved = match conflict["resolved"].as_str() {
        Some(how) => format!(" [resolved: {how}]"),
        None => String::new(),
    };
    format!("{title} ({object}): {what}{resolved}")
}

/// `cerbo git sync` as text. `false` when it stopped on conflicts.
fn print_git_sync(report: &serde_json::Value) -> bool {
    if report["status"] == "conflicts" {
        let conflicts = report["conflicts"].as_array().cloned().unwrap_or_default();
        let open = conflicts.iter().filter(|c| c["resolved"].is_null()).count();
        println!("Sync stopped on {open} conflict(s); nothing was committed or pushed:");
        for conflict in &conflicts {
            println!("  {}", describe_conflict(conflict));
        }
        println!(
            "Resolve each with 'cerbo git resolve UUID ours|theirs' (or --content FILE for text); the last one finishes the sync. Or undo it with 'cerbo git abort'."
        );
        return false;
    }
    let branch = report["branch"].as_str().unwrap_or_default();
    let n = report["remote_commits"].as_u64().unwrap_or(0);
    let short = |v: &serde_json::Value| v.as_str().map(|c| c.get(..7).unwrap_or(c).to_string()).unwrap_or_default();
    match report["outcome"].as_str() {
        Some("fast_forward") => println!("Fast-forwarded {branch} to {} ({n} remote commit(s))", short(&report["head"])),
        Some("merged") => println!("Merged {n} remote commit(s) into {branch}: {}", short(&report["merge_commit"])),
        _ => println!("{branch} has every remote commit"),
    }
    if report["retried"] == true {
        println!("The remote moved on during the push; fetched and merged once more");
    }
    if report["pushed"].is_object() {
        println!("Pushed {branch} to origin ({})", short(&report["pushed"]["commit"]));
    } else {
        println!("Nothing to push");
    }
    if let Some(missing) = report["not_downloaded"].as_array().filter(|m| !m.is_empty()) {
        eprintln!("Warning: {} attachment(s) not downloaded; the next sync retries them", missing.len());
    }
    true
}

/// `cerbo git commit` as text.
fn print_git_commit(report: &serde_json::Value) {
    if report["committed"] == serde_json::Value::Bool(true) {
        let commit = report["commit"].as_str().unwrap_or_default();
        println!(
            "Committed {} on {}: {}",
            commit.get(..7).unwrap_or(commit),
            report["branch"].as_str().unwrap_or_default(),
            report["subject"].as_str().unwrap_or_default()
        );
    } else {
        println!("Nothing to commit");
    }
    for other in report["other_files"].as_array().into_iter().flatten() {
        if let Some(path) = other["path"].as_str() {
            println!("Not vault data, not committed: {path}");
        }
    }
}

/// `cerbo git log` as text: per commit its id, date, author and subject,
/// the body, then the objects and files it changed.
fn print_git_log(entries: &[cerbo_core::git::LogEntry]) {
    for (i, entry) in entries.iter().enumerate() {
        if i > 0 {
            println!();
        }
        // `2026-12-05T10:00:00+00:00` → `2026-12-05 10:00 UTC`.
        let date = entry.date.get(..16).map(|d| format!("{} UTC", d.replacen('T', " ", 1))).unwrap_or_default();
        let short = entry.commit.get(..7).unwrap_or(&entry.commit);
        println!("commit {short}  {date}  {} <{}>", entry.author, entry.email);
        println!("    {}", entry.subject);
        if let Some(body) = &entry.body {
            println!();
            for line in body.lines() {
                println!("    {line}");
            }
        }
        let t = &entry.trailers;
        if !t.objects.is_empty() || !t.files.is_empty() {
            println!();
        }
        for object in &t.objects {
            let was = object.previous_title.as_deref().map(|old| format!(" (was {old:?})")).unwrap_or_default();
            let by = if object.agents.is_empty() { String::new() } else { format!(" by {}", object.agents.join(", ")) };
            println!("    {} {:?} {}: {}{was}{by}", object.kind, object.title, object.uuid, object.changes.join(", "));
        }
        for file in &t.files {
            println!("    file {}: {}", file.path, file.change);
        }
    }
}

/// `cerbo git status` as text: one line per changed object and vault file,
/// then the files that are not vault data.
fn print_git_status(status: &cerbo_core::git::VaultStatus) {
    if status.is_clean() {
        println!("Nothing to commit");
    } else {
        println!("Changes not committed:");
        for object in &status.objects {
            let changes: Vec<&str> = object.changes.iter().map(|c| c.as_str()).collect();
            let was = object
                .previous_title
                .as_deref()
                .map(|old| format!(" (was {old:?})"))
                .unwrap_or_default();
            println!("  {} {:?} {}: {}{was}", object.kind.as_str(), object.title, object.uuid, changes.join(", "));
        }
        for file in &status.files {
            println!("  file {}: {}", file.path, file.change.as_str());
        }
    }
    if !status.other_files.is_empty() {
        println!("Not vault data, never committed:");
        for other in &status.other_files {
            println!("  {}", other.path);
        }
    }
}

/// The folder `cerbo git` works on: `--vault` as a registered ID or a path,
/// else the vault found from the current directory (then the active or only
/// vault). Unlike content commands it accepts a registered folder that holds
/// no vault yet, an uninitialised submodule, so `cerbo git init` can fetch it.
fn git_vault_root(
    ctx: &CerboContext,
    explicit: Option<&str>,
    cwd_vault_id: Option<&str>,
    cwd_vault_root: Option<&std::path::Path>,
) -> Result<std::path::PathBuf, String> {
    if let Some(target) = explicit {
        if let Some(path) = cerbo_core::vault::get_vault_path(ctx, target) {
            return Ok(path);
        }
        let path = std::path::PathBuf::from(target);
        if path.is_dir() {
            return Ok(path);
        }
        return Err(format!("vault not found: {target} (neither a vault ID nor a folder)"));
    }
    resolve_vault_ctx(ctx, None, cwd_vault_id, cwd_vault_root).map(|c| c.config_dir)
}

/// Options shared by `cerbo search` and `cerbo similar`.
#[derive(clap::Args)]
struct SearchArgs {
    /// Return at most this many pages
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..))]
    limit: u64,
    /// Keep only objects with this rdf:type (prefix:Class or IRI; repeat to require several)
    #[arg(long = "type", value_name = "CLASS")]
    types: Vec<String>,
    /// Keep only pages with an annotation of this type (prefix:Type or IRI; repeat to require several)
    #[arg(long, value_name = "TYPE")]
    annotated: Vec<String>,
    /// Explicit vault path (default: discover from CWD like Git)
    #[arg(long)]
    vault: Option<String>,
    /// Print a JSON array of {uuid, title, score}, with section and matched when known
    #[arg(long)]
    json: bool,
}

/// How `cerbo search` ranks pages (spec `hybrid-search`).
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum SearchMode {
    /// The word ranking and the meaning ranking, fused (words alone without embeddings)
    Hybrid,
    /// Closest in meaning only (needs `cerbo index --embeddings` once)
    Meaning,
    /// The word index only; needs no embeddings
    Words,
}

#[derive(Subcommand)]
enum VaultCommands {
    /// List all registered vaults; auto-discovered ones are marked (auto)
    List {
        /// Output a JSON list; each vault has an "is_auto" field
        #[arg(long)]
        json: bool,
    },
    /// Register a vault under a name
    Add {
        /// Display name of the vault
        name: String,
        /// Path to the vault directory (the one containing cerbo.toml)
        path: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Create a new vault, in the vault storage (<storage>/<slug>.cerbo) unless --path is given, and register it under NAME
    Create {
        /// Display name of the vault
        name: String,
        /// Create the vault in this folder (missing or empty, ending in .cerbo) instead of the vault storage
        #[arg(long)]
        path: Option<std::path::PathBuf>,
        /// Output the result as JSON ({"id", "name", "path", "is_auto"})
        #[arg(long)]
        json: bool,
    },
    /// Add a vault by cloning its git repository (https or a local path) into PATH, a missing or empty folder, or into the vault storage, and register it
    Clone {
        /// The repository URL (https://… or SSH like git@host:owner/repo.git) or a local repository path
        url: String,
        /// The folder to clone into: missing or empty, ending in .cerbo (default: <storage>/<slug>.cerbo, named after the URL)
        path: Option<String>,
        /// Display name of the vault (default: the URL's last path segment without .git and .cerbo)
        #[arg(long)]
        name: Option<String>,
        /// Output the result as JSON ({"outcome": "cloned", "id", "name", "path", "initialised", "not_downloaded", "warning"} or {"outcome": "old_layout", "path", "migrate", "warning"})
        #[arg(long)]
        json: bool,
    },
    /// Move a vault's folder, with its git repository, to PATH (default: <storage>/<slug>.cerbo) and update the registry; also renames a vault folder that lacks .cerbo; rerun it to finish an interrupted move
    Move {
        /// The vault: an ID or name from `cerbo vault list`, or its path (also a vault folder not registered because it lacks .cerbo)
        vault: String,
        /// The new folder: missing or empty, ending in .cerbo (default: <storage>/<slug>.cerbo)
        path: Option<std::path::PathBuf>,
        /// Output the result as JSON ({"id", "name", "from", "to", "method", "resumed", "active"})
        #[arg(long)]
        json: bool,
    },
    /// Rename a vault: its registry name, its README heading and its folder (<new slug>.cerbo, same parent folder)
    Rename {
        /// The vault: an ID or name from `cerbo vault list`, or its path
        vault: String,
        /// The new name
        name: String,
        /// Output the result as JSON ({"id", "name", "previousName", "from", "to"})
        #[arg(long)]
        json: bool,
    },
    /// Print the folder of a registered vault
    Path {
        /// The vault: an ID or name from `cerbo vault list`, or its path
        vault: String,
        /// Output the result as JSON ({"id", "name", "path"})
        #[arg(long)]
        json: bool,
    },
    /// Remove a vault from the registry (manual or auto), or with --missing every vault whose folder is gone; files are kept
    Remove {
        /// Vault ID or name from `cerbo vault list`, or its path
        #[arg(required_unless_present = "missing", conflicts_with = "missing")]
        vault: Option<String>,
        /// Remove every registered vault whose folder no longer exists
        #[arg(long)]
        missing: bool,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Set the active vault, used when no vault is found around the current directory
    Active {
        /// Vault ID, as shown by `cerbo vault list`
        id: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Promote an auto-registered vault to the manual registry
    Approve {
        /// Vault ID, as shown by `cerbo vault list`
        id: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show or set what agents may do in a vault: read (default), auto or approve; and their host access (files outside the vault)
    Agent {
        /// The vault: an ID or name from `cerbo vault list`, or its path
        vault: String,
        /// read: agents only read. auto: their changes apply at once. approve: each change waits for you. Omit to print the current level.
        /// `host [on|off]` prints or sets host access; `host-path add|remove <PATH> [--write]` edits the allowed paths
        #[arg(num_args = 0.., value_name = "LEVEL | host [on|off] | host-path add|remove PATH")]
        rest: Vec<String>,
        /// With `host-path add`: let agents write below the path, not only read
        #[arg(long)]
        write: bool,
        /// Output the result as JSON ({"vault", "name", "agent"}; with `host`: {"vault", "name", "host"})
        #[arg(long)]
        json: bool,
    },
}

/// The agent CLIs `cerbo agent run` can use.
#[derive(Clone, Copy, clap::ValueEnum)]
enum AgentArg {
    Opencode,
    Claude,
    /// Agilo, the agent built into Cerbo (needs its settings, see the agent panel)
    Agilo,
    /// Codex through the ACP adapter `codex-acp`
    Codex,
    /// Google Antigravity through `agy acp`
    Antigravity,
}

#[derive(Subcommand)]
enum AgentCommands {
    /// Start a session on a vault, send the prompt, wait for the turn to end and print the agent's answer.
    /// Exit status: 0 success, 1 failure (agent missing or not signed in, crash, error), 3 a change or tool
    /// the agent asked for was rejected (by a person or by the approval deadline), 4 --timeout ran out
    Run {
        /// The vault: an ID or name from `cerbo vault list`, or its path
        #[arg(long)]
        vault: String,
        /// Which agent CLI to run
        #[arg(long, value_enum, default_value = "opencode")]
        agent: AgentArg,
        /// Print the whole transcript as JSON ({"session", "exit_code", "stop_reason", "rejected", "text", "events"})
        #[arg(long)]
        json: bool,
        /// Cancel the turn and exit 4 after this many seconds (default: no limit)
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
        /// What the agent should do
        prompt: String,
    },
    /// List the running agent sessions with vault, agent and state
    List {
        /// Also show ended and failed sessions
        #[arg(long)]
        all: bool,
        /// Output a JSON array
        #[arg(long)]
        json: bool,
    },
    /// End an agent session: its waiting approvals are rejected and its agent process stops
    Stop {
        /// The session id from `cerbo agent list`, or the start of it
        session: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show or set the settings of Agilo, the built-in agent (an OpenAI-compatible API).
    /// Without options it prints them; the API key is never printed
    Agilo {
        /// The API's base URL, e.g. https://api.openai.com/v1 or http://localhost:11434/v1
        #[arg(long)]
        base_url: Option<String>,
        /// The model name the API knows
        #[arg(long)]
        model: Option<String>,
        /// Read the API key from the first line of standard input
        #[arg(long, conflicts_with = "clear_key")]
        api_key_stdin: bool,
        /// Remove the stored API key (for a local server that needs none)
        #[arg(long)]
        clear_key: bool,
        /// Output the settings as JSON ({"base_url", "model", "has_key", "configured"})
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum DaemonCommands {
    /// Start cerboid in the background (nothing happens if it already runs)
    Start {
        /// Output the result as JSON ({"running", "started", "pid", "socket"})
        #[arg(long)]
        json: bool,
    },
    /// Stop cerboid after it finishes the writes it has queued
    Stop {
        /// Output the result as JSON ({"running", "stopped"})
        #[arg(long)]
        json: bool,
    },
    /// Show whether cerboid runs, its process, memory and the vaults it serves; exits 1 when it does not run
    Status {
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ApprovalCommands {
    /// List the pending requests with what each would change
    List {
        /// Only this vault (ID, name or path)
        #[arg(long)]
        vault: Option<String>,
        /// Output a JSON array
        #[arg(long)]
        json: bool,
    },
    /// Approve a pending request; the agent's change is applied
    Approve {
        /// Request number, as shown by `cerbo approvals list`
        id: u64,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Reject a pending request; the vault stays unchanged and the agent is told
    Reject {
        /// Request number, as shown by `cerbo approvals list`
        id: u64,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show the changes agents made to a vault, newest last
    Log {
        /// The vault: an ID or name from `cerbo vault list`, or its path
        vault: String,
        /// Show at most this many entries
        #[arg(long, default_value_t = 50)]
        limit: usize,
        /// Output a JSON array of {time, vault, page, agent, action, approved}
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum FolderCommands {
    /// Print the sidebar tree in its stored order: folders as `name/`, pages as `Title  <uuid>`, two spaces per level
    List {
        /// Print nested {"kind": "folder", "name", "path", "pinned", "children"} and {"kind": "page", "uuid", "title"}
        #[arg(long)]
        json: bool,
    },
    /// Create an empty folder; it stays in the tree until deleted (pinned in the "All notes" view)
    Create {
        /// Folder path, e.g. projects/2026 (no leading or trailing slash, no . or .. segments)
        path: String,
        /// Output the result as JSON ({"path"})
        #[arg(long)]
        json: bool,
    },
    /// Delete an empty folder; refused while any page lives in it
    Delete {
        /// Folder path, e.g. inbox
        path: String,
        /// Output the result as JSON ({"path"})
        #[arg(long)]
        json: bool,
    },
    /// Set the order of a folder's children: FOLDER then ENTRY..., or --root then ENTRY...; an entry is a page UUID or a child folder name
    Order {
        /// Order the children of the root instead of a folder
        #[arg(long)]
        root: bool,
        /// The folder (unless --root), then its children in the wanted order
        #[arg(required = true, num_args = 1.., value_name = "FOLDER|ENTRY")]
        args: Vec<String>,
        /// Output the result as JSON ({"folder", "entries"}; folder is "" for the root)
        #[arg(long)]
        json: bool,
    },
    /// Replace the folder prefix OLD with NEW on every page whose virtual path is OLD or starts with OLD/
    Rename {
        /// Current folder path, e.g. notes
        old: String,
        /// New folder path, e.g. archive/notes
        new: String,
        /// Output the result as JSON ({"from", "to", "pages", "failed"})
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ViewCommands {
    /// List the views of the vault, one `Title  <uuid>` per line
    List {
        /// Print a JSON array of {"uuid", "title"}
        #[arg(long)]
        json: bool,
    },
    /// Print a view's tree: folders as `name/`, pages as `Title  <uuid>`, queries as `? name`
    Show {
        /// The view's UUID
        uuid: String,
        /// Print the resolved tree as JSON
        #[arg(long)]
        json: bool,
    },
    /// Create a view; the tree is a JSON array of nodes read from --tree (a file, or - for stdin), empty when absent
    Create {
        /// The view's title
        title: String,
        /// JSON array of {"kind": "folder"|"object"|"query", ...} nodes; a file path or - for stdin
        #[arg(long, value_name = "FILE")]
        tree: Option<String>,
        /// Output the result as JSON ({"uuid"})
        #[arg(long)]
        json: bool,
    },
    /// Replace a view's whole tree (--tree) and/or rename it (--title)
    Set {
        /// The view's UUID
        uuid: String,
        /// The new title
        #[arg(long)]
        title: Option<String>,
        /// JSON array of nodes; a file path or - for stdin. Without it the tree is left as it is
        #[arg(long, value_name = "FILE")]
        tree: Option<String>,
        /// Output the result as JSON ({"uuid"})
        #[arg(long)]
        json: bool,
    },
    /// Move a view to the trash; its pages are not touched
    Delete {
        /// The view's UUID
        uuid: String,
        /// Output the result as JSON ({"uuid"})
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum PageCommands {
    /// List all pages of the vault: a header line, then one `<uuid>: <title> [<virtual path>]` per page
    List {
        /// Print a JSON array of {"uuid", "title", "virtualPath"}
        #[arg(long)]
        json: bool,
        /// Vault ID to list pages from. If omitted, the vault is discovered from the current directory
        #[arg(long)]
        vault: Option<String>,
    },
    /// Create a new page and print its UUID
    Create {
        /// Title of the new page
        title: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Print the markdown content of a page
    Read {
        /// UUID of the page
        uuid: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Replace the content of a page; links and annotations are re-extracted
    Write {
        /// UUID of the page
        uuid: String,
        /// The new markdown content (the whole page)
        content: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Move a page to the trash (trash/)
    Delete {
        /// UUID of the page
        uuid: String,
        /// Output the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Set a page's virtual path (its folder in the symlink tree and the desktop sidebar), or clear it with --root
    #[command(group = clap::ArgGroup::new("target").required(true).args(["path", "root"]))]
    Move {
        /// UUID of the page
        uuid: String,
        /// The new folder path, e.g. notes/rust (no leading or trailing slash, no . or .. segments)
        path: Option<String>,
        /// Move the page to the root: remove its virtual path
        #[arg(long)]
        root: bool,
        /// Output the result as JSON ({"uuid", "virtualPath"}; virtualPath is null at the root)
        #[arg(long)]
        json: bool,
    },
    /// List the pages that link to an object, one per line as `<uuid>: <title>`
    Backlinks {
        /// UUID of the object
        uuid: String,
        /// Print a JSON array of {"uuid", "title"}
        #[arg(long)]
        json: bool,
        /// Vault ID to read from. If omitted, the vault is resolved like other page commands
        #[arg(long)]
        vault: Option<String>,
    },
}

/// The vaults a multi-vault command works on, as (label, root) pairs.
///
/// `--vault` takes a registered vault ID or a vault path. Without it, every
/// registered vault is used; one whose directory is missing is skipped with
/// a warning.
fn vault_targets(
    ctx: &CerboContext,
    explicit: Option<&str>,
) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    use cerbo_core::vault;

    if let Some(target) = explicit {
        if let Some(path) = vault::get_vault_path(ctx, target) {
            return Ok(vec![(target.to_string(), path)]);
        }
        let path = std::path::PathBuf::from(target);
        if cerbo_core::layout::is_vault(&path) {
            return Ok(vec![(path.display().to_string(), path)]);
        }
        if cerbo_core::layout::detect(&path) == cerbo_core::layout::Layout::Old {
            return Err(cerbo_core::layout::needs_migration_message(&path));
        }
        return Err(format!("vault not found: {} (neither a vault ID nor a path containing cerbo.toml)", target));
    }

    let mut targets = Vec::new();
    for v in vault::vault_list(ctx)?.vaults {
        match cerbo_core::layout::require_vault(&v.path) {
            Ok(()) => targets.push((v.id, v.path)),
            Err(why) => eprintln!("Warning: skipping vault {}: {why}", v.id),
        }
    }
    Ok(targets)
}

/// The vault root a resolved page context points into.
/// The nodes of a view from `--tree`: a JSON array in a file, or `-` for stdin;
/// an empty tree when absent.
fn read_view_nodes(source: Option<&str>) -> Result<Vec<cerbo_core::view::ViewNode>, String> {
    let Some(source) = source else {
        return Ok(Vec::new());
    };
    let text = if source == "-" {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).map_err(|e| format!("cannot read stdin: {e}"))?;
        text
    } else {
        std::fs::read_to_string(source).map_err(|e| format!("cannot read {source}: {e}"))?
    };
    serde_json::from_str(&text).map_err(|e| format!("the tree is not a JSON array of view nodes: {e}"))
}

/// Print a resolved view tree, two spaces per level.
fn print_view_nodes(nodes: &[cerbo_core::view::ResolvedNode], depth: usize) {
    use cerbo_core::view::ResolvedNode;
    let pad = "  ".repeat(depth);
    for node in nodes {
        match node {
            ResolvedNode::Folder { name, children } => {
                println!("{pad}{name}/");
                print_view_nodes(children, depth + 1);
            }
            ResolvedNode::Page { uuid, title, missing } => {
                if *missing {
                    println!("{pad}(missing page)  {uuid}");
                } else {
                    println!("{pad}{title}  {uuid}");
                }
            }
            ResolvedNode::Object { uuid, title, object_type } => {
                println!("{pad}{title} [{}]  {uuid}", object_type.as_str())
            }
            ResolvedNode::Query { name, children, total, error } => {
                match error {
                    Some(e) => println!("{pad}? {name}  (error: {e})"),
                    None if *total > children.len() => println!("{pad}? {name}  ({} of {total})", children.len()),
                    None => println!("{pad}? {name}"),
                }
                print_view_nodes(children, depth + 1);
            }
        }
    }
}

fn vault_root_of(vault_ctx: &CerboContext) -> &std::path::Path {
    &vault_ctx.config_dir
}

/// The vault a page context points into, for the semantic index: its
/// `config_dir` is the vault root, and the index lives in the global cache.
fn index_vault_ctx(global_ctx: &CerboContext, vault_ctx: &CerboContext) -> cerbo_core::VaultContext {
    cerbo_core::VaultContext {
        vault_path: vault_root_of(vault_ctx).to_path_buf(),
        global: global_ctx.clone(),
    }
}

/// Report a semantic index build on stderr, so stdout stays machine-readable.
fn print_build_progress(progress: cerbo_core::semantic::BuildProgress) {
    use cerbo_core::semantic::BuildProgress;
    match progress {
        BuildProgress::Started { objects } => {
            eprintln!("Building the semantic index ({} objects)...", objects)
        }
        BuildProgress::Finished { triples, .. } => {
            eprintln!("Semantic index ready ({} triples)", triples)
        }
        BuildProgress::Read { .. } | BuildProgress::Loaded { .. } => {}
    }
}

/// Report embedding progress on stderr, about every tenth of the pages.
fn print_embed_progress(done: usize, total: usize) {
    let step = (total / 10).max(1);
    if done == total || done.is_multiple_of(step) {
        eprintln!("Embedded {} of {} pages", done, total);
    }
}

/// The vaults a full `cerbo index` works on: every registered vault, plus the
/// vault around the current directory should it not be registered. A
/// registered vault whose directory is missing is skipped with a warning.
fn all_index_targets(
    ctx: &CerboContext,
    cwd_vault_root: Option<&std::path::Path>,
) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let mut targets = vault_targets(ctx, None)?;
    if let Some(root) = cwd_vault_root {
        let canonical = std::fs::canonicalize(root).ok();
        if !targets.iter().any(|(_, path)| std::fs::canonicalize(path).ok() == canonical) {
            targets.push((root.display().to_string(), root.to_path_buf()));
        }
    }
    if targets.is_empty() {
        return Err("no vaults to index: register one with `cerbo vault add` or run from inside a vault".to_string());
    }
    Ok(targets)
}

/// The vault `cerbo index --page <uuid>` works on: the vault around the current
/// directory if the object is there, otherwise the registered vault that holds
/// it. Without either, the current vault, which then reports the object as not
/// found.
fn page_index_target(
    ctx: &CerboContext,
    page_uuid: &str,
    cwd_vault_root: Option<&std::path::Path>,
) -> Result<(String, std::path::PathBuf), String> {
    let holds = |root: &std::path::Path| cerbo_core::layout::object_dir(root, page_uuid).is_dir();
    if let Some(root) = cwd_vault_root.filter(|root| holds(root)) {
        return Ok((root.display().to_string(), root.to_path_buf()));
    }
    if let Some(v) = cerbo_core::vault::vault_list(ctx)?.vaults.into_iter().find(|v| holds(&v.path)) {
        return Ok((v.id, v.path));
    }
    match cwd_vault_root {
        Some(root) => Ok((root.display().to_string(), root.to_path_buf())),
        None => Err(format!("Object not found in any vault: {}", page_uuid)),
    }
}

/// What `cerbo index` did in one vault.
#[derive(Default)]
struct IndexRun {
    stats: cerbo_core::metadata_index::IndexStats,
    slugs_backfilled: usize,
    embedded: Option<usize>,
    path_errors: usize,
    collisions: usize,
}

impl IndexRun {
    fn merge(&mut self, other: IndexRun) {
        self.stats.merge(other.stats);
        self.slugs_backfilled += other.slugs_backfilled;
        self.embedded = match (self.embedded, other.embedded) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0) + b.unwrap_or(0)),
        };
        self.path_errors += other.path_errors;
        self.collisions += other.collisions;
    }
}

/// Run `cerbo index` on one vault: the page or the whole vault, slug
/// backfill, embeddings, and the virtual path checks. Warnings go to stderr.
fn index_one_vault(
    vault_ctx: &cerbo_core::VaultContext,
    page: Option<&str>,
    backfill_slugs: bool,
    embedder: Option<&mut dyn cerbo_core::semantic::Embedder>,
    options: cerbo_core::semantic::IndexOptions<'_>,
) -> Result<IndexRun, String> {
    use cerbo_core::metadata_index;

    let mut stats = match page {
        Some(page_uuid) => metadata_index::index_page(vault_ctx, page_uuid, options)?,
        None => metadata_index::index_vault(vault_ctx, options)?,
    };

    // Backfill missing slugs (full index only, unless --no-backfill-slug)
    let slugs_backfilled = if backfill_slugs {
        let backfill = metadata_index::backfill_slugs(vault_ctx)?;
        // A page the index already reported is not reported twice.
        for err in backfill.errors {
            if !stats.errors.iter().any(|e| e.page_uuid == err.page_uuid) {
                stats.errors.push(err);
            }
        }
        backfill.updated
    } else {
        0
    };

    // Embeddings cover the whole vault, also with --page: only pages
    // whose content changed since their last embedding are embedded.
    let embedded = match embedder {
        Some(embedder) => Some(cerbo_core::semantic::refresh_embeddings(vault_ctx, embedder, options)?.embedded),
        None => None,
    };

    // Validate virtual paths and report issues
    let path_errors = metadata_index::validate_virtual_paths(vault_ctx);
    for (uuid, msg) in &path_errors {
        eprintln!("Warning: page {}: {}", uuid, msg);
    }

    // Detect and report collisions
    let collisions = metadata_index::detect_path_collisions(vault_ctx);
    for (path, uuids) in &collisions {
        eprintln!("Warning: symlink collision at {:?}: {:?}", path, uuids);
    }

    Ok(IndexRun { stats, slugs_backfilled, embedded, path_errors: path_errors.len(), collisions: collisions.len() })
}

/// The vault `index`, `sparql`, `search` and `similar` work on: `--vault
/// <path>`, otherwise the vault found from the current directory.
fn path_vault_ctx(
    vault: Option<String>,
    cwd_vault_root: Option<&std::path::Path>,
) -> Result<cerbo_core::VaultContext, String> {
    let root = match (vault, cwd_vault_root) {
        (Some(path), _) => std::path::PathBuf::from(path),
        (None, Some(root)) => root.to_path_buf(),
        (None, None) => {
            return Err("not inside a cerbo vault (or any parent up to mount point); use --vault <path>".to_string())
        }
    };
    let vault = cerbo_core::VaultContext::from_path(root)?;
    finish_interrupted_import(&vault);
    Ok(vault)
}

/// Undo what an interrupted `import-vault` left live in `vault` before a
/// command reads it, unless an import is running into it now. A failure is
/// reported and the command goes on: the next opening tries again.
fn finish_interrupted_import(vault: &cerbo_core::VaultContext) {
    match cerbo_core::vault_import::finish_interrupted_import(vault) {
        Ok(0) => {}
        Ok(n) => eprintln!(
            "Took back {n} object{} left by an interrupted import into {} (they are in the vault trash)",
            if n == 1 { "" } else { "s" },
            vault.vault_path.display()
        ),
        Err(e) => eprintln!(
            "Warning: could not clean up an interrupted import into {}: {e}",
            vault.vault_path.display()
        ),
    }
}

/// What `cerbo search` or `cerbo similar` found: the hits as JSON, and the
/// note of a hybrid search that used only one ranking.
struct Found {
    hits: serde_json::Value,
    note: Option<String>,
}

impl Found {
    fn hits<T: Serialize>(hits: &T) -> Result<Found, String> {
        Ok(Found { hits: serde_json::to_value(hits).map_err(|e| e.to_string())?, note: None })
    }

    /// A daemon answer: a list of hits, or `{hits, note?}` from `search_hybrid`.
    fn from_answer(answer: serde_json::Value) -> Found {
        match answer {
            serde_json::Value::Object(mut object) if object.contains_key("hits") => Found {
                note: object.get("note").and_then(|n| n.as_str()).map(str::to_string),
                hits: object.remove("hits").unwrap_or_default(),
            },
            hits => Found { hits, note: None },
        }
    }
}

/// An error for a search text that is empty, or empty between its double
/// quotes (as the daemon's search tools answer).
fn non_empty_search_text(text: &str) -> Result<(), String> {
    let literal = text.trim().strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    if text.trim().is_empty() || literal.is_some_and(|l| l.trim().is_empty()) {
        return Err("the search text is empty".to_string());
    }
    Ok(())
}

/// Run `cerbo search` or `cerbo similar` and print the pages found: one line
/// per hit (score, UUID, title and the matching section), or with `--json`
/// only the array of hits. A note goes to stderr either way.
fn run_search(
    filters: SearchArgs,
    cwd_vault_root: Option<&std::path::Path>,
    daemon_call: impl FnOnce(String, &SearchArgs) -> Call,
    find: impl FnOnce(
        &cerbo_core::VaultContext,
        &cerbo_core::semantic::SearchOptions,
        &mut dyn cerbo_core::semantic::Embedder,
        cerbo_core::semantic::IndexOptions<'_>,
    ) -> Result<Found, String>,
) -> Result<(), String> {
    let vault_ctx = path_vault_ctx(filters.vault.clone(), cwd_vault_root)?;
    // The daemon, when one runs, holds the index and the model.
    let found = match daemon::vault_call(&vault_ctx.global, &vault_ctx.vault_path, |vault| daemon_call(vault, &filters)) {
        Some(answer) => Found::from_answer(answer?),
        None => {
            let search = cerbo_core::semantic::SearchOptions {
                limit: usize::try_from(filters.limit).unwrap_or(usize::MAX),
                types: filters.types,
                annotated: filters.annotated,
                ..Default::default()
            };
            let options = cerbo_core::semantic::IndexOptions {
                progress: Some(&print_build_progress),
                embed_progress: Some(&print_embed_progress),
                ..Default::default()
            };
            // The model is loaded only once a text has to be embedded.
            let mut embedder = cerbo_core::semantic::default_embedder(&vault_ctx.global.cache_dir);
            find(&vault_ctx, &search, &mut embedder, options)?
        }
    };
    if let Some(note) = &found.note {
        eprintln!("Note: {note}");
    }
    if filters.json {
        print_json(&found.hits);
    } else {
        for hit in found.hits.as_array().into_iter().flatten() {
            let section = hit["section"].as_str().map(|s| format!(" \u{203a} {s}")).unwrap_or_default();
            println!(
                "{:.3}  {}: {}{section}",
                hit["score"].as_f64().unwrap_or_default(),
                hit["uuid"].as_str().unwrap_or_default(),
                hit["title"].as_str().unwrap_or_default()
            );
        }
    }
    Ok(())
}

// ── import-vault ──────────────────────────────────────────────────────────────

const NO_TARGET: &str = "no target vault: pass --vault <ID> or --new <PATH>";

/// Where `cerbo import-vault` writes.
#[derive(Debug)]
enum ImportTarget {
    /// A registered vault.
    Existing(cerbo_core::vault::Vault),
    /// A vault to create, initialise and register, once the plan succeeded.
    New { path: std::path::PathBuf, name: String },
}

/// `~/x` → `$HOME/x`, so a path typed at the prompt works as on a shell line.
fn expand_tilde(input: &str) -> std::path::PathBuf {
    match (input.strip_prefix("~/").or((input == "~").then_some("")), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => std::path::Path::new(&home).join(rest),
        _ => std::path::PathBuf::from(input),
    }
}

/// Ask on `out` (stderr) which vault to import into, reading answers from
/// `input` (stdin): the registered vaults by number, then "Create a new
/// vault", which asks for a path and a name. A wrong number asks again; end of
/// input gives up.
fn prompt_import_target(
    vaults: &[cerbo_core::vault::Vault],
    default_name: &str,
    input: &mut dyn std::io::BufRead,
    out: &mut dyn std::io::Write,
) -> Result<ImportTarget, String> {
    fn ask(question: &str, input: &mut dyn std::io::BufRead, out: &mut dyn std::io::Write) -> Result<String, String> {
        write!(out, "{}", question).and_then(|_| out.flush()).map_err(|e| e.to_string())?;
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) => Err(NO_TARGET.to_string()),
            Ok(_) => Ok(line.trim().to_string()),
            Err(e) => Err(format!("Failed to read the answer: {}", e)),
        }
    }

    let io = |e: std::io::Error| e.to_string();
    writeln!(out, "Import into which vault?").map_err(io)?;
    for (i, v) in vaults.iter().enumerate() {
        writeln!(out, "  {}. {} ({})", i + 1, v.name, v.path.display()).map_err(io)?;
    }
    let create = vaults.len() + 1;
    writeln!(out, "  {}. Create a new vault", create).map_err(io)?;

    let choice = loop {
        let answer = ask(&format!("Choose 1-{}: ", create), input, out)?;
        match answer.parse::<usize>() {
            Ok(n) if (1..=create).contains(&n) => break n,
            _ => writeln!(out, "Enter a number from 1 to {}.", create).map_err(io)?,
        }
    };
    if choice < create {
        return Ok(ImportTarget::Existing(vaults[choice - 1].clone()));
    }

    let path = loop {
        let answer = ask("Folder for the new vault: ", input, out)?;
        if !answer.is_empty() {
            break expand_tilde(&answer);
        }
    };
    let name = ask(&format!("Vault name [{}]: ", default_name), input, out)?;
    let name = if name.is_empty() { default_name.to_string() } else { name };
    Ok(ImportTarget::New { path, name })
}

/// `1536` → `1.5 KB`.
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{:.1} {}", value, UNITS[unit])
}

/// Print the human-readable import report on stdout; warnings go to stderr.
fn print_import_report(report: &cerbo_core::vault_import::ImportReport) {
    let count = |n: usize, word: &str| format!("{} {}{}", n, word, if n == 1 { "" } else { "s" });
    // Canvases are named only when the source has some.
    let canvases = match report.canvases {
        0 => String::new(),
        1 => ", 1 canvas".to_string(),
        n => format!(", {} canvases", n),
    };
    let what = format!(
        "{}{} and {} ({})",
        count(report.pages, "page"),
        canvases,
        count(report.attachments, "attachment"),
        format_bytes(report.attachment_bytes)
    );
    match &report.vault {
        Some(v) if !report.dry_run => {
            let label = match (&v.name, &v.id) {
                (Some(name), Some(id)) => format!("\"{}\" ({})", name, id),
                _ => v.path.clone(),
            };
            println!("Imported {} into {}", what, label);
            println!("Vault: {}", v.path);
        }
        _ => println!("Dry run: would import {}; nothing was written", what),
    }
    println!("Source: {} ({}, {})", report.source, report.format.display_name(), report.format_reason);
    let prefix = report.ontology.prefix.as_deref().map(|p| format!(", prefix {}", p)).unwrap_or_default();
    println!(
        "Ontology: {} ({}{}) <{}>",
        report.ontology.title, report.ontology.uuid, prefix, report.ontology.namespace
    );
    println!(
        "Links rewritten: {}, relations: {}, heading fragments dropped: {}",
        report.links, report.relations, report.dropped_fragments
    );
    if report.recovered > 0 {
        println!("Moved {} objects of an interrupted import to the trash", report.recovered);
    }

    let section = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            println!("{} ({}):", title, lines.len());
            for line in lines {
                // A YAML error spans several lines; keep them under their entry.
                println!("  {}", line.trim_end().replace('\n', "\n    "));
            }
        }
    };
    section("Skipped", report.skipped.clone());
    section("Unreferenced files, imported as attachments", report.unreferenced.clone());
    section(
        "Unresolved links",
        report
            .unresolved
            .iter()
            .map(|u| match &u.property {
                Some(key) => format!("{}: {} (in {})", u.note, u.link, key),
                None => format!("{}: {}", u.note, u.link),
            })
            .collect(),
    );
    section(
        "Ambiguous links",
        report
            .ambiguous
            .iter()
            .map(|a| format!("{}: {} -> {} (candidates: {})", a.note, a.link, a.chosen, a.candidates.join(", ")))
            .collect(),
    );
    section(
        "Renamed slugs",
        report.renamed_slugs.iter().map(|r| format!("{}: {} -> {}", r.note, r.from, r.to)).collect(),
    );
    section(
        "Frontmatter kept as a yaml block",
        report.frontmatter_errors.iter().map(|f| format!("{}: {}", f.note, f.error)).collect(),
    );
    section(
        "Canvas files that are not JSON Canvas",
        report.canvas_errors.iter().map(|c| format!("{}: {}", c.canvas, c.error)).collect(),
    );
    for warning in &report.warnings {
        eprintln!("Warning: {}", warning);
    }
}

/// Fail `cerbo import-vault`: a JSON error object with --json, else stderr.
fn import_vault_fail(json: bool, message: &str) -> ! {
    if json {
        print_json_error(message);
    } else {
        eprintln!("Error: {}", message);
    }
    std::process::exit(1);
}

/// Run `cerbo import-vault`. The order keeps every failure before the first
/// write: target flags are checked, then the plan is built (it only reads the
/// source), then the target is asked for or created, then the import runs.
#[allow(clippy::too_many_arguments)]
fn run_import_vault(
    ctx: &CerboContext,
    dir: &std::path::Path,
    from: Option<cerbo_core::vault_import::Format>,
    vault: Option<String>,
    new: Option<std::path::PathBuf>,
    name: Option<String>,
    force: bool,
    dry_run: bool,
    json: bool,
) -> Result<(), String> {
    use cerbo_core::vault_import::{
        ImportOptions, ReportVault, check_repeat, check_target_outside_source, plan_import, run_import,
    };
    use std::io::IsTerminal;

    // Checked before the (possibly long) scan, so a wrong flag fails at once.
    let mut target = match (vault, new) {
        (Some(id), _) => Some(ImportTarget::Existing(
            cerbo_core::vault::vault_list(ctx)?
                .vaults
                .into_iter()
                .find(|v| v.id == id)
                .ok_or_else(|| format!("Vault not found: {}", id))?,
        )),
        (None, Some(path)) => {
            cerbo_core::vault::check_new_vault_dir(&path)?;
            Some(ImportTarget::New { path, name: String::new() })
        }
        (None, None) if dry_run || std::io::stdin().is_terminal() => None,
        (None, None) => return Err(NO_TARGET.to_string()),
    };

    let plan = plan_import(dir, from)?;
    // A target from the prompt is checked once it is picked, below.
    match &target {
        Some(ImportTarget::Existing(v)) => check_target_outside_source(&plan.source, &v.path)?,
        Some(ImportTarget::New { path, .. }) => check_target_outside_source(&plan.source, path)?,
        None => {}
    }
    if dry_run {
        // The same refusal as the real run, so a dry run does not promise an import.
        if let Some(ImportTarget::Existing(v)) = &target
            && !force
        {
            let vault_ctx = cerbo_core::VaultContext { vault_path: v.path.clone(), global: ctx.clone() };
            check_repeat(&vault_ctx, &plan)?;
        }
        let report = plan.report();
        if json {
            print_json(&report);
        } else {
            print_import_report(&report);
        }
        return Ok(());
    }

    // The default vault name: the source folder's own name.
    let default_name = plan
        .source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Imported vault".to_string());
    if let Some(ImportTarget::New { name: n, .. }) = &mut target {
        *n = name.unwrap_or_else(|| default_name.clone());
    }
    let target = match target {
        Some(target) => target,
        None => {
            let vaults = cerbo_core::vault::vault_list(ctx)?.vaults;
            let stdin = std::io::stdin();
            prompt_import_target(&vaults, &default_name, &mut stdin.lock(), &mut std::io::stderr())?
        }
    };

    let vault = match target {
        ImportTarget::Existing(v) => {
            check_target_outside_source(&plan.source, &v.path)?;
            cerbo_core::layout::require_vault(&v.path)?;
            // Read-only, so a refused repeat import writes nothing at all.
            if !force {
                let vault_ctx = cerbo_core::VaultContext { vault_path: v.path.clone(), global: ctx.clone() };
                check_repeat(&vault_ctx, &plan)?;
            }
            v
        }
        ImportTarget::New { path, name } => {
            check_target_outside_source(&plan.source, &path)?;
            let (v, init) = cerbo_core::vault::vault_create(ctx, &path, name, true)?;
            for (bundle, result) in &init.bundled {
                if let Err(e) = result {
                    eprintln!("Warning: Failed to bundle {}: {}", bundle, e);
                }
            }
            eprintln!("Created vault \"{}\" ({}) in {}", v.name, v.id, v.path.display());
            v
        }
    };

    let vault_ctx = cerbo_core::VaultContext { vault_path: vault.path.clone(), global: ctx.clone() };
    let mut report = run_import(&vault_ctx, &plan, ImportOptions { force })?;
    let path = report.vault.as_ref().map(|v| v.path.clone()).unwrap_or_else(|| vault.path.display().to_string());
    report.vault = Some(ReportVault { id: Some(vault.id), name: Some(vault.name), path });
    if json {
        print_json(&report);
    } else {
        print_import_report(&report);
    }
    Ok(())
}

/// Always returns the XDG global context used for vault registry operations.
fn get_context() -> Result<CerboContext, String> {
    let core = CoreContext::new()?;
    let ctx = CerboContext {
        config_dir: core.config_dir.clone(),
        cache_dir: core.cache_dir.clone(),
    };
    let _ = cerbo_core::migration::migrate_if_needed(&ctx)?;
    if !ctx.config_dir.join("vaults.toml").exists() {
        cerbo_core::config::save_config(&ctx, &cerbo_core::config::Config::default())?;
    }
    if !ctx.config_dir.join("ui.toml").exists() {
        cerbo_core::ui_settings::save_ui_settings(
            &ctx,
            &cerbo_core::ui_settings::UiSettings::default(),
        )?;
    }
    if !ctx.cache_dir.join("state.toml").exists() {
        cerbo_core::state::save_state(&ctx, &cerbo_core::state::State::default())?;
    }
    let _ = cerbo_core::config::load_config(&ctx)?;
    let _ = cerbo_core::ui_settings::load_ui_settings(&ctx)?;
    let _ = cerbo_core::state::load_state(&ctx)?;
    Ok(ctx)
}

/// Resolve which vault context to use for content operations.
///
/// Priority (highest to lowest):
///   1. Explicit `--vault <id>` flag
///   2. CWD-discovered registered vault
///   3. CWD vault root (unregistered — use directly; `main` passes `None`
///      for a copy whose auto-registration was refused, so it falls through)
///   4. Active vault from persisted state
///   5. Single registered vault fallback
///   6. Error
fn resolve_vault_ctx(
    global_ctx: &CerboContext,
    explicit_vault_id: Option<&str>,
    cwd_vault_id: Option<&str>,
    cwd_vault_root: Option<&std::path::Path>,
) -> Result<CerboContext, String> {
    use cerbo_core::vault;
    use cerbo_core::state;

    let make_ctx = |path: std::path::PathBuf| -> Result<CerboContext, String> {
        // Nothing but `cerbo migrate` touches the old layout.
        if cerbo_core::layout::detect(&path) == cerbo_core::layout::Layout::Old {
            return Err(cerbo_core::layout::needs_migration_message(&path));
        }
        // A registered vault that is a submodule nobody fetched yet: say so,
        // and how to fetch it.
        if cerbo_core::layout::detect(&path) == cerbo_core::layout::Layout::None
            && let Ok(cerbo_core::git::GitState::UninitialisedSubmodule { outer, .. }) = cerbo_core::git::detect(&path)
        {
            return Err(cerbo_core::git::GitError::UninitialisedSubmodule { root: path, outer }.to_string());
        }
        // A `cerbo.toml` that does not parse or has no id is an error naming
        // the file, never silently skipped (a missing one is written by the
        // registry on listing).
        cerbo_core::vault_identity::read(&path)?;
        // Every vault folder is `<slug>.cerbo` (spec `vault-folder-name`).
        cerbo_core::vault_folder::require(&path, cerbo_core::vault::registered_name(global_ctx, &path).as_deref())?;
        let vault_ctx = cerbo_core::VaultContext { vault_path: path, global: global_ctx.clone() };
        finish_interrupted_import(&vault_ctx);
        let page_ctx = vault_ctx.page_ctx();
        // A `tree.toml` left at the root by an earlier build becomes the
        // default view object (spec `vault-tree-view`, "No tree.toml").
        match cerbo_core::layout_migration::move_flat_tree_file(&page_ctx) {
            Ok(None) => {}
            Ok(Some(warning)) | Err(warning) => eprintln!("Warning: {warning}"),
        }
        // Ontologies of the old shape keep their vocabulary in `ontology.ttl`
        // (spec `ontology-management`).
        for warning in cerbo_core::ontology::migrate_storage(&page_ctx) {
            eprintln!("Warning: {warning}");
        }
        Ok(page_ctx)
    };

    // 1. Explicit --vault flag
    if let Some(id) = explicit_vault_id {
        let path = vault::get_vault_path(global_ctx, id)
            .ok_or_else(|| format!("vault not found: {}", id))?;
        return make_ctx(path);
    }
    // 2. CWD-discovered registered vault
    if let Some(id) = cwd_vault_id {
        let path = vault::get_vault_path(global_ctx, id)
            .ok_or_else(|| format!("vault not found: {}", id))?;
        return make_ctx(path);
    }
    // 3. CWD vault root even if not registered
    if let Some(root) = cwd_vault_root {
        return make_ctx(root.to_path_buf());
    }
    // 4. Active vault from state
    let st = state::load_state(global_ctx)?;
    if let Some(id) = st.active_vault_id {
        let path = vault::get_vault_path(global_ctx, &id)
            .ok_or_else(|| format!("vault not found: {}", id))?;
        return make_ctx(path);
    }
    // 5. Single registered vault
    let reg = vault::vault_list(global_ctx)?;
    if reg.vaults.len() == 1 {
        return make_ctx(reg.vaults[0].path.clone());
    }
    Err("not a cerbo vault (or any parent up to mount point); use --vault <id> or run from inside a vault".to_string())
}

enum GitInitOutcome {
    Initialised(cerbo_core::git::InitReport),
    SubmoduleFetched,
}

/// `cerbo git init`: fetch an uninitialised submodule, or enable git on the
/// vault. The author is resolved first, so a missing identity changes nothing.
fn git_init(ctx: &CerboContext, root: &std::path::Path, remote: Option<&str>) -> Result<GitInitOutcome, String> {
    use cerbo_core::git;
    if let git::GitState::UninitialisedSubmodule { .. } = git::detect(root)? {
        if remote.is_some() {
            return Err("--remote does not apply: the vault is a submodule, its URL comes from the project's .gitmodules".to_string());
        }
        git::init_submodule(root, None)?;
        return Ok(GitInitOutcome::SubmoduleFetched);
    }
    cerbo_core::layout::require_vault(root)?;
    let fallback = git::cerbo_identity(&ctx.config_dir);
    let author = git::default_identity(root, fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str())))?;
    Ok(GitInitOutcome::Initialised(git::init(root, remote, &author)?))
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let cli = Cli::parse();
    let ctx = get_context()?;

    // Vault folders an earlier build named by their id in the vault storage
    // become `<slug>.cerbo` (spec `vault-storage`, "Vault folder in
    // storage"). The daemon does this itself when it starts.
    if !matches!(cli.command, Commands::Daemon { .. }) {
        rename_id_folders(&ctx);
    }

    // CWD vault discovery — runs once, results propagated to all commands.
    let cwd = std::env::current_dir()
        .map_err(|e| format!("Failed to get current directory: {}", e))?;
    // An old-layout folder stops the walk too: commands that use the current
    // directory then fail with "run cerbo migrate" (see `resolve_vault_ctx`)
    // instead of falling through to the active or only registered vault.
    let cwd_found = cerbo_core::vault::find_vault_root(&cwd);
    let cwd_is_old = matches!(cwd_found, Some((_, cerbo_core::layout::Layout::Old)));
    let cwd_vault_root = cwd_found.map(|(root, _)| root);
    let mut cwd_vault_id = cwd_vault_root
        .as_deref()
        .and_then(|root| cerbo_core::vault::vault_id_from_path(&ctx, root));
    // `cerbo import-vault` picks its target from --vault, --new or the prompt,
    // never from the current directory, and a refused import writes nothing.
    // The daemon, MCP and approval commands never look at the current directory.
    // `cerbo init` makes its own vault, so the one around it is not registered.
    // An old-layout vault is never registered: only `cerbo migrate` touches it.
    // Nor is one in a temporary folder (a test, an agent's scratch dir): it
    // would linger in the list after the folder is cleaned up. Commands run
    // in it still use it (see `resolve_root`).
    let cwd_in_temp = cwd_vault_root
        .as_deref()
        .is_some_and(|root| cerbo_core::vault::is_in_temp(root, &cerbo_core::vault::temp_roots()));
    let registers_cwd_vault = !cwd_is_old && !cwd_in_temp && !matches!(
        cli.command,
        Commands::ImportVault { .. }
            | Commands::Init { .. }
            | Commands::Migrate { .. }
            | Commands::Daemon { .. }
            | Commands::Mcp { .. }
            | Commands::Approvals { .. }
            | Commands::Agent { .. }
    );
    if let (true, Some(root), None) = (registers_cwd_vault, cwd_vault_root.as_ref(), cwd_vault_id.as_ref()) {
        // Silent when it works; a refusal (a copy of a registered vault, a
        // broken `cerbo.toml`) is said once, and the command goes on.
        if let Err(why) = cerbo_core::vault::auto_vault_register(&ctx, root) {
            eprintln!("warning: vault at {} is not registered; run 'cerbo vault add' ({why})", root.display());
        }
        cwd_vault_id = cerbo_core::vault::vault_id_from_path(&ctx, root);
    }
    // The root `resolve_vault_ctx` may use unregistered (its step 3). A vault
    // whose registration was refused although its `cerbo.toml` reads fine (a
    // copy of a registered vault) is skipped there, so resolution falls
    // through to the active vault and the single-vault fallback. A broken
    // `cerbo.toml` or an old-layout folder is kept, so the command fails
    // naming it instead of silently acting on another vault.
    let resolve_root = match (registers_cwd_vault, cwd_vault_root.as_deref(), cwd_vault_id.as_ref()) {
        (true, Some(root), None) if cerbo_core::vault_identity::read(root).is_ok() => None,
        _ => cwd_vault_root.clone(),
    };
    // Registry commands never open the current vault, so they would say
    // nothing about an old-layout folder; say it here.
    if let (true, Some(root), Commands::Vault { .. }) = (cwd_is_old, cwd_vault_root.as_ref(), &cli.command) {
        eprintln!("warning: {}", cerbo_core::layout::needs_migration_message(root));
    }

    match cli.command {
        Commands::Init { name, json } => {
            // With NAME, a new vault in `./<slug>.cerbo/`; without it, the
            // vault around the current directory is brought up to date
            // (spec `vault-init`).
            let (current_dir, init) = match name {
                Some(name) => {
                    if let Some(around) = &cwd_vault_root {
                        exit_with_error(
                            &format!("cannot create a vault inside the vault at {}; run `cerbo init {name:?}` outside it", around.display()),
                            json,
                        );
                    }
                    match cerbo_core::vault::vault_init_named(&ctx.cache_dir, &cwd, &name, true) {
                        Ok(made) => made,
                        Err(why) => exit_with_error(&why, json),
                    }
                }
                None => {
                    let Some(root) = cwd_vault_root.clone() else {
                        exit_with_error("no vault here: run `cerbo init NAME` to create one in ./<name>.cerbo", json);
                    };
                    // Also runs on an already-initialised vault, so an
                    // existing one picks up any newly required ignore rule.
                    let init = cerbo_core::vault::vault_init(&ctx.cache_dir, &root, true)?;
                    (root, init)
                }
            };
            for warning in &init.guide_warnings {
                eprintln!("Warning: {warning}");
            }
            if !init.created {
                if json {
                    print_json_success("Vault already initialized");
                } else {
                    println!("Vault already initialized in {}", current_dir.display());
                }
            } else {
                if !json {
                    for (name, result) in &init.bundled {
                        match result {
                            Ok(uuid) => println!("Bundled {} ontology with UUID: {}", name, uuid),
                            Err(e) => println!("Warning: Failed to bundle {}: {}", name, e),
                        }
                    }
                }
                if json {
                    print_json_success("Vault initialized with bundled ontologies");
                } else {
                    println!("Vault initialized in {}", current_dir.display());
                }
            }
        }
        Commands::Migrate { path, git: true, json } => {
            let root = match path {
                Some(path) => std::path::PathBuf::from(path),
                None => cwd_vault_root.clone().unwrap_or_else(|| cwd.clone()),
            };
            let registered = cerbo_core::vault::vault_id_from_path(&ctx, &root);
            let name = cerbo_core::vault::registered_name(&ctx, &root);
            let fallback = cerbo_core::git::cerbo_identity(&ctx.config_dir);
            let outcome = cerbo_core::git::migrate::migrate_named(
                &ctx.cache_dir,
                &root,
                name.as_deref(),
                || registered.unwrap_or_else(cerbo_core::vault_identity::new_id),
                fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str())),
            );
            match outcome {
                Ok(cerbo_core::git::migrate::GitMigrationOutcome::NothingToMigrate) => {
                    if json {
                        print_json(&serde_json::json!({ "migrated": false, "path": root.to_string_lossy() }));
                    } else {
                        println!("Nothing to migrate: {} already has the flat layout", root.display());
                    }
                }
                Ok(cerbo_core::git::migrate::GitMigrationOutcome::Migrated { report, git }) => {
                    for warning in &report.guide_warnings {
                        eprintln!("Warning: {warning}");
                    }
                    if json {
                        print_json(&serde_json::json!({
                            "migrated": true,
                            "path": root.to_string_lossy(),
                            "id": report.id,
                            "objects": report.objects,
                            "trash": report.trash,
                            "resumed": report.resumed,
                            "git": git,
                        }));
                    } else {
                        if git.repository_created {
                            println!("Created a git repository in {} on {}", root.display(), git.branch);
                        }
                        if let Some(commit) = &git.safety_commit {
                            println!("Committed the old layout: {}", &commit[..commit.len().min(7)]);
                        }
                        println!(
                            "Migrated {} to the flat layout: {} objects in {}/, {} in {}/{}",
                            root.display(),
                            report.objects,
                            cerbo_core::layout::OBJECTS_DIR,
                            report.trash,
                            cerbo_core::layout::TRASH_DIR,
                            if report.resumed { " (finished an interrupted migration)" } else { "" },
                        );
                        if let Some(commit) = &git.migration_commit {
                            println!("Committed the migration: {}", &commit[..commit.len().min(7)]);
                        }
                        print_suffix_hint(&ctx, &root);
                    }
                }
                Ok(cerbo_core::git::migrate::GitMigrationOutcome::Committed(git)) => {
                    if json {
                        print_json(&serde_json::json!({
                            "migrated": false,
                            "path": root.to_string_lossy(),
                            "git": git,
                        }));
                    } else {
                        println!(
                            "{} already has the flat layout; its repository still held the old one",
                            root.display()
                        );
                        if let Some(commit) = &git.migration_commit {
                            println!("Committed the migration: {}", &commit[..commit.len().min(7)]);
                        }
                    }
                }
                Err(why) => {
                    if json {
                        print_json_error(&why);
                    } else {
                        eprintln!("Error: {why}");
                    }
                    std::process::exit(1);
                }
            }
        }
        Commands::Migrate { path, git: false, json } => {
            // An explicit path is taken as it is; otherwise the walk up from
            // the current directory, which stops at an old-layout folder.
            let root = match path {
                Some(path) => std::path::PathBuf::from(path),
                None => cwd_vault_root.clone().unwrap_or_else(|| cwd.clone()),
            };
            // A vault from before vault ids keeps the id it is registered under.
            let registered = cerbo_core::vault::vault_id_from_path(&ctx, &root);
            let name = cerbo_core::vault::registered_name(&ctx, &root);
            let outcome = cerbo_core::layout_migration::migrate_named(&ctx.cache_dir, &root, name.as_deref(), || {
                registered.unwrap_or_else(cerbo_core::vault_identity::new_id)
            });
            match outcome {
                Ok(cerbo_core::layout_migration::Outcome::NothingToMigrate) => {
                    if json {
                        print_json(&serde_json::json!({ "migrated": false, "path": root.to_string_lossy() }));
                    } else {
                        println!("Nothing to migrate: {} already has the flat layout", root.display());
                    }
                }
                Ok(cerbo_core::layout_migration::Outcome::Migrated(report)) => {
                    for warning in &report.guide_warnings {
                        eprintln!("Warning: {warning}");
                    }
                    if json {
                        print_json(&serde_json::json!({
                            "migrated": true,
                            "path": root.to_string_lossy(),
                            "id": report.id,
                            "objects": report.objects,
                            "trash": report.trash,
                            "resumed": report.resumed,
                        }));
                    } else {
                        println!(
                            "Migrated {} to the flat layout: {} objects in {}/, {} in {}/{}",
                            root.display(),
                            report.objects,
                            cerbo_core::layout::OBJECTS_DIR,
                            report.trash,
                            cerbo_core::layout::TRASH_DIR,
                            if report.resumed { " (finished an interrupted migration)" } else { "" },
                        );
                        print_suffix_hint(&ctx, &root);
                    }
                }
                Err(why) => {
                    if json {
                        print_json_error(&why);
                    } else {
                        eprintln!("Error: {why}");
                    }
                    std::process::exit(1);
                }
            }
        }
        Commands::Vault { action } => match action {
            VaultCommands::List { json } => {
                let vaults_file = cerbo_core::vault::vault_list(&ctx)?;
                if json {
                    let vaults_json: Vec<VaultJson> = vaults_file.vaults.into_iter().map(|v| VaultJson {
                        missing: Some(cerbo_core::vault::is_missing(&v)),
                        id: v.id,
                        name: v.name,
                        path: v.path.to_string_lossy().to_string(),
                        is_auto: v.is_auto,
                    }).collect();
                    print_json(&vaults_json);
                } else {
                    // Print compact human-readable vault list
                    print_vaults_template(&ctx, &vaults_file)?;
                }
            }
            VaultCommands::Add { name, path, json } => {
                let vault = cerbo_core::vault::vault_add(&ctx, name, path)?;
                if json {
                    let vault_json = VaultJson {
                        id: vault.id,
                        name: vault.name,
                        path: vault.path.to_string_lossy().to_string(),
                        is_auto: vault.is_auto,
                        missing: None,
                    };
                    print_json(&vault_json);
                } else {
                    // Indicate added vault in compact format
                    let current_id = cerbo_core::state::load_state(&ctx)?.active_vault_id;
                    let mut current_marker = "";
                    if Some(vault.id.clone()) == current_id {
                        current_marker = " (current)";
                    }
                    println!("{}: {}{}", vault.id, vault.name, current_marker);
                }
            }
            VaultCommands::Create { name, path, json } => {
                if let Err(why) = vault_create(&ctx, name, path.as_deref(), json) {
                    exit_with_error(&why, json);
                }
            }
            VaultCommands::Move { vault, path, json } => {
                if let Err(why) = vault_move(&ctx, &vault, path.as_deref(), json) {
                    exit_with_error(&why, json);
                }
            }
            VaultCommands::Rename { vault, name, json } => {
                if let Err(why) = vault_rename(&ctx, &vault, &name, json) {
                    exit_with_error(&why, json);
                }
            }
            VaultCommands::Path { vault, json } => {
                let vault = daemon::find_vault_unique(&ctx, &vault).map_err(|e| e.to_string());
                match vault {
                    Ok(vault) if json => print_json(&serde_json::json!({
                        "id": vault.id,
                        "name": vault.name,
                        "path": vault.path.to_string_lossy(),
                    })),
                    Ok(vault) => println!("{}", vault.path.display()),
                    Err(why) => exit_with_error(&why, json),
                }
            }
            VaultCommands::Clone { url, path, name, json } => {
                if let Err(why) = vault_clone(&ctx, &url, path.as_deref(), name, json) {
                    if json {
                        print_json_error(&why);
                    } else {
                        eprintln!("Error: {why}");
                    }
                    std::process::exit(1);
                }
            }
            VaultCommands::Remove { vault: None, missing: true, json } => {
                let removed = cerbo_core::vault::vault_remove_missing(&ctx)?;
                if json {
                    let removed: Vec<VaultJson> = removed
                        .into_iter()
                        .map(|v| VaultJson {
                            id: v.id,
                            name: v.name,
                            path: v.path.to_string_lossy().to_string(),
                            is_auto: v.is_auto,
                            missing: None,
                        })
                        .collect();
                    print_json(&serde_json::json!({ "removed": removed }));
                } else if removed.is_empty() {
                    println!("No vault is missing its folder");
                } else {
                    for v in &removed {
                        println!("Removed {}: {}  {}", v.id, v.name, v.path.display());
                    }
                }
            }
            VaultCommands::Remove { vault, json, .. } => {
                let selector = vault.unwrap_or_default();
                let vault = match daemon::find_vault_unique(&ctx, &selector) {
                    Ok(vault) => vault,
                    Err(why) => exit_with_error(&why.to_string(), json),
                };
                cerbo_core::vault::vault_remove(&ctx, vault.id.clone())?;
                if json {
                    print_json_success("Vault removed");
                } else {
                    println!("Removed {}: {} from the list; its files are kept in {}", vault.id, vault.name, vault.path.display());
                }
            }
            VaultCommands::Active { id, json } => {
                cerbo_core::vault::vault_set_active(&ctx, id)?;
                if json {
                    print_json_success("Active vault set");
                } else {
                    println!("Set active vault");
                }
            }
            VaultCommands::Approve { id, json } => {
                let vault = cerbo_core::vault::auto_vault_approve(&ctx, &id)?;
                if json {
                    let vault_json = VaultJson {
                        id: vault.id,
                        name: vault.name,
                        path: vault.path.to_string_lossy().to_string(),
                        is_auto: vault.is_auto,
                        missing: None,
                    };
                    print_json(&vault_json);
                } else {
                    println!("Approved vault: {} ({})", vault.name, vault.id);
                }
            }
            VaultCommands::Agent { vault, rest, write, json } => {
                let done = match rest.first().map(String::as_str) {
                    Some("host") => daemon::vault_agent_host(&ctx, &vault, &rest[1..], json),
                    Some("host-path") => daemon::vault_agent_host_path(&ctx, &vault, &rest[1..], write, json),
                    _ => daemon::parse_level(&rest).and_then(|level| daemon::vault_agent(&ctx, &vault, level, json)),
                };
                if let Err(e) = done {
                    eprintln!("Error: {}", e.message);
                    std::process::exit(e.exit_code());
                }
            }
        },
        Commands::Daemon { action } => match action {
            DaemonCommands::Start { json } => daemon::start(&ctx, json)?,
            DaemonCommands::Stop { json } => daemon::stop(&ctx, json)?,
            DaemonCommands::Status { json } => daemon::status(&ctx, json)?,
        },
        Commands::Agent { action } => match action {
            AgentCommands::Run { vault, agent, json, timeout, prompt } => {
                let agent = match agent {
                    AgentArg::Opencode => cerbo_core::rpc::AgentKind::Opencode,
                    AgentArg::Claude => cerbo_core::rpc::AgentKind::Claude,
                    AgentArg::Agilo => cerbo_core::rpc::AgentKind::Agilo,
                    AgentArg::Codex => cerbo_core::rpc::AgentKind::Codex,
                    AgentArg::Antigravity => cerbo_core::rpc::AgentKind::Antigravity,
                };
                let options = agent::RunOptions {
                    vault,
                    agent,
                    json,
                    timeout: timeout.map(std::time::Duration::from_secs),
                    prompt,
                };
                match agent::run(&ctx, options) {
                    Ok(agent::EXIT_OK) => {}
                    Ok(code) => std::process::exit(code),
                    Err(message) => {
                        if json {
                            print_json_error(&message);
                        } else {
                            eprintln!("Error: {message}");
                        }
                        std::process::exit(agent::EXIT_FAILED);
                    }
                }
            }
            AgentCommands::List { all, json } => agent::list(&ctx, all, json)?,
            AgentCommands::Stop { session, json } => agent::stop(&ctx, &session, json)?,
            AgentCommands::Agilo { base_url, model, api_key_stdin, clear_key, json } => {
                agent::agilo(&ctx, base_url, model, api_key_stdin, clear_key, json)?
            }
        },
        Commands::Mcp { vault, name, socket } => cerboid::mcp::run(&ctx, vault, name, socket).await?,
        Commands::Approvals { action } => match action {
            ApprovalCommands::List { vault, json } => daemon::approvals_list(&ctx, vault, json)?,
            ApprovalCommands::Approve { id, json } => daemon::approvals_answer(&ctx, id, true, json)?,
            ApprovalCommands::Reject { id, json } => daemon::approvals_answer(&ctx, id, false, json)?,
            ApprovalCommands::Log { vault, limit, json } => daemon::changes_log(&ctx, &vault, limit, json)?,
        },
        Commands::Page { action } => match action {
            PageCommands::List { json, vault } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    vault.as_deref(),
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                // The daemon, when one runs, owns the vault; otherwise read it directly.
                if let Some(answer) = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::PageList { vault: v }) {
                    let pages = answer?;
                    if json {
                        print_json(&pages);
                    } else {
                        let pages: Vec<cerbo_core::page::PageMeta> = pages
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|p| cerbo_core::page::PageMeta {
                                uuid: p["uuid"].as_str().unwrap_or_default().to_string(),
                                title: p["title"].as_str().unwrap_or_default().to_string(),
                                virtual_path: p["virtualPath"].as_str().map(str::to_string),
                            })
                            .collect();
                        print_pages_template(&ctx, &eff_ctx, &pages)?;
                    }
                    return Ok(());
                }
                let pages = cerbo_core::page::page_list(&eff_ctx)?;

                if json {
                    print_json(&pages);
                } else {
                    print_pages_template(&ctx, &eff_ctx, &pages)?;
                }
            }
            PageCommands::Create { title, json } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    None,
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                if let Some(answer) = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::PageCreate {
                    vault: v,
                    title: title.clone(),
                    content: None,
                    path: None,
                    temporary: false,
                }) {
                    let uuid = answer?["uuid"].as_str().unwrap_or_default().to_string();
                    if json {
                        print_json(&serde_json::json!({"uuid": uuid}));
                    } else {
                        println!("Created page with UUID: {}", uuid);
                    }
                    return Ok(());
                }
                let uuid = cerbo_core::object::object_create(&eff_ctx, None, cerbo_core::object::ObjectType::Note, title)?;
                if json {
                    print_json(&serde_json::json!({"uuid": uuid}));
                } else {
                    println!("Created page with UUID: {}", uuid);
                }
            }
            PageCommands::Read { uuid, json } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    None,
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                if let Some(answer) = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::PageRead {
                    vault: v,
                    page: uuid.clone(),
                }) {
                    let content = answer?["content"].as_str().unwrap_or_default().to_string();
                    if json {
                        print_json(&serde_json::json!({"content": content}));
                    } else {
                        println!("{}", content);
                    }
                    return Ok(());
                }
                let content = cerbo_core::page::page_read(&eff_ctx, uuid)?;
                if json {
                    print_json(&serde_json::json!({"content": content}));
                } else {
                    println!("{}", content);
                }
            }
            PageCommands::Write { uuid, content, json } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    None,
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                if let Some(answer) = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::PageEdit {
                    vault: v,
                    page: uuid.clone(),
                    content: content.clone(),
                    base_version: None,
                }) {
                    answer?;
                    // The daemon wrote the page, and its own stderr is not
                    // ours: report the broken links here, as a write without
                    // a daemon does.
                    for target in cerbo_core::object::broken_links(&eff_ctx, &content) {
                        eprintln!("cerbo: broken link in page {uuid}: {target} does not exist");
                    }
                    if json {
                        print_json_success("Page updated");
                    } else {
                        println!("Updated page");
                    }
                    return Ok(());
                }
                let _ = cerbo_core::page::page_write(&eff_ctx, uuid, content)?;
                if json {
                    print_json_success("Page updated");
                } else {
                    println!("Updated page");
                }
            }
            PageCommands::Delete { uuid, json } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    None,
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                if let Some(answer) = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::PageTrash {
                    vault: v,
                    page: uuid.clone(),
                }) {
                    answer?;
                    if json {
                        print_json_success("Page deleted");
                    } else {
                        println!("Deleted page");
                    }
                    return Ok(());
                }
                cerbo_core::page::page_delete(&eff_ctx, uuid)?;
                if json {
                    print_json_success("Page deleted");
                } else {
                    println!("Deleted page");
                }
            }
            PageCommands::Move { uuid, path, root, json } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    None,
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                let target = if root { None } else { path }.filter(|p| !p.is_empty());
                let moved = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::PageMove {
                    vault: v,
                    page: uuid.clone(),
                    path: target.clone(),
                });
                match moved {
                    Some(answer) => {
                        answer?;
                    }
                    None => {
                        cerbo_core::page::page_update_virtual_path(&eff_ctx, uuid.clone(), target.clone())?;
                    }
                }
                if json {
                    print_json(&serde_json::json!({"uuid": uuid, "virtualPath": target}));
                } else {
                    println!("Moved {} to {}", uuid, target.as_deref().unwrap_or("root"));
                }
            }
            PageCommands::Backlinks { uuid, json, vault } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    vault.as_deref(),
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                let via_daemon = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::Backlinks {
                    vault: v,
                    page: uuid.clone(),
                });
                let entries: Vec<BacklinkJson> = match via_daemon {
                    Some(answer) => answer?
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|e| BacklinkJson {
                            uuid: e["uuid"].as_str().unwrap_or_default().to_string(),
                            title: e["title"].as_str().unwrap_or_default().to_string(),
                            object_type: e["objectType"].as_str().unwrap_or("Note").to_string(),
                        })
                        .collect(),
                    None => {
                        let vault_ctx = index_vault_ctx(&ctx, &eff_ctx);
                        let options = cerbo_core::semantic::IndexOptions {
                            progress: Some(&print_build_progress),
                            ..Default::default()
                        };
                        cerbo_core::semantic::backlinks(&vault_ctx, &uuid, options)?
                            .into_iter()
                            .map(|e| BacklinkJson { uuid: e.uuid, title: e.title, object_type: e.object_type.as_str().to_string() })
                            .collect()
                    }
                };
                if json {
                    print_json(&entries);
                } else {
                    for e in entries {
                        if e.object_type == "View" {
                            println!("{}: {} (view)", e.uuid, e.title);
                        } else {
                            println!("{}: {}", e.uuid, e.title);
                        }
                    }
                }
            }
        },
        Commands::Resolve { uuid, json } => {
            let eff_ctx = resolve_vault_ctx(
                &ctx,
                None,
                cwd_vault_id.as_deref(),
                resolve_root.as_deref(),
            )?;
            let obj_path = cerbo_core::object::object_path(&eff_ctx, &uuid);
            if !obj_path.exists() {
                if json {
                    print_json_error(&format!("Object not found: {}", uuid));
                } else {
                    eprintln!("Error: Object not found: {}", uuid);
                }
                std::process::exit(1);
            }
            if json {
                print_json(&serde_json::json!({"path": obj_path.to_string_lossy().to_string()}));
            } else {
                println!("{}", obj_path.to_string_lossy());
            }
        },
        Commands::ImportOntology { url, prefix, namespace, json } => {
            let eff_ctx = resolve_vault_ctx(
                &ctx,
                None,
                cwd_vault_id.as_deref(),
                resolve_root.as_deref(),
            )?;
            // clap guarantees both flags or neither.
            let registration = prefix.as_deref().zip(namespace.as_deref());
            let uuid = cerbo_core::object::object_import_ontology(&eff_ctx, &url, registration, None)?;
            if registration.is_none() {
                eprintln!(
                    "Warning: cerbo.toml was not changed; annotations cannot use this \
                     ontology until it is registered with --prefix and --namespace"
                );
            }
            if json {
                print_json(&serde_json::json!({
                    "uuid": uuid,
                    "url": url,
                    "prefix": prefix,
                    "namespace": namespace,
                }));
            } else {
                println!("Imported ontology from {} with UUID: {}", url, uuid);
                if let (Some(prefix), Some(namespace)) = (&prefix, &namespace) {
                    println!("Registered prefix {}: <{}>", prefix, namespace);
                }
            }
        },
        Commands::ImportVault { dir, from, vault, new, name, force, dry_run, json } => {
            if let Err(e) = run_import_vault(&ctx, &dir, from, vault, new, name, force, dry_run, json) {
                import_vault_fail(json, &e);
            }
        },
        Commands::Index { page, vault, no_backfill_slug, embeddings, json } => {
            if page.is_some() && vault.is_some() {
                eprintln!("Error: Cannot specify both --vault and --page");
                std::process::exit(2);
            }
            // --page: the vault holding it; --vault: that vault (ID or path);
            // otherwise every vault.
            let targets = match (page.as_deref(), vault.as_deref()) {
                (Some(page_uuid), _) => vec![page_index_target(&ctx, page_uuid, cwd_vault_root.as_deref())?],
                (None, Some(target)) => vault_targets(&ctx, Some(target))?,
                (None, None) => all_index_targets(&ctx, cwd_vault_root.as_deref())?,
            };

            let options = cerbo_core::semantic::IndexOptions {
                progress: Some(&print_build_progress),
                embed_progress: Some(&print_embed_progress),
                ..Default::default()
            };
            // One embedder for every vault; the model loads on first use.
            let mut embedder = embeddings.then(|| cerbo_core::semantic::default_embedder(&ctx.cache_dir));
            let mut run = IndexRun::default();
            // A vault that fails does not stop the others: each is reported
            // after the summary, and the run then fails.
            let mut vault_errors: Vec<String> = Vec::new();
            for (label, root) in &targets {
                if targets.len() > 1 {
                    eprintln!("Vault {} ({}):", label, root.display());
                }
                let embedder = embedder.as_mut().map(|e| e as &mut dyn cerbo_core::semantic::Embedder);
                let result = cerbo_core::VaultContext::from_path(root.clone()).and_then(|vault_ctx| {
                    index_one_vault(&vault_ctx, page.as_deref(), !no_backfill_slug, embedder, options)
                });
                match result {
                    Ok(one) => run.merge(one),
                    Err(e) if targets.len() > 1 => vault_errors.push(format!("vault {} ({}): {}", label, root.display(), e)),
                    Err(e) => vault_errors.push(e),
                }
            }
            let IndexRun { stats, slugs_backfilled, embedded, path_errors, collisions } = run;

            if json {
                let mut summary = serde_json::json!({
                    "pages_processed": stats.pages_processed,
                    "links_found": stats.links_found,
                    "annotations_found": stats.annotations_found,
                    "triples": stats.triples,
                    "legacy_backrefs_removed": stats.legacy_backrefs_removed,
                    "slugs_backfilled": slugs_backfilled,
                    "path_errors": path_errors,
                    "collisions": collisions,
                    "errors": stats.errors.len(),
                    "vault_errors": vault_errors.len()
                });
                if let Some(embedded) = embedded {
                    summary["embedded"] = serde_json::json!(embedded);
                }
                print_json(&summary);
            } else {
                println!("Indexed {} pages", stats.pages_processed);
                println!("Found {} links, {} annotations", stats.links_found, stats.annotations_found);
                println!("Semantic index: {} triples", stats.triples);
                if stats.legacy_backrefs_removed > 0 {
                    println!("Removed {} legacy backrefs.ttl files", stats.legacy_backrefs_removed);
                }
                if let Some(embedded) = embedded {
                    println!("Embedded {} pages", embedded);
                }
                if slugs_backfilled > 0 {
                    println!("Backfilled {} missing slugs", slugs_backfilled);
                }
                if path_errors > 0 {
                    eprintln!("Virtual path errors: {}", path_errors);
                }
                if collisions > 0 {
                    eprintln!("Symlink collisions detected: {}", collisions);
                }
            }

            // An object that could not be read or written leaves the index
            // incomplete, so say which one and fail — in both output modes.
            if !stats.errors.is_empty() {
                eprintln!("Errors: {}", stats.errors.len());
                for err in &stats.errors {
                    eprintln!("  {}: {}", err.page_uuid, err.error_message);
                }
            }
            // The files are written either way; an index that could not be
            // updated is still a failed run.
            for e in stats.index_errors.iter().chain(&vault_errors) {
                eprintln!("Error: {}", e);
            }
            if !stats.errors.is_empty() || !stats.index_errors.is_empty() || !vault_errors.is_empty() {
                std::process::exit(1);
            }
        },
        Commands::Search { text, mode, filters } => {
            non_empty_search_text(&text)?;
            run_search(
                filters,
                cwd_vault_root.as_deref(),
                |vault, f| {
                    let (query, limit, types, annotated) =
                        (text.clone(), usize::try_from(f.limit).unwrap_or(usize::MAX), f.types.clone(), f.annotated.clone());
                    match mode {
                        SearchMode::Hybrid => Call::SearchHybrid { vault, query, limit, types, annotated },
                        SearchMode::Meaning => Call::SearchSemantic { vault, query, limit, types, annotated },
                        SearchMode::Words => Call::SearchText { vault, query, limit, types, annotated },
                    }
                },
                |vault_ctx, search, embedder, options| match mode {
                    SearchMode::Hybrid => {
                        let results =
                            cerbo_core::semantic::hybrid::search(vault_ctx, &text, search, embedder, options)?;
                        Ok(Found { note: results.note, ..Found::hits(&results.hits)? })
                    }
                    SearchMode::Meaning => {
                        Found::hits(&cerbo_core::semantic::search(vault_ctx, &text, search, embedder, options)?)
                    }
                    SearchMode::Words => {
                        Found::hits(&cerbo_core::semantic::search_words(vault_ctx, &text, search, options)?)
                    }
                },
            )?;
        },
        Commands::Similar { uuid, filters } => {
            run_search(
                filters,
                cwd_vault_root.as_deref(),
                |vault, f| Call::Similar {
                    vault,
                    page: uuid.clone(),
                    limit: usize::try_from(f.limit).unwrap_or(usize::MAX),
                    types: f.types.clone(),
                    annotated: f.annotated.clone(),
                },
                |vault_ctx, search, embedder, options| {
                    Found::hits(&cerbo_core::semantic::similar(vault_ctx, &uuid, search, embedder, options)?)
                },
            )?;
        },
        Commands::Sparql { query, file, vault, json } => {
            use std::io::Read;

            let vault_ctx = path_vault_ctx(vault, cwd_vault_root.as_deref())?;

            // clap guarantees exactly one of the query argument and --file.
            let sparql = match (query.as_deref(), file) {
                (_, Some(path)) => std::fs::read_to_string(&path)
                    .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?,
                (Some("-"), None) => {
                    let mut buf = String::new();
                    std::io::stdin()
                        .read_to_string(&mut buf)
                        .map_err(|e| format!("Failed to read the query from stdin: {}", e))?;
                    buf
                }
                (Some(q), None) => q.to_string(),
                (None, None) => unreachable!("clap requires a query or --file"),
            };

            // The daemon answers the JSON form; the text table is made here.
            if json
                && let Some(answer) = daemon::vault_call(&ctx, &vault_ctx.vault_path, |v| Call::Sparql {
                    vault: v,
                    query: sparql.clone(),
                })
            {
                match answer {
                    Ok(value) => print!("{value}"),
                    Err(e) => {
                        eprintln!("Error: {}", e);
                        std::process::exit(1);
                    }
                }
                return Ok(());
            }

            let options = cerbo_core::semantic::IndexOptions {
                progress: Some(&print_build_progress),
                ..Default::default()
            };
            match cerbo_core::semantic::query(&vault_ctx, &sparql, options) {
                Ok(output) if json => print!("{}", output.to_json()),
                Ok(output) => print!("{}", output.to_text()),
                // Printed as is: a syntax error's message spans its position.
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Commands::View { vault, action } => {
            let eff_ctx = resolve_vault_ctx(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
            let index_ctx = index_vault_ctx(&ctx, &eff_ctx);
            let run = |sparql: &str| -> Result<Vec<String>, String> {
                let output = cerbo_core::semantic::query(&index_ctx, sparql, cerbo_core::semantic::IndexOptions::default())
                    .map_err(|e| e.to_string())?;
                cerbo_core::view::pages_from_output(&output)
            };
            match action {
                ViewCommands::List { json } => {
                    let views = cerbo_core::view::view_list(&eff_ctx)?;
                    if json {
                        print_json(&views);
                    } else {
                        for v in &views {
                            println!("{}  {}", v.title, v.uuid);
                        }
                    }
                }
                ViewCommands::Show { uuid, json } => {
                    let tree = cerbo_core::view::view_get(&eff_ctx, &uuid, &run)?;
                    if json {
                        print_json(&tree);
                    } else {
                        println!("{}", tree.title);
                        print_view_nodes(&tree.nodes, 1);
                    }
                }
                ViewCommands::Create { title, tree, json } => {
                    let nodes = read_view_nodes(tree.as_deref())?;
                    let answer = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::ViewCreate {
                        vault: v,
                        title: title.clone(),
                        nodes: nodes.clone(),
                    });
                    let uuid = match answer {
                        Some(answer) => answer?["uuid"].as_str().unwrap_or_default().to_string(),
                        None => cerbo_core::view::view_create(&eff_ctx, &title, &nodes, &run)?,
                    };
                    if json {
                        print_json(&serde_json::json!({ "uuid": uuid }));
                    } else {
                        println!("Created view {uuid}");
                    }
                }
                ViewCommands::Set { uuid, title, tree, json } => {
                    if title.is_none() && tree.is_none() {
                        return Err("nothing to change: give --title and/or --tree".into());
                    }
                    // Without --tree the stored nodes are kept.
                    let nodes = match tree.as_deref() {
                        Some(source) => read_view_nodes(Some(source))?,
                        None => cerbo_core::view::view_nodes(&eff_ctx, &uuid)?,
                    };
                    let answer = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::ViewUpdate {
                        vault: v,
                        view: uuid.clone(),
                        title: title.clone(),
                        nodes: nodes.clone(),
                    });
                    match answer {
                        Some(answer) => {
                            answer?;
                        }
                        None => cerbo_core::view::view_update(&eff_ctx, &uuid, title.as_deref(), &nodes, &run)?,
                    }
                    if json {
                        print_json(&serde_json::json!({ "uuid": uuid }));
                    } else {
                        println!("Updated view {uuid}");
                    }
                }
                ViewCommands::Delete { uuid, json } => {
                    let answer = daemon::vault_call(&ctx, vault_root_of(&eff_ctx), |v| Call::ViewDelete {
                        vault: v,
                        view: uuid.clone(),
                    });
                    match answer {
                        Some(answer) => {
                            answer?;
                        }
                        None => cerbo_core::view::view_delete(&eff_ctx, &uuid)?,
                    }
                    if json {
                        print_json(&serde_json::json!({ "uuid": uuid }));
                    } else {
                        println!("Deleted view {uuid}");
                    }
                }
            }
        }
        Commands::Folder { action } => match action {
            FolderCommands::List { json } => {
                let eff_ctx = resolve_vault_ctx(&ctx, None, cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                let tree = cerbo_core::tree::folder_tree(&eff_ctx)?;
                if json {
                    print_json(&tree);
                } else {
                    print_tree(&tree, 0);
                }
            }
            FolderCommands::Create { path, json } => {
                let eff_ctx = resolve_vault_ctx(&ctx, None, cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                cerbo_core::tree::folder_create(&eff_ctx, &path)?;
                if json {
                    print_json(&serde_json::json!({ "path": path }));
                } else {
                    println!("Created folder {path}");
                }
            }
            FolderCommands::Delete { path, json } => {
                let eff_ctx = resolve_vault_ctx(&ctx, None, cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                cerbo_core::tree::folder_delete(&eff_ctx, &path)?;
                if json {
                    print_json(&serde_json::json!({ "path": path }));
                } else {
                    println!("Deleted folder {path}");
                }
            }
            FolderCommands::Order { root, args, json } => {
                let (folder, entries) = if root {
                    (String::new(), args)
                } else {
                    let mut args = args.into_iter();
                    let folder = args.next().unwrap_or_default();
                    (folder, args.collect::<Vec<_>>())
                };
                if entries.is_empty() {
                    return Err("give at least one ENTRY: a page UUID or a child folder name".into());
                }
                // A plain name means a child folder; the stored form ends in "/".
                let entries = entries.iter().map(|e| cerbo_core::tree::normalize_entry(e)).collect();
                let eff_ctx = resolve_vault_ctx(&ctx, None, cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                let stored = cerbo_core::tree::folder_set_order(&eff_ctx, &folder, entries)?;
                if json {
                    print_json(&serde_json::json!({ "folder": folder, "entries": stored }));
                } else {
                    let name = if folder.is_empty() { "root" } else { folder.as_str() };
                    println!("Ordered {name} ({} entries)", stored.len());
                }
            }
            FolderCommands::Rename { old, new, json } => {
                let eff_ctx = resolve_vault_ctx(
                    &ctx,
                    None,
                    cwd_vault_id.as_deref(),
                    resolve_root.as_deref(),
                )?;
                let report = cerbo_core::page::folder_rename(&eff_ctx, &old, &new)?;
                for (uuid, err) in &report.failed {
                    eprintln!("Error: could not move {uuid}: {err}");
                }
                if json {
                    print_json(&serde_json::json!({
                        "from": old,
                        "to": new,
                        "pages": report.changed.len(),
                        "failed": report.failed.iter().map(|(u, _)| u).collect::<Vec<_>>(),
                    }));
                } else {
                    println!("Renamed {} to {} ({} pages)", old, new, report.changed.len());
                }
                if !report.failed.is_empty() {
                    return Err(format!("{} pages could not be moved", report.failed.len()));
                }
            }
        },
        Commands::Git { vault, action } => match action {
            GitCommands::Init { remote, json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                let outcome = git_init(&ctx, &root, remote.as_deref());
                match outcome {
                    Ok(GitInitOutcome::SubmoduleFetched) => {
                        if json {
                            print_json(&serde_json::json!({ "submodule_fetched": true, "path": root.to_string_lossy() }));
                        } else {
                            println!("Fetched the vault data into {} (a submodule of the project around it)", root.display());
                        }
                    }
                    Ok(GitInitOutcome::Initialised(report)) => {
                        if json {
                            print_json(&report);
                        } else {
                            println!(
                                "Enabled git in {} on branch {} (first commit {})",
                                root.display(),
                                report.branch,
                                &report.commit[..7]
                            );
                            if report.remote {
                                println!("Remote origin is set; nothing was pushed");
                            }
                            for other in &report.other_files {
                                println!("Not vault data, not committed: {}", other.path);
                            }
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::Remote { url, json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                let result = match url.as_deref() {
                    None => cerbo_core::git::remote_url(&root)
                        .map(|remote| serde_json::json!({ "remote": remote }))
                        .map_err(String::from),
                    Some(url) => git_set_remote(&ctx, &root, url),
                };
                match result {
                    Ok(value) if json => print_json(&value),
                    Ok(value) => {
                        let remote = value["remote"].as_str();
                        match (url.is_some(), value["changed"].as_bool()) {
                            (false, _) => println!("{}", remote.unwrap_or("none")),
                            (true, Some(false)) => {
                                println!("Remote origin is already {}; nothing changed", remote.unwrap_or_default())
                            }
                            (true, _) => println!(
                                "Remote origin: {}; nothing was pushed (cerbo git sync)",
                                remote.unwrap_or_default()
                            ),
                        }
                        if url.is_some()
                            && let Ok(cerbo_core::git::GitState::Backed(cerbo_core::git::RepoKind::Submodule { outer })) =
                                cerbo_core::git::detect(&root)
                        {
                            println!(
                                "The vault is a submodule of {}: its .gitmodules is not changed",
                                outer.display()
                            );
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::Status { json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                let status = cerbo_core::git::open(&root)
                    .and_then(|repo| Ok((repo.status()?, repo.remote_url_shown()?)))
                    .map_err(String::from);
                match status {
                    Ok((status, remote)) => {
                        if json {
                            let mut value = serde_json::to_value(&status).unwrap_or_default();
                            value["clean"] = serde_json::Value::Bool(status.is_clean());
                            value["remote"] = remote.map(serde_json::Value::String).unwrap_or(serde_json::Value::Null);
                            print_json(&value);
                        } else {
                            if let Some(remote) = &remote {
                                println!("Remote: {remote}");
                            }
                            print_git_status(&status);
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::Commit { body, json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                match git_commit(&ctx, &root, body) {
                    Ok(report) => {
                        if json {
                            print_json(&report);
                        } else {
                            print_git_commit(&report);
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::Log { object, limit, json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                let object: Result<Option<String>, String> = match object.as_deref() {
                    None => Ok(None),
                    Some(given) => cerbo_core::git::canonical_uuid(given)
                        .map(Some)
                        .ok_or_else(|| format!("not an object UUID: {given}")),
                };
                let log = object.and_then(|object| {
                    cerbo_core::git::open(&root)
                        .and_then(|repo| repo.log(object.as_deref(), limit as usize))
                        .map_err(String::from)
                });
                match log {
                    Ok(entries) => {
                        if json {
                            print_json(&entries);
                        } else {
                            print_git_log(&entries);
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::Sync { json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                match git_sync(&ctx, &root) {
                    Ok(report) => {
                        let synced = if json {
                            print_json(&report);
                            report["status"] != "conflicts"
                        } else {
                            print_git_sync(&report)
                        };
                        if !synced {
                            std::process::exit(1);
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::Resolve { object, resolution, content, kind, json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                match git_resolve(&ctx, &root, object, resolution, content, kind) {
                    Ok(report) => {
                        if json {
                            print_json(&report);
                        } else {
                            for conflict in report["resolved"].as_array().into_iter().flatten() {
                                println!("Resolved {}", describe_conflict(conflict));
                            }
                            let remaining = report["remaining"].as_array().cloned().unwrap_or_default();
                            if !remaining.is_empty() {
                                println!("{} conflict(s) remain:", remaining.len());
                                for conflict in &remaining {
                                    println!("  {}", describe_conflict(conflict));
                                }
                            } else if report["sync"].is_object() {
                                print_git_sync(&report["sync"]);
                            }
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::Abort { json } => {
                let root = git_vault_root(&ctx, vault.as_deref(), cwd_vault_id.as_deref(), resolve_root.as_deref())?;
                match git_abort(&ctx, &root) {
                    Ok(report) => {
                        if json {
                            print_json(&report);
                        } else {
                            let head = report["head"].as_str().unwrap_or_default();
                            println!(
                                "Aborted the sync: {} is back at {}, as before sync started",
                                report["branch"].as_str().unwrap_or_default(),
                                head.get(..7).unwrap_or(head)
                            );
                        }
                    }
                    Err(why) => {
                        if json {
                            print_json_error(&why);
                        } else {
                            eprintln!("Error: {why}");
                        }
                        std::process::exit(1);
                    }
                }
            }
            GitCommands::MergeTtl { base, ours, theirs } => match git_merge_ttl(&base, &ours, &theirs) {
                Ok(true) => {}
                Ok(false) => std::process::exit(1),
                Err(why) => {
                    eprintln!("Error: {why}");
                    std::process::exit(2);
                }
            },
            GitCommands::Logout { host, json } => match credentials::logout(&host) {
                Ok((key, removed)) => {
                    if json {
                        print_json(&serde_json::json!({ "host": key, "removed": removed }));
                    } else if removed {
                        println!("Forgot the stored credentials for {key}");
                    } else {
                        println!("No credentials are stored for {key}");
                    }
                }
                Err(why) => {
                    if json {
                        print_json_error(&why);
                    } else {
                        eprintln!("Error: {why}");
                    }
                    std::process::exit(1);
                }
            },
        },
        Commands::Symlink { vault, json } => {
            use cerbo_core::vault_symlink;

            // Explicit --vault path takes priority; otherwise use CWD-discovered root.
            let vault_root = if let Some(vault_path) = vault {
                std::path::PathBuf::from(&vault_path)
            } else {
                match cwd_vault_root.clone() {
                    Some(root) => root,
                    None => {
                        if json {
                            print_json_error("not a cerbo vault (or any parent up to mount point)");
                        } else {
                            eprintln!(
                                "Error: not a cerbo vault (or any parent up to mount point). Run 'cerbo init' or use --vault <path>."
                            );
                        }
                        std::process::exit(1);
                    }
                }
            };
            // The current directory may be an old-layout vault: it needs `cerbo migrate`.
            if let Err(why) = cerbo_core::layout::require_vault(&vault_root) {
                if json {
                    print_json_error(&why);
                } else {
                    eprintln!("Error: {why}");
                }
                std::process::exit(1);
            }

            match vault_symlink::materialize(&vault_root) {
                Ok(report) => {
                    if json {
                        print_json(&serde_json::json!({
                            "objects_scanned": report.objects_scanned,
                            "leaves_created": report.leaves_created,
                            "dirs_created": report.dirs_created,
                            "path": cerbo_core::layout::symlink_dir(&vault_root).to_string_lossy()
                        }));
                    } else {
                        println!(
                            "Symlink tree built: {} objects, {} symlinks, {} dirs",
                            report.objects_scanned, report.leaves_created, report.dirs_created
                        );
                        println!("{}", cerbo_core::layout::symlink_dir(&vault_root).display());
                    }
                }
                Err(vault_symlink::SymlinkError::Conflict { collisions }) => {
                    if json {
                        let col: Vec<_> = collisions.iter().map(|c| serde_json::json!({
                            "path": c.path.to_string_lossy(),
                            "uuids": c.uuids
                        })).collect();
                        print_json_error(&format!("Symlink conflicts: {}", serde_json::to_string(&col).unwrap_or_default()));
                    } else {
                        eprintln!("Error: symlink conflicts detected:");
                        for c in &collisions {
                            eprintln!("  {:?}: {:?}", c.path, c.uuids);
                        }
                    }
                    std::process::exit(1);
                }
                Err(vault_symlink::SymlinkError::UnsafeWipe { offenders }) => {
                    if json {
                        let off: Vec<_> = offenders.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                        print_json_error(&format!("Unsafe wipe — non-cerbo entries in cerbo/: {:?}", off));
                    } else {
                        eprintln!("Error: cerbo/ contains non-symlink entries not owned by cerbo:");
                        for p in &offenders {
                            eprintln!("  {}", p.display());
                        }
                        eprintln!("Remove them manually and retry.");
                    }
                    std::process::exit(1);
                }
                Err(e) => {
                    let msg = match e {
                        vault_symlink::SymlinkError::Io(io_err) => io_err.to_string(),
                        vault_symlink::SymlinkError::Other(s) => s,
                        _ => unreachable!(),
                    };
                    if json {
                        print_json_error(&msg);
                    } else {
                        eprintln!("Error: {}", msg);
                    }
                    std::process::exit(1);
                }
            }
        },
        Commands::Info { json } => {
            use cerbo_core::vault;

            fn display_path(p: &std::path::Path) -> String {
                if let Ok(home) = std::env::var("HOME")
                    && let Some(rest) = p.to_str().and_then(|s| s.strip_prefix(&home)) {
                        return format!("~{}", rest);
                    }
                p.to_string_lossy().to_string()
            }

            if json {
                let reg = vault::vault_list(&ctx)?;
                let vaults_json: Vec<VaultInfoJson> = reg.vaults.into_iter().map(|v| {
                    let count = vault::vault_page_count(&ctx, &v.id).unwrap_or(0);
                    VaultInfoJson {
                        id: v.id,
                        name: v.name,
                        path: display_path(&v.path),
                        page_count: count,
                        is_auto: v.is_auto,
                    }
                }).collect();
                let info_json = InfoJson {
                    config_dir: display_path(&ctx.config_dir),
                    cache_dir: display_path(&ctx.cache_dir),
                    vaults: vaults_json,
                };
                print_json(&info_json);
            } else {
                println!("Config:  {}", display_path(&ctx.config_dir));
                println!("Cache:   {}", display_path(&ctx.cache_dir));
                println!();

                let reg = vault::vault_list(&ctx)?;
                if reg.vaults.is_empty() {
                    println!("No vaults registered");
                } else {
                    println!("Vaults: {} registered", reg.vaults.len());
                    for v in &reg.vaults {
                        let count = vault::vault_page_count(&ctx, &v.id).unwrap_or(0);
                        let current = cwd_vault_id.as_deref() == Some(v.id.as_str());
                        let marker = if current { " (current)" } else { "" };
                        println!("├── {}{} ({}) - {} pages", v.name, marker, display_path(&v.path), count);
                    }
                }
            }
        }
    }

    Ok(())
}

#[derive(Serialize)]
struct VaultJson {
    id: String,
    name: String,
    path: String,
    is_auto: bool,
    /// The vault's folder is gone; only in `vault list`.
    #[serde(skip_serializing_if = "Option::is_none")]
    missing: Option<bool>,
}

#[derive(Serialize)]
struct VaultInfoJson {
    id: String,
    name: String,
    path: String,
    page_count: usize,
    is_auto: bool,
}

#[derive(Serialize)]
struct InfoJson {
    config_dir: String,
    cache_dir: String,
    vaults: Vec<VaultInfoJson>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::vault::Vault;

    fn vaults() -> Vec<Vault> {
        ["Work", "Home"]
            .iter()
            .enumerate()
            .map(|(i, name)| Vault {
                id: format!("id-{}", i + 1),
                name: name.to_string(),
                path: std::path::PathBuf::from(format!("/vaults/{}", name.to_lowercase())),
                is_auto: false,
            })
            .collect()
    }

    /// Run the prompt on `answers`, returning its result and what it printed.
    fn prompt(answers: &str) -> (Result<ImportTarget, String>, String) {
        let mut out = Vec::new();
        let result = prompt_import_target(&vaults(), "Notes", &mut answers.as_bytes(), &mut out);
        (result, String::from_utf8(out).unwrap())
    }

    #[test]
    fn prompt_lists_vaults_and_picks_one() {
        let (result, out) = prompt("2\n");
        assert!(out.contains("  1. Work (/vaults/work)"), "{out}");
        assert!(out.contains("  2. Home (/vaults/home)"), "{out}");
        assert!(out.contains("  3. Create a new vault"), "{out}");
        match result.unwrap() {
            ImportTarget::Existing(v) => assert_eq!(v.id, "id-2"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn prompt_asks_again_after_a_wrong_number() {
        let (result, out) = prompt("0\nfoo\n1\n");
        assert_eq!(out.matches("Enter a number from 1 to 3.").count(), 2, "{out}");
        assert!(matches!(result.unwrap(), ImportTarget::Existing(v) if v.id == "id-1"));
    }

    #[test]
    fn prompt_creates_a_new_vault_with_path_and_name() {
        let (result, _) = prompt("3\n/tmp/notes\nMy Notes\n");
        match result.unwrap() {
            ImportTarget::New { path, name } => {
                assert_eq!(path, std::path::PathBuf::from("/tmp/notes"));
                assert_eq!(name, "My Notes");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn prompt_new_vault_name_defaults_to_the_source_folder() {
        let (result, out) = prompt("3\n\n/tmp/notes\n\n");
        assert!(out.contains("Vault name [Notes]: "), "{out}");
        assert!(matches!(result.unwrap(), ImportTarget::New { name, .. } if name == "Notes"));
    }

    #[test]
    fn prompt_fails_at_end_of_input() {
        assert_eq!(prompt("").0.unwrap_err(), NO_TARGET);
        assert_eq!(prompt("3\n/tmp/x\n").0.unwrap_err(), NO_TARGET);
    }

    #[test]
    fn prompt_with_no_registered_vault_offers_only_create() {
        let mut out = Vec::new();
        let result = prompt_import_target(&[], "Notes", &mut "1\n~/n\nN\n".as_bytes(), &mut out);
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("  1. Create a new vault"), "{out}");
        assert!(matches!(result.unwrap(), ImportTarget::New { .. }));
    }

    #[test]
    fn tilde_expands_to_home() {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        if let Some(home) = home {
            assert_eq!(expand_tilde("~/cerbo/notes"), home.join("cerbo/notes"));
            assert_eq!(expand_tilde("~"), home.join(""));
        }
        assert_eq!(expand_tilde("rel/~x"), std::path::PathBuf::from("rel/~x"));
    }

    #[test]
    fn bytes_are_human_readable() {
        assert_eq!(format_bytes(137), "137 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.0 MB");
    }
}
