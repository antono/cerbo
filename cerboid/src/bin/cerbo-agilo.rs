//! `cerbo-agilo`: Agilo, the agent built into Cerbo. An ACP agent on stdio;
//! the daemon starts it for each session (see `cerboid::agilo`).
//!
//! ```text
//! cerbo-agilo             # serve ACP on stdin/stdout
//! cerbo-agilo --version
//! ```

use cerboid::agilo::agent::{Agent, Input};
use std::io::{BufRead, Write};
use std::sync::mpsc;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("cerbo-agilo {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let (tx, rx) = mpsc::channel();
    let stdin_tx = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(line) => {
                    if stdin_tx.send(Input::Line(line)).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = stdin_tx.send(Input::Closed);
    });
    let out = |v: &serde_json::Value| {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{v}");
        let _ = stdout.flush();
    };
    Agent::new(cerboid::agilo::load_settings(), rx, tx, out).run();
}
