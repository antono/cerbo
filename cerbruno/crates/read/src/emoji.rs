//! `:rocket:` and the other names GitHub knows for emoji. `emoji.txt` lists
//! them, one name and its emoji per line (from the crate `emojis`, MIT).

use std::collections::HashMap;
use std::sync::LazyLock;

static NAMES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let lines = include_str!("emoji.txt").lines();
    lines.filter_map(|line| line.split_once(' ')).collect()
});

pub fn named(name: &str) -> Option<&'static str> {
    NAMES.get(name).copied()
}
