//! Vault info: where a vault is, what takes its space, what is in it, and its
//! repository.

use cerbo_core::vault::{self, Vault};
use cerbo_core::vault_folder;
use cerbo_core::vault_stats::{self, GitSummary, VaultStats};
use cerbruno_shell::{Colors, DocState, GitFacts, Lane, Shell, icons, selectable, widgets};
use rune::{Color, Cx, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx};

use crate::list::{self, Vaults};
use crate::setup::{self, Setup, Step};
use crate::sizes::{self, Part};
use crate::{identity, moving, parts, slot};

pub(crate) struct Info {
    pub vault: String,
    /// `None` until they are counted.
    stats: Option<VaultStats>,
    /// Why it could not be counted.
    error: Option<String>,
    rename: Option<Rename>,
    pub setup: Option<Setup>,
}

struct Rename {
    name: TextEdit,
    busy: bool,
    error: Option<String>,
}

/// Show the info of the open vault.
pub(crate) fn show_open(s: &mut Shell, tx: &mut Tx) {
    if let Some(id) = s.vault().map(|v| v.id.clone()) {
        show(s, id, tx);
    }
}

pub(crate) fn show(s: &mut Shell, vault: String, tx: &mut Tx) {
    let info = Info {
        vault,
        stats: None,
        error: None,
        rename: None,
        setup: None,
    };
    slot::show(s, info, tx);
    list::reload(s);
    count(s);
}

fn is_busy(info: &Info) -> bool {
    info.rename.as_ref().is_some_and(|r| r.busy) || info.setup.as_ref().is_some_and(|s| s.busy)
}

pub(crate) fn close(s: &mut Shell, _: &mut Tx) {
    if slot::get::<Info>(s).is_some_and(|info| !is_busy(info)) {
        slot::hide::<Info>(s);
    }
}

/// Count again. The old numbers stay until then.
pub(crate) fn count(s: &mut Shell) {
    let Some(vault) = slot::get::<Info>(s).map(|info| info.vault.clone()) else {
        return;
    };
    let id = vault.clone();
    s.spawn(
        Lane::Free,
        move |b| {
            let root =
                vault::get_vault_path(b.dirs(), &id).ok_or("The vault is not in the list.")?;
            vault_stats::vault_stats(b.dirs(), &root)
        },
        move |s, counted, _| {
            let Some(info) = slot::get_mut::<Info>(s).filter(|info| info.vault == vault) else {
                return;
            };
            match counted {
                Ok(stats) => {
                    info.stats = Some(stats);
                    info.error = None;
                }
                Err(e) => info.error = Some(e),
            }
        },
    );
}

// The name.

fn renaming(s: &mut Shell) -> Option<&mut Rename> {
    slot::get_mut::<Info>(s)?.rename.as_mut()
}

fn start_rename(s: &mut Shell) {
    let Some(info) = slot::get::<Info>(s) else {
        return;
    };
    let vault = s.get::<Vaults>().find(&info.vault);
    let name = setup::selected(vault.map_or("", |v| &v.name));
    if let Some(info) = slot::get_mut::<Info>(s) {
        info.rename = Some(Rename {
            name,
            busy: false,
            error: None,
        });
    }
}

fn cancel_rename(s: &mut Shell, _: &mut Tx) {
    if renaming(s).is_some_and(|r| !r.busy)
        && let Some(info) = slot::get_mut::<Info>(s)
    {
        info.rename = None;
    }
}

/// The folder moves once every edit in it is saved. The form is not busy before
/// that: when a save fails, nothing comes of this.
fn rename(s: &mut Shell, tx: &mut Tx) {
    if renaming(s).is_some_and(|r| !r.busy) {
        s.after_flush(rename_now, tx);
    }
}

fn rename_now(s: &mut Shell, tx: &mut Tx) {
    let Some(form) = renaming(s).filter(|r| !r.busy) else {
        return;
    };
    let name = form.name.text_with_preedit().trim().to_owned();
    if vault_folder::slug(&name).is_err() {
        form.error = Some("The name needs a letter or a digit.".to_owned());
        return;
    }
    form.busy = true;
    form.error = None;
    let Some(id) = slot::get::<Info>(s).map(|info| info.vault.clone()) else {
        return;
    };
    let done = |s: &mut Shell, renamed: Result<(), String>, _: &mut Tx| {
        if let Some(info) = slot::get_mut::<Info>(s) {
            match (renamed, &mut info.rename) {
                (Ok(()), rename) => *rename = None,
                (Err(e), Some(rename)) => {
                    rename.busy = false;
                    rename.error = Some(e);
                }
                (Err(_), None) => {}
            }
        }
        count(s);
    };
    moving::rename(s, id, name, done, tx);
}

fn rename_view(form: &Rename, k: &Kit) -> El {
    let name = parts::input(&form.name, "Vault name")
        .disabled(form.busy)
        .invalid(form.error.is_some())
        .autofocus()
        .on_edit_opt(|s: &mut Shell| renaming(s).map(|r| &mut r.name))
        .on_submit(rename)
        .build(k)
        .key("vaults-info-name");
    let hint = vault_folder::folder_name(form.name.text_with_preedit().trim())
        .map(|folder| {
            format!("Its folder becomes {folder} (a vault inside a code project keeps its folder).")
        })
        .unwrap_or_else(|_| "The name needs a letter or a digit.".to_owned());
    let error = form.error.as_ref().map(|e| parts::error(k, e));
    let label = if form.busy { "Renaming…" } else { "Rename" };
    let buttons = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(parts::cancel(k, form.busy, cancel_rename).key("vaults-info-rename-cancel"))
        .child(
            widgets::primary(label)
                .disabled(form.busy)
                .on_press(rename)
                .build(k)
                .key("vaults-info-rename-save"),
        );
    let below = error.into_iter().chain([parts::hint(k, hint)]);
    col()
        .key("vaults-info-rename-form")
        .w_full()
        .gap(10.0)
        // The field itself would let Esc through to the dialog.
        .on_key_preview(on_key)
        .child(parts::field(k, "Vault name", name, below))
        .child(buttons)
}

// What else the person does here.

fn remove(s: &mut Shell, tx: &mut Tx) {
    let Some(id) = slot::get::<Info>(s).map(|info| info.vault.clone()) else {
        return;
    };
    if slot::free(s, tx) {
        list::ask_remove(s, vec![id]);
    }
}

/// Esc leaves an open field first and the dialog second.
fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if identity::is_open(s) {
        return false;
    }
    if ev.key == Key::Escape && renaming(s).is_some() {
        cancel_rename(s, tx);
        return true;
    }
    setup::on_key(s, ev, tx)
}

// Drawing.

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(info) = slot::get::<Info>(s) else {
        return;
    };
    let k = cx.kit();
    let vault = s.get::<Vaults>().find(&info.vault);
    let name = vault.map_or("Vault info", |v| &v.name);
    let mut body = Vec::new();
    if let Some(form) = &info.rename {
        body.push(rename_view(form, &k));
    }
    if info.rename.is_some() || info.setup.is_some() {
        body.extend(unsaved(s).map(|why| parts::error(&k, &why)));
    }
    body.extend(vault.map(|v| place(v, &k)));
    body.extend(info.error.as_ref().map(|e| parts::error(&k, e)));
    match &info.stats {
        Some(stats) => {
            body.push(disk_view(stats, &k));
            body.push(objects_view(stats, &k));
            let open = s.vault().is_some_and(|v| v.id == info.vault);
            let facts = s.facts().git.as_ref().filter(|_| open);
            body.push(git_view(info, stats.git.as_ref(), facts, &k));
        }
        None if info.error.is_none() => {
            body.push(
                parts::hint(&k, "Counting…")
                    .role("status")
                    .label("Counting…"),
            );
        }
        None => {}
    }
    let busy = is_busy(info);
    let pencil = IconButton::new(&icons::PENCIL)
        .variant(IconButtonVariant::Ghost)
        .label("Rename vault")
        .help("Rename vault")
        .disabled(busy || info.rename.is_some() || vault.is_none())
        .on_press(start_rename)
        .build(&k)
        .key("vaults-info-rename");
    let buttons = [
        widgets::secondary("Remove from list")
            .disabled(busy || vault.is_none())
            .on_press(remove)
            .build(&k)
            .key("vaults-info-remove"),
        widgets::primary("Close")
            .disabled(busy)
            .on_press(close)
            .build(&k)
            .key("vaults-info-close"),
    ];
    widgets::dialog("vaults-info", name.to_owned())
        .width(620.0)
        .body_scrollable(true)
        .header_action(pencil)
        .child(parts::body(body).gap(18.0))
        .footer(widgets::footer(&k, "Esc to close", buttons))
        .close_disabled(busy)
        .on_key(on_key)
        .on_close_tx(close)
        .build(&k, layer);
}

/// Why nothing can be done with the vault yet: the dialog hides what the page
/// says about it.
fn unsaved(s: &Shell) -> Option<String> {
    match s.doc()?.state() {
        DocState::Failed(why) => Some(format!("The open page is not saved: {why}")),
        DocState::ChangedOutside => {
            Some("The open page is not saved: it was changed elsewhere.".to_owned())
        }
        _ => None,
    }
}

fn small_button(icon: &'static rune::Icon, label: &str) -> IconButton {
    IconButton::new(icon)
        .variant(IconButtonVariant::Ghost)
        .label(label.to_owned())
        .help(label.to_owned())
}

/// Where the vault is.
fn place(vault: &Vault, k: &Kit) -> El {
    let path = vault.path.display().to_string();
    let root = vault.path.clone();
    let copy = small_button(&icons::COPY, "Copy path")
        .on_press(move |_: &mut Shell, tx: &mut Tx| tx.copy(&path))
        .build(k)
        .key("vaults-info-copy");
    let show = small_button(&icons::FOLDER_OPEN, "Show in file manager")
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            if let Err(e) = tx.reveal_path(&root) {
                s.fail("Could not open the folder", e);
            }
        })
        .build(k)
        .key("vaults-info-show");
    let path = parts::path(k, &vault.path)
        .key("vaults-info-path")
        .help(format!("ID {}", vault.id));
    let line = row()
        .w_full()
        .gap(4.0)
        .center_y()
        .child(path.grow(1.0).min_w(0.0).shrink())
        .child(copy)
        .child(show);
    if !k.touch_controls() {
        return line;
    }
    // A finger cannot rest on the path to see this.
    let id = parts::hint(k, format!("ID {}", vault.id));
    col().w_full().gap(4.0).child(line).child(id)
}

fn color(part: Part, k: &Kit) -> Color {
    let colors = k.ext::<Colors>();
    let hues = colors.context;
    match part {
        Part::Pages => hues.sky,
        Part::Metadata => hues.violet,
        Part::Structured => hues.emerald,
        Part::Attachments => hues.amber,
        Part::Trash => colors.destructive,
        Part::History => hues.other,
        Part::Lfs => hues.indigo,
        Part::Other => k.c.icon_muted.alpha(0.4),
    }
}

/// How much disk the vault takes, and what for.
fn disk_view(stats: &VaultStats, k: &Kit) -> El {
    let shares = sizes::parts(stats);
    let whole: u64 = shares.iter().map(|(_, bytes)| bytes).sum();
    let line = |part: Part, bytes| {
        format!(
            "{}: {} ({})",
            part.label(),
            sizes::size(bytes),
            sizes::share(bytes, whole)
        )
    };
    let names = shares.iter().map(|(part, bytes)| {
        let size = sizes::size(*bytes);
        format!("{} {size}", part.label())
    });
    let segments = shares.iter().map(|(part, bytes)| {
        // A part that is there can be seen, however small it is.
        el().grow(*bytes as f32 / whole.max(1) as f32)
            .flex_basis(0.0)
            .min_w(3.0)
            .h_full()
            .fill(color(*part, k))
            .help(line(*part, *bytes))
    });
    let bar = row()
        .key("vaults-info-sizes")
        .role("img")
        .label(format!(
            "Size on disk: {}",
            names.collect::<Vec<_>>().join(", ")
        ))
        .w_full()
        .h(10.0)
        .gap(1.0)
        .clip_rounded(5.0)
        .children(segments);
    let legend = shares.iter().map(|(part, bytes)| {
        let quiet = |words| text(words).font(k.ty.small).color(k.c.text_muted);
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(el().size(9.0, 9.0).radius(2.0).fill(color(*part, k)))
            .child(
                text(part.label())
                    .font(k.ty.small)
                    .color(k.c.text_base)
                    .grow(1.0),
            )
            .child(quiet(sizes::size(*bytes)))
            .child(
                row()
                    .w(40.0)
                    .justify_end()
                    .child(quiet(sizes::share(*bytes, whole))),
            )
    });
    let files = parts::plural(stats.disk.files as usize, "file");
    let total = format!("{} · {files}", sizes::size(whole));
    let outside = stats
        .git
        .as_ref()
        .is_some_and(|git| git.submodule)
        .then(|| {
            parts::hint(
                k,
                "Git history lives outside the vault, in the code project's repository.",
            )
        });
    parts::section("Size on disk", Some(total), k)
        .child(bar)
        .child(col().w_full().gap(4.0).children(legend))
        .children(outside)
}

fn objects_view(stats: &VaultStats, k: &Kit) -> El {
    let counts = &stats.objects;
    let types = sizes::types(&counts.by_type);
    let mut chips: Vec<String> = types.iter().map(|(t, n)| format!("{n} {t}")).collect();
    if counts.trashed > 0 {
        chips.push(format!("{} in trash", counts.trashed));
    }
    if counts.not_downloaded > 0 {
        chips.push(format!("{} not downloaded", counts.not_downloaded));
    }
    let chips = chips.into_iter().map(|words| {
        row()
            .px(8.0)
            .py(3.0)
            .radius(6.0)
            .border(1.0, k.c.border_base)
            .child(text(words).font(k.ty.small).color(k.c.text_base))
    });
    parts::section("Objects", Some(counts.total.to_string()), k)
        .child(row().w_full().flex_wrap().gap(6.0).children(chips))
}

/// A line of the git section: what it is, and its value.
fn line(name: &str, value: El, k: &Kit) -> El {
    row()
        .key(format!("line-{name}"))
        .w_full()
        .gap(12.0)
        .min_h(24.0)
        .items_baseline()
        .child(
            text(name.to_owned())
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .w(100.0)
                .truncate(),
        )
        .child(value.grow(1.0).min_w(0.0).shrink())
}

fn value(words: impl Into<String>, k: &Kit) -> El {
    let words = text(words.into())
        .font(k.ty.ui)
        .color(k.c.text_base)
        .wrap_anywhere();
    selectable(words, k)
}

fn git_view(info: &Info, git: Option<&GitSummary>, facts: Option<&GitFacts>, k: &Kit) -> El {
    let button = |label: &str, step: Step, url: String| {
        widgets::secondary(label)
            .on_press(move |s: &mut Shell, tx: &mut Tx| setup::start(s, step, &url, tx))
            .build(k)
            .key("vaults-info-setup")
    };
    let form = info.setup.as_ref().map(|form| setup::view(form, k));
    let asking = form.is_some();
    let section = parts::section("Git", None, k);
    let Some(git) = git else {
        let enable = row().child(button("Enable git", Step::Enable, String::new()));
        return section
            .child(parts::hint(k, "This vault is not in git."))
            .child(form.unwrap_or(enable));
    };
    let mut lines = Vec::new();
    let mut add = |name: &str, words: String| lines.push(line(name, value(words, k), k));
    let branch = git.branch.as_deref().unwrap_or("detached HEAD");
    add("Branch", branch.to_owned());
    add("Commits", git.commit_count.to_string());
    if let Some(last) = &git.last_commit {
        let short = last.commit.get(..7).unwrap_or(&last.commit);
        let date = sizes::date(&last.date);
        add(
            "Last commit",
            format!("{short} {} · {}, {date}", last.subject, last.author),
        );
    }
    if let Some(first) = git.first_commit.as_ref().filter(|_| git.commit_count > 1) {
        add("First commit", sizes::date(&first.date).to_owned());
    }
    if let Some(facts) = facts {
        let changes = match facts.changes {
            0 => "No changes".to_owned(),
            n => parts::plural(n, "change"),
        };
        add("Uncommitted", changes);
        if facts.has_remote && (facts.ahead.is_some() || facts.behind.is_some()) {
            let (push, pull) = (facts.ahead.unwrap_or(0), facts.behind.unwrap_or(0));
            add("Remote", format!("{push} to push, {pull} to pull"));
        }
    }
    let with_button = |words: &str, button: El| {
        row()
            .flex_wrap()
            .gap(8.0)
            .items_baseline()
            // With less than that the button goes below.
            .child(value(words, k).grow(1.0).min_w(120.0).shrink())
            .children((!asking).then_some(button))
    };
    for remote in &git.remotes {
        let value = if remote.name == "origin" {
            let change = button("Change", Step::Change, remote.url.clone());
            with_button(&remote.url, change)
        } else {
            value(&remote.url, k)
        };
        let key = format!("remote-{}", remote.name);
        lines.push(line(&remote.name, value, k).key(key));
    }
    if git.remotes.iter().all(|r| r.name != "origin") {
        let add = button("Add remote", Step::Add, String::new());
        let line = line("Remote", with_button("none", add), k);
        lines.push(line.key("remote-none"));
    }
    if git.submodule {
        let words = format!("submodule, {}", git.git_dir);
        lines.push(line("Repository", value(words, k), k));
    }
    section
        .child(col().w_full().gap(2.0).children(lines))
        .children(form)
}
