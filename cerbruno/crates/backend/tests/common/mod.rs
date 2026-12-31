//! Waiting for what the backend tells.
#![allow(dead_code)] // Not every test file uses all of it.

use std::time::{Duration, Instant};

use cerbruno_backend::{Backend, LinkStatus, Notice};

const PATIENCE: Duration = Duration::from_secs(20);

pub fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The next notice that `wanted` accepts; the ones before it are dropped.
pub fn notice(backend: &Backend, what: &str, wanted: impl Fn(&Notice) -> bool) -> Notice {
    let mut found = None;
    until(what, || {
        found = std::iter::from_fn(|| backend.next_notice()).find(&wanted);
        found.is_some()
    });
    found.expect("until waited for it")
}

/// The next status of the link that `wanted` accepts.
pub fn link(backend: &Backend, what: &str, wanted: impl Fn(&LinkStatus) -> bool) -> LinkStatus {
    match notice(
        backend,
        what,
        |n| matches!(n, Notice::Link(status) if wanted(status)),
    ) {
        Notice::Link(status) => status,
        _ => unreachable!(),
    }
}

pub fn connected(status: &LinkStatus) -> bool {
    matches!(status, LinkStatus::Connected { .. })
}

/// Everything told until nothing came for a second.
pub fn all_notices(backend: &Backend) -> Vec<Notice> {
    let mut all = Vec::new();
    let mut last = Instant::now();
    while last.elapsed() < Duration::from_secs(1) {
        match backend.next_notice() {
            Some(notice) => {
                all.push(notice);
                last = Instant::now();
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    all
}
