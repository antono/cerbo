// The version a build shows (`cerbo --version`, the desktop's About dialog),
// shared by the build scripts of `cli` and `src-tauri` with `include!`.
//
// Sets, for `env!`/`option_env!`:
// - `CERBO_VERSION`: the release version, or between releases semver build
//   metadata: commits since the release, the commit, "dirty" for uncommitted
//   changes (`0.1.0+137.g03f65c3.dirty`); see scripts/version.py, which uses
//   the same format.
// - `CERBO_GIT_REV`: the short commit, `-dirty` appended for uncommitted
//   changes.
// - `CERBO_GIT_DATE`: the committer date, RFC 3339.
//
// A Nix build sets all three in the environment (its sandbox has no .git);
// otherwise git is asked; without git the version is the crate's.

fn emit_version() {
    for var in ["CERBO_VERSION", "CERBO_GIT_REV", "CERBO_GIT_DATE"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let given = |var: &str| std::env::var(var).ok().filter(|v| !v.is_empty());
    let describe = version_git(&["describe", "--tags", "--long", "--match", "v[0-9]*", "--dirty", "--abbrev=7"]);
    let version = given("CERBO_VERSION")
        .or_else(|| describe.as_deref().and_then(dev_version))
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    let rev = given("CERBO_GIT_REV").or_else(|| {
        let rev = version_git(&["rev-parse", "--short=7", "HEAD"])?;
        let dirty = describe.as_deref().is_some_and(|d| d.ends_with("-dirty"));
        Some(if dirty { format!("{rev}-dirty") } else { rev })
    });
    let date = given("CERBO_GIT_DATE").or_else(|| version_git(&["log", "-1", "--format=%cI"]));
    println!("cargo:rustc-env=CERBO_VERSION={version}");
    if let Some(rev) = rev {
        println!("cargo:rustc-env=CERBO_GIT_REV={rev}");
    }
    if let Some(date) = date {
        println!("cargo:rustc-env=CERBO_GIT_DATE={date}");
    }
    // A new commit, a checkout, a tag or staged changes.
    if let Some(dir) = version_git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/index");
        println!("cargo:rerun-if-changed={dir}/refs/tags");
        println!("cargo:rerun-if-changed={dir}/packed-refs");
        if let Some(head) = version_git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={dir}/{head}");
        }
    }
}

/// `v0.1.0-137-g03f65c3[-dirty]` (git describe --long) as the build version:
/// `0.1.0+137.g03f65c3[.dirty]`, or `0.1.0` on a clean release commit.
fn dev_version(describe: &str) -> Option<String> {
    let (rest, dirty) = match describe.strip_suffix("-dirty") {
        Some(rest) => (rest, true),
        None => (describe, false),
    };
    let mut parts = rest.strip_prefix('v')?.rsplitn(3, '-');
    let hash = parts.next()?.strip_prefix('g')?;
    let count = parts.next()?;
    let version = parts.next()?;
    if count == "0" && !dirty {
        return Some(version.to_string());
    }
    let mut meta = vec![count.to_string(), format!("g{}", &hash[..hash.len().min(7)])];
    if dirty {
        meta.push("dirty".to_string());
    }
    Some(format!("{version}+{}", meta.join(".")))
}

fn version_git(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
