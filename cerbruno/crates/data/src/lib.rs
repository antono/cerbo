//! Databases and canvases.

mod canvas;
mod choose;
mod database;

use cerbo_core::uri;
use cerbruno_shell::{Colors, Flush, Plugin, Shell, Target, object_header};
use rune::{Cx, El, Tx, col};
use rune_kit::KitCx;

pub static PLUGIN: Plugin = Plugin {
    name: "data",
    init: |s| {
        database::init(s);
        canvas::init(s);
    },
    viewers: &[database::VIEWER, canvas::VIEWER],
    overlay: Some(|s, cx, layer| {
        database::overlay(s, cx, layer);
        canvas::overlay(s, cx, layer);
    }),
    on_event: Some(|s, event, _| {
        database::on_event(s, event);
        canvas::on_event(s, event);
    }),
    on_key: Some(|s, ev, tx| {
        // What has the focus was asked already. Nothing has it after a click
        // beside everything or a question that was answered.
        tx.focused().is_none() && (database::on_grid_key(s, ev, tx) || canvas::on_key(s, ev, tx))
    }),
    tick: Some(|s, clock, tx| {
        let database = database::tick(s, clock, tx);
        canvas::tick(s, clock, tx) | database
    }),
    flush: Some(|s, tx| match (database::flush(s, tx), canvas::flush(s)) {
        (Flush::Clean, other) | (other @ Flush::Failed(_), _) => other,
        (_, failed @ Flush::Failed(_)) => failed,
        (saving, _) => saving,
    }),
    ..Plugin::EMPTY
};

/// Open an address somebody wrote: an object of a vault here, anything else in
/// its own program.
fn open_address(s: &mut Shell, address: &str, tx: &mut Tx) -> Result<(), String> {
    let Some(link) = uri::parse_object(address) else {
        return tx.open_url(address).map_err(|e| e.to_string());
    };
    let target = Target::Object {
        uuid: link.uuid,
        at: link.fragment,
    };
    s.open_linked(link.vault.as_deref(), target, tx);
    Ok(())
}

/// Icon and title, on the ground the object is drawn on.
fn header(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let ground = cx.kit().ext::<Colors>().editor;
    let line = object_header(s, cx, Vec::new());
    col().w_full().fill(ground).child(line)
}
