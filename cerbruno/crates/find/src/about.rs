//! What this program is and where it keeps its things, for bug reports.

use cerbo_core::{rpc, storage};
use cerbruno_shell::{Lane, LinkStatus, Shell, icons, selectable, widgets};
use rune::{El, TextStyle, Tx, col, icon, row, text};
use rune_kit::Kit;

use crate::window::{self, Window};

/// Set by the package; a build in the checkout has only the version.
pub const VERSION: &str = match option_env!("CERBO_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const COMMIT: Option<&str> = option_env!("CERBO_GIT_REV");
const DATE: Option<&str> = option_env!("CERBO_GIT_DATE");
const LICENSE: &str = "LGPL-3.0-or-later";

/// How long the button says that the text was copied, in seconds.
const COPIED: f64 = 1.5;

#[derive(Default)]
pub struct About {
    config: String,
    cache: String,
    /// `None` until it is read.
    storage: Option<String>,
    copied_until: Option<f64>,
}

pub fn show(s: &mut Shell, tx: &mut Tx) {
    window::show(s, Window::About, tx);
    s.insert(About::default());
    s.spawn(
        Lane::Files,
        |backend| {
            let dirs = backend.dirs();
            About {
                config: dirs.config_dir.display().to_string(),
                cache: dirs.cache_dir.display().to_string(),
                storage: Some(match storage::storage_dir(dirs) {
                    Ok(dir) => dir.display().to_string(),
                    Err(_) => "unknown".to_owned(),
                }),
                copied_until: None,
            }
        },
        |s, about, _| s.insert(about),
    );
}

pub fn tick(s: &mut Shell, clock: f64, _: &mut Tx) -> bool {
    let copied = &mut s.get_mut::<About>().copied_until;
    copied.take_if(|until| clock >= *until).is_some()
}

fn profile() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
}

fn version_line() -> String {
    match profile() {
        "debug" => format!("{VERSION} (debug)"),
        _ => VERSION.to_owned(),
    }
}

fn daemon(link: &LinkStatus) -> String {
    match link {
        LinkStatus::Connecting => "connecting…".to_owned(),
        LinkStatus::Connected { version, .. } => format!("connected, {version}"),
        LinkStatus::Unavailable(why) => format!("unavailable: {why}"),
    }
}

fn rows(s: &Shell) -> Option<Vec<(&'static str, String)>> {
    let about = s.get::<About>();
    let storage = about.storage.clone()?;
    let mut rows = vec![
        ("Version", VERSION.to_owned()),
        ("Commit", COMMIT.unwrap_or("unknown").to_owned()),
    ];
    // Only the day.
    rows.extend(DATE.map(|date| ("Commit date", date.chars().take(10).collect())));
    rows.extend([
        ("Build", profile().to_owned()),
        (
            "Platform",
            format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        ),
        ("Daemon", daemon(s.link())),
        ("Protocol", rpc::PROTOCOL_VERSION.to_string()),
        ("Config", about.config.clone()),
        ("Cache", about.cache.clone()),
        ("Vault storage", storage),
        ("License", LICENSE.to_owned()),
    ]);
    Some(rows)
}

fn copy(s: &mut Shell, tx: &mut Tx) {
    let Some(rows) = rows(s) else {
        return;
    };
    let mut all = format!("Cerbo {}", version_line());
    for (name, value) in rows {
        all += &format!("\n{name}: {value}");
    }
    tx.copy(all);
    let until = tx.clock() + COPIED;
    tx.wake_at(until);
    s.get_mut::<About>().copied_until = Some(until);
}

pub fn view(s: &Shell, k: &Kit, layer: &mut Vec<El>) {
    let rows = rows(s);
    let copied = s.get::<About>().copied_until.is_some();
    let (label, mark) = if copied {
        ("Copied", &icons::CHECK)
    } else {
        ("Copy info", &icons::COPY)
    };
    let copy = widgets::secondary(label)
        .icon(mark)
        .disabled(rows.is_none())
        .on_press(copy)
        .build(k)
        .key("find-about-copy");
    let close = widgets::primary("Close")
        .on_press(|s: &mut Shell, _: &mut Tx| window::close(s))
        .build(k)
        .key("find-about-close")
        .autofocus();
    let hero = row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(icon(&icons::CERBO, 48.0).color(k.c.text_base).a11y_hidden())
        .child(
            col()
                .child(
                    text("Cerbo")
                        .font(TextStyle::new(18.0, 600.0).lh(26.0))
                        .color(k.c.text_base),
                )
                .child(selectable(
                    text(version_line())
                        .key("find-about-version")
                        .font(k.ty.ui)
                        .color(k.c.text_muted),
                    k,
                )),
        );
    let content = match rows {
        Some(rows) => col()
            .w_full()
            .gap(6.0)
            .children(rows.into_iter().map(|(name, value)| line(name, value, k))),
        None => text("Loading…").font(k.ty.ui).color(k.c.text_muted),
    };
    widgets::dialog("find-about", "About Cerbo")
        .width(520.0)
        .click_outside(true)
        // Long paths take many lines on a phone.
        .body_scrollable(true)
        .child(col().w_full().gap(20.0).child(hero).child(content))
        .footer(widgets::footer(k, "", [copy, close]))
        .on_close_tx(|s: &mut Shell, _: &mut Tx| window::close(s))
        .build(k, layer);
}

fn line(name: &'static str, value: String, k: &Kit) -> El {
    let key = format!("find-about-{}", name.to_lowercase().replace(' ', "-"));
    row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            text(name)
                .font(k.ty.ui.lh(20.0))
                .color(k.c.text_muted)
                .w(110.0),
        )
        .child(
            selectable(text(value), k)
                .key(if name == "Version" {
                    "find-about-number".to_owned()
                } else {
                    key
                })
                .font(k.ty.ui.lh(20.0))
                .color(k.c.text_base)
                .wrap_anywhere()
                .w(0.0)
                .grow(1.0),
        )
}
