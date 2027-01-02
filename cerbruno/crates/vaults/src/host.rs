//! Files outside the vault: whether agents may use them, and which folders
//! they may use without asking.

use std::path::Path;

use cerbo_core::agent;
use cerbo_core::host_access::{HostPath, HostSettings};
use cerbruno_shell::{Confirm, Shell, icons, widgets};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Switch};

use crate::agent::{Settings, change};
use crate::{parts, slot};

const ON: &str = "The agent will be able to read, and where you allow it write, files outside this vault. Paths on your list open without asking; any other path asks you for each action. Your credentials (~/.ssh, ~/.gnupg, ~/.aws) and Cerbo’s own files stay closed. This reduces isolation: keep the list short.";
const OFF: &str = "Off: the agent can only reach this vault. Turn it on to let it read, and where you allow it write, files elsewhere.";

fn summary(host: &HostSettings) -> String {
    match host.paths.len() {
        _ if !host.enabled => "Off".to_owned(),
        0 => "Host access on: every path asks".to_owned(),
        n => format!(
            "Host access on: {}, others ask",
            parts::plural(n, "allowed path")
        ),
    }
}

fn host(s: &Shell) -> Option<&HostSettings> {
    Some(&slot::get::<Settings>(s)?.read.as_ref()?.host)
}

fn toggle(s: &mut Shell) {
    let Some(on) = host(s).map(|host| !host.enabled) else {
        return;
    };
    let store = move |s: &mut Shell| {
        change(
            s,
            move |dirs, vault| agent::set_host_enabled(dirs, &vault.id, on),
            |settings, ()| settings.warning = None,
        );
    };
    if !on {
        return store(s);
    }
    let ask = Confirm {
        title: "Let the agent use files outside the vault?".into(),
        text: ON.into(),
        yes: "Allow".into(),
        danger: false,
    };
    s.confirm(ask, move |s, _| store(s));
}

/// Allow a folder, after a question when the agent may write there.
fn allow(s: &mut Shell, path: String, write: bool) {
    let shown = path.clone();
    let store = move |s: &mut Shell| {
        change(
            s,
            move |dirs, vault| agent::add_host_path_checked(dirs, &vault.id, &path, write),
            |settings, accepted| settings.warning = accepted.warning,
        );
    };
    if !write {
        return store(s);
    }
    let ask = Confirm {
        title: "Let the agent write files?".into(),
        text: format!(
            "The agent will be able to create and replace files under {shown} without asking."
        ),
        yes: "Allow".into(),
        danger: false,
    };
    s.confirm(ask, move |s, _| store(s));
}

fn set_write(s: &mut Shell, path: &Path, write: bool) {
    allow(s, path.display().to_string(), write);
}

fn remove(s: &mut Shell, path: &Path) {
    let path = path.to_owned();
    change(
        s,
        move |dirs, vault| agent::remove_host_path(dirs, &vault.id, &path),
        |settings, _| settings.warning = None,
    );
}

/// Allow the folder in the field.
fn add(s: &mut Shell, _: &mut Tx) {
    let Some(settings) = slot::get::<Settings>(s) else {
        return;
    };
    let path = settings.folder.text.trim().to_owned();
    let write = settings.folder_write;
    if path.is_empty() {
        return;
    }
    allow(s, path, write);
}

fn browse(_: &mut Shell, tx: &mut Tx) {
    let chosen = |s: &mut Shell, folder: std::path::PathBuf, _: &mut Tx| {
        if let Some(settings) = slot::get_mut::<Settings>(s) {
            settings.folder = TextEdit::new(folder.display().to_string());
        }
    };
    parts::choose_folder("Folder to allow", chosen, tx);
}

pub(crate) fn view(settings: &Settings, host: &HostSettings, k: &Kit) -> El {
    let switch = Switch::new(host.enabled)
        .key("vaults-host-switch")
        .label("Let the agent use files outside the vault")
        .on_toggle(toggle)
        .build(k);
    let section = parts::section("Files outside the vault", Some(summary(host)), k).child(switch);
    if !host.enabled {
        return section.child(parts::hint(k, OFF));
    }
    let list = if host.paths.is_empty() {
        parts::hint(k, "No path is open: the agent asks you for every file.")
    } else {
        let rows = host.paths.iter().enumerate();
        col()
            .role("list")
            .label("Allowed paths")
            .w_full()
            .gap(4.0)
            .children(rows.map(|(i, path)| path_row(i, path, k)))
    };
    let warning = settings.warning.as_ref().map(|why| {
        parts::hint(k, why.clone())
            .role("alert")
            .label(why.clone())
            .color(k.c.warning.fg)
    });
    section
        .child(list)
        .child(form(settings, k))
        .children(warning)
}

fn path_row(i: usize, path: &HostPath, k: &Kit) -> El {
    let shown = path.path.display().to_string();
    let quiet = |words: &str| {
        text(words.to_owned())
            .font(k.ty.small)
            .color(k.c.text_muted)
    };
    let write = {
        let (path, write) = (path.path.clone(), !path.write);
        move |s: &mut Shell| set_write(s, &path, write)
    };
    let gone = path.path.clone();
    let mode = if path.write {
        "read and write"
    } else {
        "read only"
    };
    let name = text(shown.clone()).font(k.ty.ui).color(k.c.text_base);
    // A finger cannot rest on the path to see all of it.
    let name = if k.touch_controls() {
        name.wrap_anywhere()
    } else {
        name.truncate()
    };
    let controls = row()
        .gap(8.0)
        .center_y()
        .child(quiet("Write"))
        .child(
            Switch::new(path.write)
                .key(format!("vaults-host-write-{i}"))
                .label(format!("Allow writing to {shown}"))
                .hide_label()
                .control_size(ControlSize::Small)
                .on_toggle(write)
                .build(k),
        )
        .child(row().w(92.0).child(quiet(mode)))
        .child(
            IconButton::new(&icons::TRASH2)
                .variant(IconButtonVariant::Ghost)
                .label(format!("Stop allowing {shown}"))
                .help(format!("Stop allowing {shown}"))
                .on_press(move |s: &mut Shell| remove(s, &gone))
                .build(k)
                .key(format!("vaults-host-remove-{i}")),
        );
    row()
        .key(format!("vaults-host-path-{i}"))
        .role("listitem")
        .label(format!("{shown}, {mode}"))
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .center_y()
        // With less than that the controls go below.
        .child(name.grow(1.0).min_w(160.0).help(shown.clone()))
        .child(controls)
}

fn form(settings: &Settings, k: &Kit) -> El {
    let field = parts::input(&settings.folder, "Folder to allow")
        .placeholder("/path/to/folder")
        .on_edit_opt(|s: &mut Shell| slot::get_mut::<Settings>(s).map(|x| &mut x.folder))
        .on_submit(add)
        .build(k)
        .key("vaults-host-folder");
    let browse = widgets::secondary("Browse…")
        .on_press(browse)
        .build(k)
        .key("vaults-host-browse");
    let write = Switch::new(settings.folder_write)
        .key("vaults-host-new-write")
        .label("Allow writing")
        .control_size(ControlSize::Small)
        .on_toggle(|s: &mut Shell| {
            if let Some(settings) = slot::get_mut::<Settings>(s) {
                settings.folder_write = !settings.folder_write;
            }
        })
        .build(k);
    let allow = widgets::secondary("Allow")
        .disabled(settings.folder.text.trim().is_empty())
        .on_press(add)
        .build(k)
        .key("vaults-host-allow");
    col()
        .w_full()
        .gap(8.0)
        .child(parts::with_button(field, browse))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(row().grow(1.0).child(write))
                .child(allow),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_says_how_open_the_computer_is() {
        let mut host = HostSettings::default();
        assert_eq!(summary(&host), "Off");
        host.enabled = true;
        assert_eq!(summary(&host), "Host access on: every path asks");
        host.paths.push(HostPath {
            path: "/a".into(),
            write: false,
        });
        assert_eq!(summary(&host), "Host access on: 1 allowed path, others ask");
        host.paths.push(HostPath {
            path: "/b".into(),
            write: true,
        });
        assert_eq!(
            summary(&host),
            "Host access on: 2 allowed paths, others ask"
        );
    }
}
