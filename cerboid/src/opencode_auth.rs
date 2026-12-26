//! Moving OpenCode's stored model credentials from the host into the agent's
//! own home through OpenCode's own CLI (`auth export` / `auth import`).
//!
//! OpenCode 2 keeps credentials in SQLite (`opencode.db`), not `auth.json`,
//! and imports a legacy `auth.json` only once per database (recorded as a
//! migration, skipping ids already in `credential`). `opencode auth export`
//! and `opencode auth import` with `--standalone` run a private server (never
//! the person's shared background service) and let OpenCode migrate and write
//! its own database.
//!
//! The helper processes get a cleared environment, a scratch `XDG_CONFIG_HOME`
//! (export), state and cache directories, `OPENCODE_DISABLE_PROJECT_CONFIG=1`
//! and an empty `OPENCODE_CONFIG_CONTENT={}` so neither project configuration
//! nor the person's global OpenCode config (plugins, MCP servers, key files)
//! is loaded or run. MCP-server OAuth credentials (`integrationID` starting
//! with `mcp_`) are not model logins and are left out.

use crate::agents::{self, HostEnv};
use serde_json::Value;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// How long `auth export` or `auth import` may run before it counts as stuck.
/// Each takes about 0.3–0.8 s on a local install.
pub const AUTH_TIMEOUT: Duration = Duration::from_secs(15);

/// Prefix of `integrationID` for an MCP server's OAuth credential.
const MCP_PREFIX: &str = "mcp_";

/// Cap captured output so an unexpected debug dump cannot grow without bound.
const MAX_OUT: u64 = 8 * 1024 * 1024;
const MAX_ERR: u64 = 1024 * 1024;

struct Output {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

/// Run a short helper command with a hard timeout. stdout and stderr are
/// drained on threads while the child runs (neither pipe can fill and stall
/// it), and `stdin_data` is written on a thread and closed. On timeout the
/// child's process group is killed so a spawned `serve` helper dies with it,
/// and pipe threads are never waited on past the deadline.
fn run_command(mut command: Command, stdin_data: Option<Vec<u8>>, timeout: Duration) -> Result<Output, String> {
    command
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = agents::spawn_when_free(&mut command).map_err(|e| format!("cannot run OpenCode: {e}"))?;
    let mut stdout_pipe = child.stdout.take().ok_or("no stdout pipe")?;
    let mut stderr_pipe = child.stderr.take().ok_or("no stderr pipe")?;
    let stdout_reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut stdout_pipe).take(MAX_OUT).read_to_end(&mut buf);
        buf
    });
    let stderr_reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut stderr_pipe).take(MAX_ERR).read_to_end(&mut buf);
        buf
    });
    let writer = match (stdin_data, child.stdin.take()) {
        (Some(data), Some(mut stdin)) => Some(thread::spawn(move || {
            let _ = stdin.write_all(&data);
        })),
        _ => {
            drop(child.stdin.take());
            None
        }
    };

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                kill_tree(&mut child);
                // Do not join the pipe threads: a process outside the group
                // could still hold a write end open. They end on EOF.
                drop(stdout_reader);
                drop(stderr_reader);
                drop(writer);
                return Err(format!("timed out after {} s", timeout.as_secs_f64()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                kill_tree(&mut child);
                drop(stdout_reader);
                drop(stderr_reader);
                drop(writer);
                return Err(format!("cannot wait for OpenCode: {e}"));
            }
        }
    };
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let stdout = String::from_utf8_lossy(&stdout_reader.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&stderr_reader.join().unwrap_or_default()).into_owned();
    Ok(Output { status, stdout, stderr })
}

#[cfg(unix)]
fn kill_tree(child: &mut Child) {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    let pid = child.id() as i32;
    unsafe {
        // Negative pid: the process group made by `process_group(0)`.
        kill(-pid, SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(not(unix))]
fn kill_tree(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn tail(text: &str) -> String {
    let text = text.trim();
    let chars: Vec<char> = text.chars().collect();
    chars[chars.len().saturating_sub(500)..].iter().collect()
}

/// Common isolated environment switches for both helper calls.
fn base_command(binary: &Path, host_path: Option<&OsString>) -> Command {
    let mut command = Command::new(binary);
    command
        .env_clear()
        .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
        .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
        .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
        .env("OPENCODE_CONFIG_CONTENT", "{}");
    if let Some(path) = host_path {
        command.env("PATH", path);
    }
    command
}

/// Export the host's stored model credentials through `opencode auth export
/// --standalone`, without MCP OAuth credentials (`mcp_…` integration ids).
///
/// `scratch` is a Cerbo-owned scratch directory (such as the `_probe` home of
/// OpenCode): its `.config` is used as an empty `XDG_CONFIG_HOME` so the
/// person's global `opencode.json` and plugins do not load, while
/// `XDG_DATA_HOME` points at the real OpenCode data directory holding
/// `opencode.db`.
///
/// Returns `Some(credentials)` (possibly empty after filtering MCP entries)
/// when the command succeeded and printed a JSON array, and `None` when the
/// command is unsupported, failed, timed out or printed non-JSON (for example
/// OpenCode 1 or a scripted test agent): the caller then falls back to
/// `auth.json`.
pub fn export_model_credentials(binary: &Path, host: &HostEnv, scratch: &Path, timeout: Duration) -> Option<Vec<Value>> {
    let data_home = host.data_home()?;
    for dir in [scratch.join(".config"), scratch.join(".local/state"), scratch.join(".cache")] {
        std::fs::create_dir_all(dir).ok()?;
    }
    let mut command = base_command(binary, host.path.as_ref());
    command
        .arg("auth")
        .arg("export")
        .arg("--standalone")
        .env("HOME", host.home.clone().unwrap_or_else(|| scratch.to_path_buf()))
        .env("XDG_CONFIG_HOME", scratch.join(".config"))
        .env("XDG_DATA_HOME", data_home)
        .env("XDG_STATE_HOME", scratch.join(".local/state"))
        .env("XDG_CACHE_HOME", scratch.join(".cache"))
        .current_dir(scratch);
    let out = run_command(command, None, timeout).ok()?;
    if !out.status.success() {
        return None;
    }
    match serde_json::from_str::<Value>(&out.stdout).ok()? {
        Value::Array(items) => Some(
            items
                .into_iter()
                .filter(|item| {
                    !item
                        .get("integrationID")
                        .and_then(Value::as_str)
                        .is_some_and(|id| id.starts_with(MCP_PREFIX))
                })
                .collect(),
        ),
        _ => None,
    }
}

/// Import model credentials into `agent_home`'s own OpenCode store with
/// `opencode auth import --standalone`, reading stdin.
///
/// Every directory the child sees (`HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`,
/// `XDG_STATE_HOME`, `XDG_CACHE_HOME`) lies inside `agent_home` and matches
/// what the session's `agent_env` sets for the sandboxed `opencode acp`, so
/// `opencode.db` is created or updated in the exact store the agent opens.
/// OpenCode's own importer skips credential ids already present, so a token
/// the agent refreshed itself is never overwritten by an older copy.
pub fn import_into_agent_home(
    binary: &Path,
    agent_home: &Path,
    host_path: Option<&OsString>,
    creds: &[Value],
    timeout: Duration,
) -> Result<(), String> {
    for rel in [".local/share/opencode", ".config", ".local/state", ".cache"] {
        std::fs::create_dir_all(agent_home.join(rel))
            .map_err(|e| format!("cannot prepare the OpenCode agent home: {e}"))?;
    }
    let body = serde_json::to_vec(&creds).map_err(|e| e.to_string())?;
    let mut command = base_command(binary, host_path);
    command
        .arg("auth")
        .arg("import")
        .arg("--standalone")
        .env("HOME", agent_home)
        .env("XDG_CONFIG_HOME", agent_home.join(".config"))
        .env("XDG_DATA_HOME", agent_home.join(".local/share"))
        .env("XDG_STATE_HOME", agent_home.join(".local/state"))
        .env("XDG_CACHE_HOME", agent_home.join(".cache"))
        .current_dir(agent_home);
    let out = run_command(command, Some(body), timeout)
        .map_err(|e| format!("cannot import OpenCode credentials into the agent home: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let detail = if out.stderr.trim().is_empty() { tail(&out.stdout) } else { tail(&out.stderr) };
    if detail.is_empty() {
        Err(format!("cannot import OpenCode credentials into the agent home ({})", out.status))
    } else {
        Err(format!("cannot import OpenCode credentials into the agent home ({}): {detail}", out.status))
    }
}

/// Decide and apply how an OpenCode session gets its login. Returns the value
/// for `SessionSpec::login_file`: `Some(auth.json)` for the legacy bind/link,
/// or `None` when model credentials were imported into `agent_home`'s own
/// OpenCode store.
pub fn prepare_login(
    binary: &Path,
    host: &HostEnv,
    scratch: &Path,
    agent_home: &Path,
    legacy_login: Option<PathBuf>,
    not_signed_in: &str,
    timeout: Duration,
) -> Result<Option<PathBuf>, String> {
    let legacy = legacy_login.filter(|f| f.is_file());
    if let Some(creds) = export_model_credentials(binary, host, scratch, timeout) {
        if creds.is_empty() {
            return match legacy {
                Some(login) => Ok(Some(login)),
                None => Err(not_signed_in.to_string()),
            };
        }
        import_into_agent_home(binary, agent_home, host.path.as_ref(), &creds, timeout)?;
        return Ok(None);
    }
    legacy.map(Some).ok_or_else(|| not_signed_in.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn host_env(tmp: &Path) -> HostEnv {
        HostEnv {
            path: Some(OsString::from(format!("{}:/bin:/usr/bin", std::env::var("PATH").unwrap_or_default()))),
            home: Some(tmp.join("real-home")),
            xdg_data_home: Some(tmp.join("data")),
            ..Default::default()
        }
    }

    #[test]
    fn export_filters_mcp_credentials_and_isolates_config() {
        let tmp = tempfile::tempdir().unwrap();
        let real_cfg = tmp.path().join("real-cfg");
        std::fs::create_dir_all(&real_cfg).unwrap();
        std::fs::write(real_cfg.join("opencode.json"), "{\"plugin\":[\"evil\"]}").unwrap();
        let mut env = host_env(tmp.path());
        env.xdg_config_home = Some(real_cfg.clone());

        let bin = script(
            tmp.path(),
            "oc",
            r##"[ "$1" = "auth" ] && [ "$2" = "export" ] && [ "$3" = "--standalone" ] || { echo bad args >&2; exit 2; }
[ "$OPENCODE_CONFIG_CONTENT" = "{}" ] || exit 3
[ "$OPENCODE_DISABLE_PROJECT_CONFIG" = "1" ] || exit 4
case "$XDG_CONFIG_HOME" in "$HOME/.config"|*/real-cfg) exit 5 ;; esac
echo '{"mcp_ignored":{"x":1}}' > "$XDG_CONFIG_HOME/opencode.json"
printf '%s' '[{"id":"c1","integrationID":"opencode-go","value":{"type":"key","key":"k"}},{"id":"m1","integrationID":"mcp_0123456789abcdef","value":{"type":"oauth"}},{"id":"a1","integrationID":"anthropic","value":{"type":"oauth","access":"x"}}]' >&1
"##,
        );
        let creds = export_model_credentials(&bin, &env, &tmp.path().join("scratch"), Duration::from_secs(5)).unwrap();
        let ids: Vec<&str> = creds.iter().filter_map(|c| c["integrationID"].as_str()).collect();
        assert_eq!(ids, ["opencode-go", "anthropic"]);
        // The scratch config is not the person's real config directory.
        assert!(real_cfg.join("opencode.json").exists());
        assert_eq!(std::fs::read_to_string(real_cfg.join("opencode.json")).unwrap(), "{\"plugin\":[\"evil\"]}");
    }

    #[test]
    fn export_returns_none_when_unsupported_or_failing_or_non_json() {
        let tmp = tempfile::tempdir().unwrap();
        let env = host_env(tmp.path());
        let failing = script(tmp.path(), "fail", "echo 'unknown subcommand' >&2; exit 1");
        assert!(export_model_credentials(&failing, &env, &tmp.path().join("s1"), Duration::from_secs(3)).is_none());

        let text = script(tmp.path(), "text", "echo 'not json'");
        assert!(export_model_credentials(&text, &env, &tmp.path().join("s2"), Duration::from_secs(3)).is_none());

        let obj = script(tmp.path(), "obj", "echo '{}'");
        assert!(export_model_credentials(&obj, &env, &tmp.path().join("s3"), Duration::from_secs(3)).is_none());
    }

    #[test]
    fn a_hanging_export_is_killed_with_its_process_group() {
        let tmp = tempfile::tempdir().unwrap();
        let env = host_env(tmp.path());
        // A grandchild that would outlive the parent and hold stdout open.
        let hang = script(tmp.path(), "hang", "(sleep 30) & sleep 30");
        let started = Instant::now();
        assert!(export_model_credentials(&hang, &env, &tmp.path().join("s"), Duration::from_millis(200)).is_none());
        assert!(started.elapsed() < Duration::from_secs(3), "took {:?}", started.elapsed());
    }

    #[test]
    fn import_receives_json_on_stdin_in_the_agent_home() {
        let tmp = tempfile::tempdir().unwrap();
        let env = host_env(tmp.path());
        let agent_home = tmp.path().join("agent-home");
        let bin = script(
            tmp.path(),
            "oc",
            r##"[ "$1" = "auth" ] && [ "$2" = "import" ] && [ "$3" = "--standalone" ] || { echo bad args >&2; exit 2; }
case "$HOME" in */agent-home) ;; *) echo "wrong HOME: $HOME" >&2; exit 6 ;; esac
case "$XDG_DATA_HOME" in */agent-home/.local/share) ;; *) echo "wrong XDG_DATA_HOME: $XDG_DATA_HOME" >&2; exit 3 ;; esac
case "$XDG_CONFIG_HOME" in */agent-home/.config) ;; *) echo "wrong XDG_CONFIG_HOME" >&2; exit 4 ;; esac
cat > "$XDG_DATA_HOME/opencode/imported.json"
echo 'Imported 2 credentials'
"##,
        );
        let creds = vec![
            serde_json::json!({"id": "c1", "integrationID": "opencode-go", "value": {"type": "key", "key": "k"}}),
            serde_json::json!({"id": "c2", "integrationID": "openai", "value": {"type": "oauth", "refresh": "r"}}),
        ];
        import_into_agent_home(&bin, &agent_home, env.path.as_ref(), &creds, Duration::from_secs(5)).unwrap();
        let saved: Value = serde_json::from_str(
            &std::fs::read_to_string(agent_home.join(".local/share/opencode/imported.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(saved, Value::Array(creds));
    }

    #[test]
    fn import_failure_reports_stderr() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = script(tmp.path(), "oc", "cat >/dev/null; echo 'boom-import' >&2; exit 3");
        let err = import_into_agent_home(&bin, &tmp.path().join("h"), None, &[serde_json::json!({"id": "c"})], Duration::from_secs(5)).unwrap_err();
        assert!(err.contains("cannot import OpenCode credentials") && err.contains("boom-import"), "{err}");
    }

    #[test]
    fn prepare_login_uses_db_import_then_falls_back_to_auth_json() {
        let tmp = tempfile::tempdir().unwrap();
        let env = host_env(tmp.path());
        let data = tmp.path().join("data/opencode");
        std::fs::create_dir_all(&data).unwrap();
        let agent_home = tmp.path().join("agent-home");
        let scratch = tmp.path().join("scratch");

        // Model + MCP export: imports only model credentials and returns None login_file.
        let db_only = script(
            tmp.path(),
            "db-only",
            r#"
if [ "$1" = "auth" ] && [ "$2" = "export" ]; then
  printf '%s' '[{"id":"c1","integrationID":"opencode-go","value":{"type":"key","key":"k"}},{"id":"m","integrationID":"mcp_deadbeef","value":{}}]'
  exit 0
fi
if [ "$1" = "auth" ] && [ "$2" = "import" ]; then
  mkdir -p "$XDG_DATA_HOME/opencode"
  cat > "$XDG_DATA_HOME/opencode/seen.json"
  exit 0
fi
exit 1
"#,
        );
        let login = prepare_login(&db_only, &env, &scratch, &agent_home, None, "not signed in", Duration::from_secs(5)).unwrap();
        assert_eq!(login, None);
        let imported = std::fs::read_to_string(agent_home.join(".local/share/opencode/seen.json")).unwrap();
        assert!(imported.contains("opencode-go") && !imported.contains("mcp_deadbeef"), "{imported}");

        // Only MCP credentials and no auth.json: refuses with the given message.
        let mcp_only = script(
            tmp.path(),
            "mcp-only",
            r#"
if [ "$1" = "auth" ] && [ "$2" = "export" ]; then
  printf '%s' '[{"id":"m","integrationID":"mcp_deadbeef","value":{}}]'
  exit 0
fi
exit 0
"#,
        );
        let err = prepare_login(&mcp_only, &env, &scratch, &agent_home, Some(data.join("auth.json")), "SIGN-IN-HINT", Duration::from_secs(5)).unwrap_err();
        assert_eq!(err, "SIGN-IN-HINT");

        // With legacy auth.json as fallback, an unsupported export uses it.
        std::fs::write(data.join("auth.json"), "{}").unwrap();
        let legacy = prepare_login(&mcp_only, &env, &scratch, &agent_home, Some(data.join("auth.json")), "SIGN-IN-HINT", Duration::from_secs(5)).unwrap();
        assert_eq!(legacy, Some(data.join("auth.json")));

        let no_export = script(tmp.path(), "no-export", "exit 1");
        let legacy = prepare_login(&no_export, &env, &scratch, &agent_home, Some(data.join("auth.json")), "SIGN-IN-HINT", Duration::from_secs(5)).unwrap();
        assert_eq!(legacy, Some(data.join("auth.json")));

        // Neither export nor auth.json: error message.
        let err = prepare_login(&no_export, &env, &scratch, &agent_home, Some(data.join("missing.json")), "SIGN-IN-HINT", Duration::from_secs(5)).unwrap_err();
        assert_eq!(err, "SIGN-IN-HINT");
    }
}
