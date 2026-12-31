//! Which behaviours of `cerbo-desktop` have a test here. `parity.toml` lists
//! them; [`crate::covers!`] names them in a test; the program `parity` counts.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::Deserialize;

/// Where [`crate::covers!`] writes how a test ended. Nothing is written
/// without it.
pub const COVERAGE_DIR: &str = "CERBRUNO_COVERAGE_DIR";
/// All 459 less the 45 that may be missing.
pub const NEEDED: usize = 414;

/// One behaviour of the old app.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Behaviour {
    pub id: String,
    pub title: String,
    pub package: String,
    /// Why the new app does without it.
    pub left_out: Option<String>,
}

/// Everything in `parity.toml`, in its order.
pub static BEHAVIOURS: LazyLock<Vec<Behaviour>> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct File {
        behaviour: Vec<Behaviour>,
    }
    let file: File =
        toml::from_str(include_str!("../../../parity.toml")).expect("a valid parity.toml");
    file.behaviour
});

fn behaviour(id: &str) -> Option<&'static Behaviour> {
    BEHAVIOURS.iter().find(|b| b.id == id)
}

/// Says that this test proves these behaviours of `parity.toml`. Put it first
/// in the test, so that everything after it counts.
#[macro_export]
macro_rules! covers {
    ($($id:literal),+ $(,)?) => {
        let _covers = {
            fn here() {}
            let test = std::any::type_name_of_val(&here);
            $crate::parity::Covers::new(env!("CARGO_PKG_NAME"), test, &[$($id),+])
        };
    };
}

/// Lives as long as the test that made it with [`crate::covers!`].
pub struct Covers {
    ids: &'static [&'static str],
    test: String,
    /// `None` when nobody wants to know.
    file: Option<PathBuf>,
}

impl Covers {
    #[doc(hidden)]
    pub fn new(package: &str, here: &str, ids: &'static [&'static str]) -> Covers {
        for id in ids {
            let known = behaviour(id).unwrap_or_else(|| panic!("parity.toml has no {id}"));
            if let Some(why) = &known.left_out {
                panic!("parity.toml leaves {id} out ({why}): remove that line first");
            }
        }
        let test = format!("{package}::{}", here.trim_end_matches("::here"));
        let name = format!("{}.{}", test.replace("::", "."), ids[0]);
        let covers = Covers {
            ids,
            test,
            file: std::env::var_os(COVERAGE_DIR).map(|dir| Path::new(&dir).join(name)),
        };
        // A test that is killed says nothing any more, so this is the default.
        covers.write("failed");
        covers
    }

    fn write(&self, result: &str) {
        let Some(file) = &self.file else { return };
        let line = |id: &&str| format!("{id}, {}, {result}\n", self.test);
        let text: String = self.ids.iter().map(line).collect();
        std::fs::create_dir_all(file.parent().expect("it is in a folder"))
            .and_then(|()| std::fs::write(file, text))
            .unwrap_or_else(|e| panic!("{COVERAGE_DIR}: {}: {e}", file.display()));
    }
}

impl Drop for Covers {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.write("passed");
        }
    }
}

/// What the tests of one run say.
pub struct Report {
    /// Per id, the tests that name it and whether they passed.
    tests: BTreeMap<String, Vec<(String, bool)>>,
}

impl Report {
    /// Read what [`crate::covers!`] wrote into `dir`.
    pub fn read(dir: &Path) -> Result<Report, String> {
        let mut tests = BTreeMap::<_, Vec<_>>::new();
        let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
        for entry in std::fs::read_dir(dir).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            for line in text.lines() {
                let parts: Vec<_> = line.split(", ").collect();
                let ([id, test, result @ ("passed" | "failed")], Some(_)) =
                    (&parts[..], parts.first().and_then(|id| behaviour(id)))
                else {
                    return Err(format!("{}: cannot read: {line}", path.display()));
                };
                let result = (test.to_string(), *result == "passed");
                tests.entry(id.to_string()).or_default().push(result);
            }
        }
        Ok(Report { tests })
    }

    /// Whether a test names `id` and none of its tests failed.
    pub fn is_covered(&self, id: &str) -> bool {
        self.tests
            .get(id)
            .is_some_and(|tests| tests.iter().all(|(_, passed)| *passed))
    }

    pub fn covered(&self) -> usize {
        BEHAVIOURS.iter().filter(|b| self.is_covered(&b.id)).count()
    }

    /// The table per package, what failed, and what has no test.
    pub fn text(&self) -> String {
        let mut packages = BTreeMap::<&str, [usize; 3]>::new();
        let (mut failed, mut missing) = (String::new(), String::new());
        for b in BEHAVIOURS.iter() {
            let [all, covered, left_out] = packages.entry(&b.package).or_default();
            *all += 1;
            *covered += usize::from(self.is_covered(&b.id));
            *left_out += usize::from(b.left_out.is_some());
            match self.tests.get(&b.id) {
                Some(tests) => {
                    for (test, _) in tests.iter().filter(|(_, passed)| !passed) {
                        writeln!(failed, "  {:<12} {test}", b.id).expect("a string");
                    }
                }
                None if b.left_out.is_none() => {
                    writeln!(missing, "  {:<12} {:<11} {}", b.id, b.package, b.title)
                        .expect("a string");
                }
                None => {}
            }
        }
        let (all, covered) = (BEHAVIOURS.len(), self.covered());
        let left_out = packages.values().map(|[.., n]| n).sum();
        let mut out = format!(
            "{:<11} {:>5} {:>8} {:>9}\n",
            "package", "ids", "covered", "left out"
        );
        for (package, [all, covered, left_out]) in packages
            .into_iter()
            .chain([("all", [all, covered, left_out])])
        {
            writeln!(out, "{package:<11} {all:>5} {covered:>8} {left_out:>9}").expect("a string");
        }
        for (title, list) in [("Failed", failed), ("Without a test", missing)] {
            if !list.is_empty() {
                write!(out, "\n{title}:\n{list}").expect("a string");
            }
        }
        #[expect(clippy::cast_precision_loss)] // Hundreds.
        let percent = covered as f64 * 100.0 / all as f64;
        write!(
            out,
            "\n{covered} of {all} covered: {percent:.1} %, {NEEDED} needed\n"
        )
        .expect("a string");
        out
    }
}
