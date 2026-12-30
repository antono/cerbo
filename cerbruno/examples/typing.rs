//! How long one typed character takes, headless: parsing, view, layout and
//! paint, without the GPU. `cargo run --release --example typing`

use std::fmt::Write as _;
use std::time::Instant;

use cerbo_core::{VaultContext, page, vault};
use cerbruno::app::{State, app};
use cerbruno::preview::Preview;
use rune::{Env, Ime};

const KEYS: usize = 137;

fn note(bytes: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    while out.len() < bytes {
        n += 1;
        write!(
            out,
            "## Section {n}\n\nSome **bold** and *italic* text with `code`, a [link](cerbo:///{n}) and \
             [Berlin]{{schema:Place}}, long enough to wrap over more than one line of the page.\n\n\
             - [ ] a task\n- an item\n\n> a quote\n\n```rust\nlet x = {n};\n```\n\n"
        )
        .expect("a String takes any text");
    }
    out
}

fn main() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    // SAFETY: no other thread runs yet.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
        std::env::set_var("XDG_CACHE_HOME", dir.path().join("cache"));
    }
    let root = dir.path().join("bench.cerbo");
    vault::vault_init(&dir.path().join("cache"), &root, false).expect("a new vault");
    let ctx = VaultContext::from_path(root.clone())
        .expect("a vault")
        .page_ctx();
    println!(
        "{:>6} {:>10} {:>10} {:>10} {:>10}",
        "KB", "parse ms", "median ms", "p95 ms", "max ms"
    );
    for kb in [5, 50, 200] {
        let text = note(kb * 1024);
        let id = page::page_create(&ctx, format!("{kb} KB")).expect("a page");
        page::page_write(&ctx, id.clone(), text.clone()).expect("a written page");
        let start = Instant::now();
        std::hint::black_box(Preview::parse(&text));
        let parse = start.elapsed().as_secs_f64() * 1e3;
        let state = State::new(Some(root.clone()), Some(id)).loaded();
        let mut rt = app(state).headless_runtime((1100.0, 760.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.click("editor");
        let mut times: Vec<f64> = (0..KEYS + 3)
            .map(|_| {
                let start = Instant::now();
                rt.ime(Ime::Commit("x".into()));
                // The clock stands still, so no save runs in between.
                rt.frame(0.0);
                start.elapsed().as_secs_f64() * 1e3
            })
            .skip(3)
            .collect();
        assert!(
            rt.state
                .page()
                .is_some_and(|p| p.edit().text.len() == text.len() + KEYS + 3),
            "every key was typed"
        );
        times.sort_by(f64::total_cmp);
        println!(
            "{kb:>6} {parse:>10.2} {:>10.2} {:>10.2} {:>10.2}",
            times[KEYS / 2],
            times[KEYS * 95 / 100],
            times[KEYS - 1]
        );
    }
}
