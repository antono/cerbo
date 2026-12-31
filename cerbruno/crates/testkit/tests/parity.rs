//! From a test to an id of `parity.toml`, and the program that counts.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::process::{Command, Output};

use cerbruno_testkit::covers;
use cerbruno_testkit::parity::{BEHAVIOURS, COVERAGE_DIR, NEEDED};

fn set_coverage_dir(dir: &Path) {
    // SAFETY: the test has no other thread yet.
    unsafe { std::env::set_var(COVERAGE_DIR, dir) };
}

fn parity(dir: Option<&Path>) -> (Output, String) {
    // What Cargo compiles into the test is wrong in a copied build folder.
    let program = std::env::var_os("NEXTEST_BIN_EXE_parity").expect("run the tests with nextest");
    let mut command = Command::new(program);
    command.env_remove(COVERAGE_DIR);
    if let Some(dir) = dir {
        command.env(COVERAGE_DIR, dir);
    }
    let out = command.output().expect("the program runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out, text)
}

#[test]
fn every_behaviour_is_listed_once() {
    let ids: HashSet<_> = BEHAVIOURS.iter().map(|b| &b.id).collect();
    assert_eq!((BEHAVIOURS.len(), ids.len()), (459, 459));
    assert!(BEHAVIOURS.iter().all(|b| !b.title.is_empty()));
    let mut packages = BTreeMap::<&str, usize>::new();
    for b in BEHAVIOURS.iter().filter(|b| b.left_out.is_none()) {
        *packages.entry(&b.package).or_default() += 1;
    }
    let expected = [
        ("agent", 51),
        ("data", 30),
        ("find", 61),
        ("foundation", 59),
        ("git", 27),
        ("read", 48),
        ("tree", 63),
        ("vaults", 64),
        ("write", 44),
    ];
    assert_eq!(packages.into_iter().collect::<Vec<_>>(), expected);
}

#[test]
#[should_panic(expected = "parity.toml has no tree-137")]
fn an_unknown_id_stops_the_test() {
    covers!("tree-01", "tree-137");
}

#[test]
#[should_panic(expected = "parity.toml leaves tree-33 out")]
fn an_id_that_is_left_out_stops_the_test() {
    covers!("tree-33");
}

#[test]
fn a_test_says_how_it_ended() {
    let dir = tempfile::tempdir().expect("a folder");
    set_coverage_dir(dir.path());
    let read = || {
        let files = std::fs::read_dir(dir.path()).expect("a folder");
        let mut texts: Vec<_> = files
            .map(|f| std::fs::read_to_string(f.expect("a file").path()).expect("a text"))
            .collect();
        texts.sort();
        texts
    };
    let test = "cerbruno-testkit::parity::a_test_says_how_it_ended";
    {
        covers!("tree-15", "tree-16");
        let running = format!("tree-15, {test}, failed\ntree-16, {test}, failed\n");
        assert_eq!(read(), [running], "until the end it counts as failed");
    }
    let passed = format!("tree-15, {test}, passed\ntree-16, {test}, passed\n");
    assert_eq!(read(), std::slice::from_ref(&passed));

    let failing = std::panic::catch_unwind(|| {
        covers!("git-01");
        panic!("137");
    });
    assert!(failing.is_err());
    let texts = read();
    assert!(
        texts[0].starts_with("git-01, ") && texts[0].ends_with(", failed\n"),
        "{texts:?}"
    );
    assert_eq!(texts[1], passed);
}

#[test]
fn the_program_counts_what_passed() {
    let dir = tempfile::tempdir().expect("a folder");
    let write = |name: &str, text: &str| {
        std::fs::write(dir.path().join(name), text).expect("a new file");
    };
    write("one", "tree-15, a::b, passed\ntree-16, a::b, passed\n");
    write("two", "tree-16, a::c, failed\n");
    let (out, text) = parity(Some(dir.path()));
    assert_eq!(out.status.code(), Some(1), "too few");
    assert!(
        text.contains("\n1 of 459 covered: 0.2 %, 414 needed\n"),
        "{text}"
    );
    assert!(text.contains("Failed:\n  tree-16      a::c\n"), "{text}");
    let missing = text.split_once("Without a test:\n").expect("a list").1;
    assert!(!missing.contains("tree-15 ") && !missing.contains("tree-16 "));
    assert!(missing.contains("tree-17 ") && !missing.contains("tree-33 "));

    let enough: String = BEHAVIOURS
        .iter()
        .filter(|b| b.left_out.is_none())
        .take(NEEDED)
        .map(|b| format!("{}, a::b, passed\n", b.id))
        .collect();
    std::fs::remove_file(dir.path().join("two")).expect("our file");
    write("one", &enough);
    let (out, text) = parity(Some(dir.path()));
    assert!(out.status.success(), "{text}");
    assert!(text.contains("414 of 459 covered: 90.2 %"), "{text}");
}

#[test]
fn the_program_refuses_what_it_cannot_read() {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(dir.path().join("one"), "tree-137, a::b, passed\n").expect("a new file");
    let (out, _) = parity(Some(dir.path()));
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot read: tree-137"));
    let (out, _) = parity(None);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains(COVERAGE_DIR));
}
