//! How long one typed character takes, headless: parsing, view, layout and
//! paint, without the GPU. The median of the page of 200 KB is to stay under
//! 8 ms.
//! `cargo run --release -p cerbruno-write --example typing`

#[path = "../tests/common/mod.rs"]
mod common;

use std::fmt::Write as _;
use std::time::Instant;

use cerbruno_testkit::fixtures::{LARGE_PAGE_BYTES, large_page_text};
use cerbruno_testkit::{TestHome, TestVault};
use cerbruno_write::preview::Preview;
use rune::Ime;

const KEYS: usize = 137;
/// How many tables, and how many pictures, are on the last page.
const DRAWN: usize = 137;
const PICTURE: &str = "c7000137-0000-4000-8000-000000000001";

fn note(bytes: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    while out.len() < bytes {
        n += 1;
        write!(
            out,
            "## Section {n}\n\nSome **bold** and *italic* text with `code`, a \
             [link](cerbo:///{n}) and [Berlin]{{schema:Place}}, long enough to wrap over \
             more than one line of the page.\n\n\
             - [ ] a task\n- an item\n\n> a quote\n\n```rust\nlet x = {n};\n```\n\n"
        )
        .expect("a String takes any text");
    }
    out
}

fn tables_and_pictures() -> String {
    let mut out = String::from("Some text\n\n");
    for n in 1..=DRAWN {
        write!(
            out,
            "## Section {n}\n\n| Part | Price |\n|------|------:|\n| **Tap** | €{n} |\n\n\
             ![Plan {n}](cerbo:///{PICTURE})\n\n"
        )
        .expect("a String takes any text");
    }
    out
}

/// Type into the page and print how long the keys took. Returns how many tables
/// and pictures are drawn in it.
fn measure(home: &TestHome, vault: &TestVault, name: &str, text: &str) -> usize {
    let id = vault.page(name, text);
    let start = Instant::now();
    std::hint::black_box(Preview::parse(text));
    let parse = start.elapsed().as_secs_f64() * 1e3;
    // Until the pictures are read and the code has its colours.
    let mut ui = common::open(home, vault, &id);
    common::settle(&mut ui);
    common::caret(&mut ui, 5);
    let mut times: Vec<f64> = (0..KEYS + 3)
        .map(|_| {
            let start = Instant::now();
            ui.rt.ime(Ime::Commit("x".into()));
            // The clock stands still, so no save runs in between.
            ui.rt.frame(0.0);
            start.elapsed().as_secs_f64() * 1e3
        })
        .skip(3)
        .collect();
    assert_eq!(
        common::text(&ui).len(),
        text.len() + KEYS + 3,
        "every key was typed"
    );
    times.sort_by(f64::total_cmp);
    println!(
        "{name:>24} {:>6} {parse:>10.2} {:>10.2} {:>10.2} {:>10.2}",
        text.len() / 1024,
        times[KEYS / 2],
        times[KEYS * 95 / 100],
        times[KEYS - 1]
    );
    let elements = ui.rt.elements().into_iter();
    let keys = elements.filter_map(|e| e.key);
    let drawn = |k: &String| k.starts_with("write-table-") || k.starts_with("write-picture-");
    keys.filter(drawn).count()
}

fn main() {
    let home = TestHome::new();
    let vault = home.vault("bench");
    common::attach(&vault, PICTURE, "plan.bmp", &common::picture(320, 137));
    println!(
        "{:>24} {:>6} {:>10} {:>10} {:>10} {:>10}",
        "page", "KB", "parse ms", "median ms", "p95 ms", "max ms"
    );
    for kb in [5, 50, 200] {
        measure(&home, &vault, &format!("{kb} KB"), &note(kb * 1024));
    }
    let mixed = large_page_text(LARGE_PAGE_BYTES);
    measure(&home, &vault, "a table in each section", &mixed);
    let drawn = measure(&home, &vault, "tables and pictures", &tables_and_pictures());
    assert_eq!(drawn, 2 * DRAWN, "all of them are drawn");
}
