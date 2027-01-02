//! Importing the notes of another app: from which app, from which folder,
//! into which vault, and what comes of it, before anything is written.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cerbo_core::vault_import::{
    self, Detection, Format, ImportOptions, ImportPlan, ImportReport, Progress, UNDETECTABLE,
};
use cerbo_core::{VaultContext, layout, vault, vault_folder};
use cerbruno_shell::{Backend, Lane, Shell, icons, widgets};
use rune::{Cx, El, Key, KeyEvent, TextEdit, Tx, col, icon, row, text};
use rune_kit::{
    Button, ButtonVariant, Checkbox, Kit, KitCx, Progress as Bar, RadioGroup, RadioItem, Select,
    SelectAppearance, SelectOption, SelectState,
};

use crate::list::{self, Vaults};
use crate::progress::Feed;
use crate::{new_vault, parts, sizes, slot};

/// How many lines a list of the preview shows.
const LINES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Source,
    Folder,
    Target,
    Preview,
}

const STEPS: [(Step, &str); 4] = [
    (Step::Source, "Source"),
    (Step::Folder, "Folder"),
    (Step::Target, "Target"),
    (Step::Preview, "Preview"),
];

const FORMATS: [(Format, &str); 2] = [
    (Format::Obsidian, "A folder with .obsidian/"),
    (Format::Tolaria, "A folder of notes with type: frontmatter"),
];

/// What the chosen folder looks like.
enum Found {
    Looking,
    App(Detection),
    Unknown,
    /// It cannot be read, or it is a Cerbo vault.
    Refused(String),
}

/// What an import would do.
struct Preview {
    plan: Arc<ImportPlan>,
    report: ImportReport,
    /// Said when these notes are in the vault already.
    repeat: Option<String>,
}

pub(crate) struct Import {
    step: Step,
    format: Format,
    source: Option<PathBuf>,
    found: Found,
    /// Into a new vault, not into one of the list.
    new: bool,
    /// The folder the person chose for the new vault, or for its folder.
    folder: Option<PathBuf>,
    name: TextEdit,
    vault: Option<String>,
    preview: Option<Preview>,
    /// The lists of the preview that are open.
    open: Vec<&'static str>,
    again: bool,
    busy: bool,
    feed: Feed<Progress>,
    progress: Option<Progress>,
    error: Option<String>,
}

/// Whether the list of vaults is open.
#[derive(Default)]
pub(crate) struct Choosing(SelectState);

pub(crate) fn show(s: &mut Shell, tx: &mut Tx) {
    let import = Import {
        step: Step::Source,
        format: Format::Obsidian,
        source: None,
        found: Found::Looking,
        new: true,
        folder: None,
        name: TextEdit::default(),
        vault: s.vault().map(|v| v.id.clone()),
        preview: None,
        open: Vec::new(),
        again: false,
        busy: false,
        feed: Feed::default(),
        progress: None,
        error: None,
    };
    s.insert(Choosing::default());
    slot::show(s, import, tx);
    list::reload(s);
}

fn dialog(s: &mut Shell) -> Option<&mut Import> {
    slot::get_mut::<Import>(s)
}

pub(crate) fn close(s: &mut Shell, _: &mut Tx) {
    if slot::get::<Import>(s).is_some_and(|d| !d.busy) {
        slot::hide::<Import>(s);
    }
}

pub(crate) fn tick(s: &mut Shell) -> bool {
    let Some(dialog) = dialog(s) else {
        return false;
    };
    let news = dialog.feed.take();
    let changed = news.is_some();
    dialog.progress = news.or(dialog.progress.take());
    changed
}

/// Where the notes go.
#[derive(Clone)]
enum Target {
    New { folder: PathBuf, name: String },
    Existing(String),
}

impl Import {
    fn mismatch(&self) -> Option<Format> {
        match &self.found {
            Found::App(found) if found.format != self.format => Some(found.format),
            _ => None,
        }
    }

    /// The folder of the new vault. One that is not named like a vault gets
    /// the vault in it.
    fn new_folder(&self) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        Some(if vault_folder::has_suffix(folder) {
            folder.clone()
        } else {
            new_vault::in_folder(folder, &self.name.text_with_preedit()).into()
        })
    }

    fn target(&self, vaults: &Vaults) -> Option<Target> {
        if self.new {
            let name = self.name.text_with_preedit().trim().to_owned();
            vault_folder::slug(&name).ok()?;
            let folder = self.new_folder()?;
            return Some(Target::New { folder, name });
        }
        self.existing(vaults).map(Target::Existing)
    }

    /// The chosen vault, or else the first one.
    fn existing(&self, vaults: &Vaults) -> Option<String> {
        let chosen = self.vault.as_deref().and_then(|id| vaults.find(id));
        let vault = chosen.or(vaults.list.first())?;
        Some(vault.id.clone())
    }

    /// The way forward is open.
    fn ready(&self, vaults: &Vaults) -> bool {
        !self.busy
            && match self.step {
                Step::Source => true,
                Step::Folder => {
                    self.source.is_some()
                        && self.mismatch().is_none()
                        && !matches!(self.found, Found::Looking | Found::Refused(_))
                }
                Step::Target => self.target(vaults).is_some(),
                Step::Preview => {
                    let repeat = self.preview.as_ref().is_some_and(|p| p.repeat.is_some());
                    self.preview.is_some() && (!repeat || self.again)
                }
            }
    }
}

// What the person does.

fn choose_source(_: &mut Shell, tx: &mut Tx) {
    let chosen = |s: &mut Shell, folder, _: &mut Tx| look_at(s, folder);
    parts::choose_folder("Folder with your notes", chosen, tx);
}

/// Take the notes from this folder, and find out which app made them.
fn look_at(s: &mut Shell, folder: PathBuf) {
    let Some(dialog) = dialog(s) else {
        return;
    };
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    dialog.name = TextEdit::new(name);
    dialog.source = Some(folder.clone());
    dialog.found = Found::Looking;
    dialog.error = None;
    let of = folder.clone();
    s.spawn(
        Lane::Free,
        move |_| vault_import::detect(&of, None),
        move |s, found, _| {
            let of = |d: &&mut Import| d.source.as_ref() == Some(&folder);
            if let Some(dialog) = self::dialog(s).filter(of) {
                dialog.found = match found {
                    Ok(found) => Found::App(found),
                    Err(e) if e == UNDETECTABLE => Found::Unknown,
                    Err(e) => Found::Refused(e),
                };
            }
        },
    );
}

/// Import the notes of this folder.
pub(crate) fn show_for(s: &mut Shell, folder: PathBuf, tx: &mut Tx) {
    show(s, tx);
    if let Some(dialog) = dialog(s).filter(|d| !d.busy) {
        dialog.step = Step::Folder;
        look_at(s, folder);
    }
}

fn choose_target(_: &mut Shell, tx: &mut Tx) {
    let chosen = |s: &mut Shell, folder: PathBuf, _: &mut Tx| {
        if let Some(dialog) = dialog(s) {
            dialog.folder = Some(folder);
            dialog.error = None;
        }
    };
    parts::choose_folder("Folder for the vault", chosen, tx);
}

fn back(s: &mut Shell, _: &mut Tx) {
    if let Some(dialog) = dialog(s).filter(|d| !d.busy) {
        dialog.error = None;
        dialog.step = match dialog.step {
            Step::Source | Step::Folder => Step::Source,
            Step::Target => Step::Folder,
            Step::Preview => Step::Target,
        };
    }
}

fn next(s: &mut Shell, _: &mut Tx) {
    let Some(dialog) = slot::get::<Import>(s) else {
        return;
    };
    if !dialog.ready(s.get::<Vaults>()) {
        return;
    }
    let step = dialog.step;
    let target = dialog.target(s.get::<Vaults>());
    let Some(dialog) = self::dialog(s) else {
        return;
    };
    dialog.error = None;
    match (step, target) {
        (Step::Source, _) => dialog.step = Step::Folder,
        (Step::Folder, _) => dialog.step = Step::Target,
        (Step::Target, Some(target)) => read(s, target),
        (Step::Preview, Some(target)) => import(s, target),
        _ => {}
    }
}

/// Read the notes and say what an import would do.
fn read(s: &mut Shell, target: Target) {
    let Some(dialog) = dialog(s) else {
        return;
    };
    let Some(source) = dialog.source.clone() else {
        return;
    };
    let format = dialog.format;
    dialog.busy = true;
    s.spawn(
        Lane::Free,
        move |b| {
            let plan = vault_import::plan_import(&source, Some(format))?;
            let repeat = match check(b, &plan, &target)? {
                Some(vault) => vault_import::check_repeat(&vault, &plan).err(),
                None => None,
            };
            Ok(Preview {
                report: plan.report(),
                plan: Arc::new(plan),
                repeat,
            })
        },
        |s, read: Result<Preview, String>, _| {
            let Some(dialog) = self::dialog(s) else {
                return;
            };
            dialog.busy = false;
            match read {
                Ok(preview) => {
                    dialog.preview = Some(preview);
                    dialog.step = Step::Preview;
                    dialog.again = false;
                    dialog.open.clear();
                }
                Err(e) => dialog.error = Some(e),
            }
        },
    );
}

/// Whether the notes may go there. Answers the vault, if there is one.
fn check(b: &Backend, plan: &ImportPlan, target: &Target) -> Result<Option<VaultContext>, String> {
    match target {
        Target::New { folder, .. } => {
            vault::check_new_vault_dir(folder)?;
            vault_import::check_target_outside_source(&plan.source, folder)?;
            Ok(None)
        }
        Target::Existing(id) => {
            let path =
                vault::get_vault_path(b.dirs(), id).ok_or("The vault is not in the list.")?;
            vault_import::check_target_outside_source(&plan.source, &path)?;
            layout::require_vault(&path)?;
            Ok(Some(context(b, &path)))
        }
    }
}

fn context(b: &Backend, vault: &Path) -> VaultContext {
    VaultContext {
        vault_path: vault.to_owned(),
        global: b.dirs().clone(),
    }
}

fn import(s: &mut Shell, target: Target) {
    let Some(dialog) = dialog(s) else {
        return;
    };
    let Some(plan) = dialog.preview.as_ref().map(|p| p.plan.clone()) else {
        return;
    };
    dialog.busy = true;
    dialog.progress = None;
    let (force, feed) = (dialog.again, dialog.feed.clone());
    s.spawn(
        Lane::Free,
        move |b| run(b, &plan, target, force, &feed),
        |s, imported, tx| match imported {
            Ok(id) => {
                slot::hide::<Import>(s);
                list::open_new(s, id, tx);
            }
            Err(e) => {
                if let Some(dialog) = self::dialog(s) {
                    dialog.busy = false;
                    // The notes may have come into the vault since the preview.
                    dialog.error = Some(repeat_text(&e).to_owned());
                }
            }
        },
    );
}

/// Every check comes before the first thing is written.
fn run(
    b: &Backend,
    plan: &ImportPlan,
    target: Target,
    force: bool,
    feed: &Feed<Progress>,
) -> Result<String, String> {
    let there = check(b, plan, &target)?;
    let (id, vault) = match (target, there) {
        (Target::Existing(id), Some(vault)) => (id, vault),
        (Target::New { folder, name }, _) => {
            let made = new_vault::make(b, &name, &folder.display().to_string())?;
            (made.id, context(b, &made.path))
        }
        (Target::Existing(_), None) => return Err("The vault is not in the list.".to_owned()),
    };
    let known = plan.report().warnings.len();
    let options = ImportOptions { force };
    let report = vault_import::run_import_with_progress(&vault, plan, options, &mut |p| {
        feed.send(p, b);
    })?;
    // The preview showed those of the plan.
    let news: Vec<_> = report.warnings.into_iter().skip(known).collect();
    if !news.is_empty() {
        b.notify(cerbruno_backend::Notice::Warnings(news));
    }
    Ok(id)
}

fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let enter = ev.key == Key::Enter;
    if enter {
        next(s, tx);
    }
    enter
}

// Drawing.

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(dialog) = slot::get::<Import>(s) else {
        return;
    };
    let k = cx.kit();
    let vaults = s.get::<Vaults>();
    let busy = dialog.busy;
    let mut menu = Vec::new();
    let name = STEPS[dialog.step as usize].1;
    let content = match dialog.step {
        Step::Source => source_view(dialog, &k),
        Step::Folder => folder_view(dialog, &k),
        Step::Target => target_view(dialog, vaults, &s.get::<Choosing>().0, &k, &mut menu),
        Step::Preview => preview_view(dialog, &k),
    };
    // Has the focus when a step begins, so that Enter goes on.
    let content = parts::body(content)
        .key(format!("vaults-import-{}", name.to_lowercase()))
        .role("group")
        .label(name)
        .focusable(true)
        .autofocus()
        .no_focus_ring();
    let preview = dialog.step == Step::Preview;
    let progress = (preview && busy).then(|| progress_view(dialog.progress.as_ref(), &k));
    let error = dialog.error.as_ref().map(|e| parts::error(&k, e));
    let body = [steps_view(dialog.step, &k), content]
        .into_iter()
        .chain(progress)
        .chain(error);
    let label = match (preview, busy) {
        (true, true) => "Importing…",
        (true, false) => "Import",
        (false, true) => "Reading…",
        (false, false) => "Next",
    };
    let back = (dialog.step != Step::Source).then(|| {
        widgets::secondary("Back")
            .disabled(busy)
            .on_press(back)
            .build(&k)
            .key("vaults-import-back")
    });
    let go = widgets::primary(label)
        .disabled(!dialog.ready(vaults))
        .on_press(next)
        .build(&k)
        .key("vaults-import-next");
    let hint = if preview {
        "↵ to import   esc to close"
    } else {
        "↵ next   esc to close"
    };
    widgets::dialog("vaults-import", "Import vault")
        .body_scrollable(true)
        .child(parts::body(body))
        .footer(widgets::footer(&k, hint, back.into_iter().chain([go])))
        .close_disabled(busy)
        .click_outside(!busy)
        .on_key(on_key)
        .on_close_tx(close)
        .build(&k, layer);
    layer.extend(menu);
}

fn steps_view(now: Step, k: &Kit) -> El {
    let steps = STEPS.iter().enumerate().map(|(i, (step, name))| {
        let ink = match (*step as usize).cmp(&(now as usize)) {
            std::cmp::Ordering::Less => k.c.text_muted,
            std::cmp::Ordering::Equal => k.c.text_base,
            std::cmp::Ordering::Greater => k.c.text_faint,
        };
        let font = if *step == now {
            k.ty.ui_medium
        } else {
            k.ty.ui
        };
        text(format!("{} {name}", i + 1)).font(font).color(ink)
    });
    row().w_full().gap(16.0).children(steps)
}

fn source_view(dialog: &Import, k: &Kit) -> Vec<El> {
    let mut group = RadioGroup::new()
        .key("vaults-import-app")
        .label("App")
        .hide_label()
        .gap(10.0);
    for (format, hint) in FORMATS {
        let item = RadioItem::new(format.display_name(), dialog.format == format)
            .key(format!("vaults-import-{format}"))
            .description(hint)
            .on_select(move |s: &mut Shell| {
                if let Some(dialog) = self::dialog(s) {
                    dialog.format = format;
                }
            });
        group = group.item(item);
    }
    vec![
        group.build(k),
        parts::hint(
            k,
            "Your notes are only read. The source folder is never changed.",
        ),
    ]
}

/// A folder that is chosen and not typed.
fn chosen_folder(
    key: &str,
    label: &str,
    placeholder: &str,
    folder: Option<&Path>,
    choose: fn(&mut Shell, &mut Tx),
    k: &Kit,
) -> El {
    let shown = TextEdit::new(folder.map(|f| f.display().to_string()).unwrap_or_default());
    let field = parts::input(&shown, label)
        .placeholder(placeholder.to_owned())
        .read_only(true)
        .build(k)
        .key(format!("vaults-import-{key}-path"));
    let button = widgets::secondary("Choose…")
        .on_press(choose)
        .build(k)
        .key(format!("vaults-import-{key}-choose"));
    parts::with_button(field, button)
}

fn folder_view(dialog: &Import, k: &Kit) -> Vec<El> {
    let app = dialog.format.display_name();
    let label = format!("{app} folder");
    let source = dialog.source.as_deref();
    let field = chosen_folder(
        "source",
        &label,
        "No folder chosen",
        source,
        choose_source,
        k,
    );
    let about = source.map(|_| match &dialog.found {
        Found::Looking => parts::hint(k, "Looking…"),
        Found::Refused(why) => parts::error(k, why),
        Found::Unknown => parts::hint(
            k,
            format!(
                "This does not look like an Obsidian or a Tolaria vault. Its notes are read as {app} notes."
            ),
        ),
        Found::App(found) if found.format == dialog.format => {
            parts::hint(k, format!("Detected {app} ({}).", found.reason))
        }
        Found::App(found) => {
            let format = found.format;
            let other = format.display_name();
            let switch = parts::link(k, &format!("Switch to {other}"))
                .key("vaults-import-switch")
                .on_press(move |s: &mut Shell| {
                    if let Some(dialog) = self::dialog(s) {
                        dialog.format = format;
                    }
                });
            let words = text(format!("This looks like a {other} vault."))
                .font(k.ty.ui)
                .color(k.c.text_base);
            row()
                .w_full()
                .flex_wrap()
                .gap(8.0)
                .center_y()
                .child(
                    icon(&icons::TRIANGLE_ALERT, 15.0)
                        .color(k.c.warning.icon)
                        .a11y_hidden(),
                )
                .child(words)
                .child(switch)
        }
    });
    // The field shows only the start of a long path.
    let whole = source.map(|folder| parts::path(k, folder));
    vec![parts::field(
        k,
        &label,
        field,
        whole.into_iter().chain(about),
    )]
}

fn target_view(
    dialog: &Import,
    vaults: &Vaults,
    choosing: &SelectState,
    k: &Kit,
    menu: &mut Vec<El>,
) -> Vec<El> {
    let item = |label: &str, new: bool| {
        RadioItem::new(label, dialog.new == new)
            .key(format!(
                "vaults-import-into-{}",
                if new { "new" } else { "existing" }
            ))
            .on_select(move |s: &mut Shell| {
                if let Some(dialog) = self::dialog(s) {
                    dialog.new = new;
                    dialog.error = None;
                }
            })
    };
    let mut group = RadioGroup::new()
        .key("vaults-import-into")
        .label("Where the notes go")
        .hide_label()
        .item(item("Create a new vault", true));
    if !vaults.list.is_empty() {
        group = group.item(item("Add to an existing vault", false));
    }
    let mut body = vec![group.build(k)];
    if dialog.new {
        let folder = dialog.new_folder();
        let label = "Folder to keep the vault in";
        let field = chosen_folder("target", label, label, folder.as_deref(), choose_target, k);
        // The field shows only the start of a long path.
        let whole = folder.map(|f| parts::hint(k, format!("The vault will be {}", f.display())));
        let name = parts::input(&dialog.name, "Vault name")
            .disabled(dialog.busy)
            .on_edit_opt(|s: &mut Shell| self::dialog(s).map(|d| &mut d.name))
            .on_submit(next)
            .build(k)
            .key("vaults-import-name");
        let problem = vault_folder::slug(&dialog.name.text_with_preedit()).is_err();
        let problem = problem.then(|| parts::hint(k, "The name needs a letter or a digit."));
        body.push(parts::field(k, "Folder", field, whole));
        body.push(parts::field(k, "Vault name", name, problem));
        return body;
    }
    let options = vaults
        .list
        .iter()
        .map(|v| SelectOption::new(&v.id, &v.name).detail(v.path.display().to_string()));
    let current = dialog.existing(vaults);
    let select = Select::options("vaults-import-existing", options)
        .label("Existing vault")
        .appearance(SelectAppearance::Field)
        .fill()
        .current(current.as_deref())
        .open_state(choosing, |s: &mut Shell| &mut s.get_mut::<Choosing>().0)
        .on_choose(|s: &mut Shell, id, _: &mut Tx| {
            if let Some(dialog) = self::dialog(s) {
                dialog.vault = Some(id.to_owned());
            }
        })
        .build(k, menu);
    body.push(parts::field(k, "Existing vault", select, None));
    body
}

fn preview_view(dialog: &Import, k: &Kit) -> Vec<El> {
    let Some(preview) = &dialog.preview else {
        return Vec::new();
    };
    let report = &preview.report;
    let mut body = vec![parts::words(k, summary(report)).key("vaults-import-summary")];
    let details = details(report).into_iter();
    let details = details.map(|(title, lines)| unfolding(dialog, title, &lines, k));
    body.push(col().w_full().gap(2.0).children(details));
    if let Some(repeat) = &preview.repeat {
        body.push(parts::error(k, repeat_text(repeat)));
        body.push(
            Checkbox::new(dialog.again)
                .label("Import again anyway (makes a second copy)")
                .wrap()
                .on_toggle(|s: &mut Shell| {
                    if let Some(dialog) = self::dialog(s) {
                        dialog.again = !dialog.again;
                    }
                })
                .build(k)
                .key("vaults-import-again"),
        );
    }
    body
}

/// Without the option of the command line that core names.
fn repeat_text(why: &str) -> &str {
    why.split("; pass --force").next().unwrap_or(why)
}

fn summary(report: &ImportReport) -> String {
    let canvases = match report.canvases {
        0 => String::new(),
        1 => ", 1 canvas".to_owned(),
        n => format!(", {n} canvases"),
    };
    format!(
        "{}{canvases} and {} ({}), {} rewritten, {}.",
        parts::plural(report.pages, "page"),
        parts::plural(report.attachments, "attachment"),
        sizes::size(report.attachment_bytes),
        parts::plural(report.links, "link"),
        parts::plural(report.relations, "relation"),
    )
}

/// A list of the preview: its key, its title and its lines.
type Lines = ((&'static str, String), Vec<String>);

/// What does not come over as it is. Lists with nothing in them are left out.
fn details(report: &ImportReport) -> Vec<Lines> {
    let some = |count: usize, one: &str, many: &str| {
        let words = if count == 1 { one } else { many };
        format!("{count} {words}")
    };
    let mut lists: Vec<Lines> = Vec::new();
    let mut add = |key, lines: Vec<String>, one: &str, many: &str| {
        if !lines.is_empty() {
            lists.push(((key, some(lines.len(), one, many)), lines));
        }
    };
    let unresolved = report.unresolved.iter();
    add(
        "unresolved",
        unresolved
            .map(|u| format!("{}: {}", u.note, u.link))
            .collect(),
        "unresolved link stays as text",
        "unresolved links stay as text",
    );
    let ambiguous = report.ambiguous.iter();
    add(
        "ambiguous",
        ambiguous
            .map(|a| format!("{}: {} → {}", a.note, a.link, a.chosen))
            .collect(),
        "link could mean several files",
        "links could mean several files",
    );
    let renamed = report.renamed_slugs.iter();
    add(
        "renamed",
        renamed
            .map(|r| format!("{}: {} → {}", r.note, r.from, r.to))
            .collect(),
        "page gets another short name",
        "pages get another short name",
    );
    let canvases = report.canvas_errors.iter();
    add(
        "canvases",
        canvases
            .map(|c| format!("{}: {}", c.canvas, c.error))
            .collect(),
        "canvas file not JSON Canvas, imported as an attachment",
        "canvas files not JSON Canvas, imported as attachments",
    );
    add("skipped", report.skipped.clone(), "skipped", "skipped");
    add(
        "unreferenced",
        report.unreferenced.clone(),
        "unreferenced file, imported as an attachment",
        "unreferenced files, imported as attachments",
    );
    let broken = report.frontmatter_errors.iter();
    let broken = broken.map(|f| format!("{}: {}", f.note, f.error));
    add(
        "warnings",
        broken.chain(report.warnings.iter().cloned()).collect(),
        "warning",
        "warnings",
    );
    lists
}

fn unfolding(dialog: &Import, title: (&'static str, String), lines: &[String], k: &Kit) -> El {
    let (key, title) = title;
    let open = dialog.open.contains(&key);
    let arrow = if open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let words = title.clone();
    let mut head = Button::new(title)
        .leading(icon(arrow, 14.0).color(k.c.icon_muted).a11y_hidden())
        .variant(ButtonVariant::Ghost)
        .expanded(open)
        .on_press(move |s: &mut Shell| {
            if let Some(dialog) = self::dialog(s) {
                if dialog.open.contains(&key) {
                    dialog.open.retain(|k| *k != key);
                } else {
                    dialog.open.push(key);
                }
            }
        });
    if k.touch_controls() {
        // A phone is narrower than some titles; the button has room for two lines.
        head = head.label_with(|font, ink| text(words).font(font).color(ink).wrap().shrink());
    }
    let mut head = head.build(k).key(format!("vaults-import-list-{key}"));
    if k.touch_controls() {
        head = head.shrink();
    }
    let shown = lines.iter().take(LINES).cloned();
    let more = lines.len().saturating_sub(LINES);
    let more = (more > 0).then(|| format!("and {more} more"));
    let lines = shown.chain(more).map(|line| parts::hint(k, line));
    let list = open.then(|| col().w_full().pl(20.0).gap(2.0).children(lines));
    // In a row the button is as wide as its words, and starts at the left.
    let head = row().w_full().child(head);
    col().w_full().gap(2.0).child(head).children(list)
}

fn fraction(progress: Option<&Progress>) -> f32 {
    let Some(p) = progress else {
        return 0.0;
    };
    let within = p.done.min(p.total) as f32 / p.total.max(1) as f32;
    match p.phase {
        "staging" => within * 0.45,
        "committing" => 0.45 + within * 0.45,
        _ => 0.95,
    }
}

fn phase(progress: Option<&Progress>) -> String {
    let Some(p) = progress else {
        return "Reading notes…".to_owned();
    };
    match p.phase {
        "staging" => format!("Preparing {} of {}", p.done, p.total),
        "committing" => format!("Adding to the vault {} of {}", p.done, p.total),
        _ => "Updating the search index…".to_owned(),
    }
}

fn progress_view(progress: Option<&Progress>, k: &Kit) -> El {
    let phase = phase(progress);
    col()
        .w_full()
        .gap(6.0)
        .child(
            Bar::new(Some(fraction(progress)))
                .label("Import progress")
                .value_text(phase.clone())
                .build(k)
                .key("vaults-import-bar"),
        )
        .child(parts::hint(k, phase))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(phase: &'static str, done: usize) -> Progress {
        Progress {
            phase,
            done,
            total: 137,
        }
    }

    #[test]
    fn the_bar_goes_forward_through_the_phases() {
        let steps = [
            None,
            Some(at("staging", 137)),
            Some(at("committing", 1)),
            Some(at("committing", 137)),
            Some(at("indexing", 0)),
        ];
        let bar = steps.iter().map(|p| fraction(p.as_ref()));
        assert!(bar.is_sorted_by(|a, b| a < b));
    }

    #[test]
    fn each_phase_has_its_words() {
        assert_eq!(phase(None), "Reading notes…");
        assert_eq!(phase(Some(&at("staging", 2))), "Preparing 2 of 137");
        assert_eq!(
            phase(Some(&at("committing", 2))),
            "Adding to the vault 2 of 137"
        );
        assert_eq!(
            phase(Some(&at("indexing", 0))),
            "Updating the search index…"
        );
    }

    #[test]
    fn the_person_is_not_told_about_the_command_line() {
        let why = "/notes was already imported into this vault on 2026-12-07 as obsidian (ontology x); pass --force to import a second copy";
        assert!(repeat_text(why).ends_with("(ontology x)"));
    }
}
