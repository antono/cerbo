use std::path::PathBuf;

use cerbruno::app::{State, app};

const USAGE: &str = "cerbruno: a native desktop UI for Cerbo vaults (experimental)

Usage: cerbruno [--vault <folder>] [--page <uuid>] [--snap <file>.png]

  --vault <folder>    the vault to open (default: the one last open in Cerbo)
  --page <uuid>       the page to open first
  --snap <file>.png   draw the window into a file, without a display, and exit
                      (with --theme dark|light, --size WxH, --scale N)";

fn main() {
    let (mut vault, mut page, mut snapshot) = (None, None, false);
    let mut args = std::env::args_os().skip(1);
    // Rune reads its own flags (--snap and the ones that go with it) itself.
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--vault") => vault = args.next().map(PathBuf::from),
            Some("--page") => page = args.next().and_then(|p| p.into_string().ok()),
            Some("--snap") => snapshot = true,
            Some("--help" | "-h") => return println!("{USAGE}"),
            _ => {}
        }
    }
    let state = State::new(vault, page);
    app(if snapshot { state.loaded() } else { state }).run();
}
