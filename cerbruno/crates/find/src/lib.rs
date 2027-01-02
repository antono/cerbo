//! Search, commands, the Links tab, the SPARQL console, the help and About.

mod about;
mod actions;
mod answers;
mod commands;
mod console;
mod help;
mod launch;
mod links;
mod search;
mod similar;
mod terms;
mod text;
mod titles;
mod window;

use cerbruno_shell::{Event, Plugin, Shell, Side, Width};
use rune::{Cx, El, Tx};
use rune_kit::KitCx;

pub use about::VERSION;
pub use launch::{open_at_start, open_link};
pub use search::show as search_for;

pub static PLUGIN: Plugin = Plugin {
    name: "find",
    init: |s| {
        s.insert(window::Open::default());
        s.insert(search::Search::default());
        s.insert(links::Links::default());
        s.insert(similar::Similar::default());
        s.insert(console::Console::default());
        s.insert(about::About::default());
    },
    actions: actions::ACTIONS,
    tabs: &[links::TAB],
    overlay: Some(overlay),
    on_event: Some(on_event),
    tick: Some(tick),
    ..Plugin::EMPTY
};

fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let k = cx.kit();
    match window::open(s) {
        Some(window::Window::Search) => search::view(s, cx, &k, layer),
        Some(window::Window::Console) => console::view(s, cx, &k, layer),
        Some(window::Window::Help) => help::view(s, cx, &k, layer),
        Some(window::Window::About) => about::view(s, &k, layer),
        None => {}
    }
}

fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::CloseDialogs => window::close(s),
        Event::ShowSearch { commands } => search::show(s, if *commands { ">" } else { "" }, tx),
        Event::VaultClosing => {
            window::close(s);
            s.insert(search::Search::keeping_commands(s.get()));
            s.insert(links::Links::default());
            s.insert(similar::Similar::default());
        }
        Event::VaultOpened => search::load(s),
        Event::ObjectsChanged => {
            search::load(s);
            links::changed(s);
            similar::changed(s);
        }
        Event::FilesChanged(_) | Event::DocSaved(_) => links::changed(s),
        // The drawer of a narrow window has done its work.
        Event::Opened(_) if s.width() == Width::Narrow && s.panel_shown(Side::Tree) => {
            s.show_panel(Side::Tree, false);
        }
        _ => {}
    }
}

/// True when there is something new to draw.
fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let search = search::tick(s, clock, tx);
    let links = links::tick(s, clock, tx);
    let similar = similar::tick(s, clock, tx);
    let about = about::tick(s, clock, tx);
    search | links | similar | about
}
