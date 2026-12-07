use std::process::Command;

fn main() {
    git_rev();
    tauri_build::build()
}

/// The commit the build comes from, for the About dialog: `CERBO_GIT_REV`
/// and `CERBO_GIT_DATE` when the build sets them (the Nix package does, from
/// the flake: its sandbox has no `.git`), else asked of git in a checkout.
fn git_rev() {
    println!("cargo:rerun-if-env-changed=CERBO_GIT_REV");
    println!("cargo:rerun-if-env-changed=CERBO_GIT_DATE");
    let rev = std::env::var("CERBO_GIT_REV").ok().filter(|v| !v.is_empty()).or_else(|| {
        let rev = git(&["rev-parse", "--short=7", "HEAD"])?;
        let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
        Some(if dirty { format!("{rev}-dirty") } else { rev })
    });
    let date = std::env::var("CERBO_GIT_DATE")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| git(&["log", "-1", "--format=%cI"]));
    if let Some(rev) = rev {
        println!("cargo:rustc-env=CERBO_GIT_REV={rev}");
    }
    if let Some(date) = date {
        println!("cargo:rustc-env=CERBO_GIT_DATE={date}");
    }
    // A new commit or a checkout changes HEAD (or the branch it points at).
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        if let Some(head) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={dir}/{head}");
        }
        println!("cargo:rerun-if-changed={dir}/index");
    }
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
