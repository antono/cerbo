//! `cerbo agent agilo`: the settings of Agilo, the built-in agent. A session
//! with Agilo itself is tested in `cerboid` (`tests/agilo.rs`).

#![cfg(unix)]

use cerbo_core::CerboContext;
use serde_json::Value;
use std::io::Write;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

const CERBO: &str = env!("CARGO_BIN_EXE_cerbo");

struct Env {
    xdg: TempDir,
    ctx: CerboContext,
}

impl Env {
    fn new() -> Self {
        let xdg = TempDir::new().unwrap();
        let ctx = CerboContext { config_dir: xdg.path().join("config").join("cerbo"), cache_dir: xdg.path().join("cache").join("cerbo") };
        Env { xdg, ctx }
    }

    fn cmd(&self) -> Command {
        let mut cmd = Command::new(CERBO);
        cmd.env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .stdin(Stdio::null());
        cmd
    }

    fn cerbo(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }

    /// `cerbo agent agilo` with the key on stdin.
    fn set_up(&self, url: &str, key: &str) -> Output {
        let mut child = self
            .cmd()
            .args(["agent", "agilo", "--base-url", url, "--model", "m137", "--api-key-stdin", "--json"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(format!("{key}\n").as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

#[test]
fn the_settings_are_written_privately_and_the_key_is_never_printed() {
    let env = Env::new();
    let shown = env.cerbo(&["agent", "agilo"]);
    assert!(out(&shown).contains("not set up"), "{}", out(&shown));
    let o = env.set_up("https://example.org/v1/", "sk-secret-137");
    assert!(o.status.success(), "{}", err(&o));
    let v: Value = serde_json::from_str(out(&o).trim()).unwrap();
    // Only a masked hint of the key (change `improve-agilo-setup`), never the key.
    assert_eq!(v, serde_json::json!({"base_url": "https://example.org/v1", "model": "m137", "has_key": true, "configured": true, "key_hint": "sk-…-137"}));
    assert!(!out(&o).contains("sk-secret"), "{}", out(&o));
    let plain = out(&env.cerbo(&["agent", "agilo"]));
    assert!(plain.contains("API key:  set") && !plain.contains("sk-secret"), "{plain}");
    // A change of the model keeps the key.
    assert!(env.cerbo(&["agent", "agilo", "--model", "other"]).status.success());
    let stored = cerbo_core::agilo::load(&env.ctx.config_dir).unwrap().unwrap();
    assert_eq!((stored.model.as_str(), stored.api_key.as_deref()), ("other", Some("sk-secret-137")));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(cerbo_core::agilo::path(&env.ctx.config_dir)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn an_empty_key_on_stdin_is_refused() {
    let env = Env::new();
    let o = env.set_up("https://example.org/v1", "");
    assert!(!o.status.success());
    assert!(err(&o).contains("no API key"), "{}", err(&o));
    assert!(!cerbo_core::agilo::path(&env.ctx.config_dir).exists());
}
