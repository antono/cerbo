mod args;

use cerbo_core::context::CoreContext;
use cerbruno_find::open_at_start;
use cerbruno_shell::{Backend, Shell, app};

use args::{Asked, USAGE, parse};

fn main() {
    let (start, link) = match parse(std::env::args_os().skip(1)) {
        Ok(Asked::Help) => return println!("{USAGE}"),
        Ok(Asked::Version) => return println!("cerbo-rune {}", env!("CARGO_PKG_VERSION")),
        Ok(Asked::Window { start, link }) => (start, link),
        Err(e) => {
            eprintln!("cerbo-rune: {e}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let dirs = match CoreContext::new() {
        Ok(dirs) => dirs.into(),
        Err(e) => {
            eprintln!("cerbo-rune: {e}");
            std::process::exit(1);
        }
    };
    let backend = Backend::start(dirs);
    if !start.wait {
        backend.daemon().start();
    }
    let mut shell = Shell::new(backend, cerbruno::PLUGINS, start);
    if let Some(link) = link {
        open_at_start(&mut shell, link);
    }
    app(shell).run();
}
