//! The agent sandbox with a real `bwrap` (design D8). Skipped, with a message,
//! when `CERBO_BWRAP` is not set or a test sandbox cannot start here (for
//! example user namespaces are disabled, as in the Nix build sandbox).
//!
//! The "agent" is this very test binary, started inside the sandbox with the
//! argument `acp` (the arguments of OpenCode's ACP mode), which libtest takes
//! as a name filter: only [`acp_sandbox_child`] runs there. It reports what it
//! sees in a file of the session socket directory; the parent asserts on it.
//! No test name other than the child's may contain "acp".

use cerbo_core::rpc::AgentKind;
use cerboid::agents::HostEnv;
use cerboid::sandbox::{self, Confinement, RealFs, SessionSpec};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

const REPORT: &str = "report.txt";
const EXPECT: &str = "expect.txt";

/// Runs inside the sandbox only (when `CERBO_SOCKET` is set by the daemon's plan).
#[test]
fn acp_sandbox_child() {
    let Some(socket) = std::env::var_os("CERBO_SOCKET") else { return };
    let dir = Path::new(&socket).parent().unwrap().to_path_buf();
    let expect = std::fs::read_to_string(dir.join(EXPECT)).unwrap();
    let mut lines = expect.lines();
    let real_home = lines.next().unwrap_or("").to_string();
    let runtime_socket = lines.next().unwrap_or("").to_string();
    let main_socket = lines.next().unwrap_or("").to_string();
    let ssh_real = lines.next().unwrap_or("").to_string();

    let mut report = String::new();
    let mut say = |k: &str, v: String| report.push_str(&format!("{k}={v}\n"));

    let cwd = std::env::current_dir().unwrap();
    say("cwd", cwd.display().to_string());
    say("vault_note_readable", std::fs::read_to_string(cwd.join("note.md")).is_ok().to_string());
    let write = std::fs::write(cwd.join("new.md"), "x");
    say("vault_write_errno", write.err().and_then(|e| e.raw_os_error()).map_or("none".into(), |n| n.to_string()));
    // Directories that lead to a bound path exist (empty) even under a hidden
    // /home; anything else in the real home would be a leak.
    let exe = std::env::current_exe().unwrap();
    let leaks: Vec<String> = std::fs::read_dir(&real_home)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| !exe.starts_with(p) && !cwd.starts_with(p)).map(|p| p.display().to_string()).collect())
        .unwrap_or_default();
    say("real_home_leaks", leaks.join(","));
    say("runtime_socket_visible", (!runtime_socket.is_empty() && Path::new(&runtime_socket).exists()).to_string());
    say("main_socket_visible", Path::new(&main_socket).exists().to_string());
    say("tmp_is_private", (!Path::new("/tmp/outside-marker-137").exists()).to_string());

    let home = std::env::var("HOME").unwrap_or_default();
    say("home", home.clone());
    say("home_writable", std::fs::write(Path::new(&home).join("probe"), "x").is_ok().to_string());
    let login = Path::new(&home).join(".local/share/opencode/auth.json");
    say("login_content", std::fs::read_to_string(&login).unwrap_or_default().trim().to_string());
    say("login_writable", std::fs::OpenOptions::new().write(true).open(&login).is_ok().to_string());

    let mut names: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
    names.sort();
    say("env", names.join(","));
    // The user's own setup: ~/.ssh read-only, the ssh-agent, the agenix secrets.
    let ssh = Path::new(&home).join(".ssh");
    say("ssh_config_has_host", std::fs::read_to_string(ssh.join("config")).unwrap_or_default().contains("t137").to_string());
    say("ssh_dir_writable", std::fs::write(ssh.join("probe"), "x").is_ok().to_string());
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
    say("secret", std::fs::read_to_string(Path::new(&runtime).join("agenix/key137")).unwrap_or_default().trim().to_string());
    let agent = std::env::var("SSH_AUTH_SOCK").unwrap_or_default();
    say("ssh_agent", UnixStream::connect(&agent).map(|_| "connected".to_string()).unwrap_or_else(|e| format!("error: {e}")));
    // ssh reads `~/.ssh` of the passwd entry, the real home: the share is
    // there too. This test's share is not the passwd home's, so `-F` names it.
    say("ssh_dir_at_real_path", Path::new(ssh_real.as_str()).join("config").exists().to_string());
    let ssh_g = std::process::Command::new("ssh").args(["-F", &ssh.join("config").to_string_lossy(), "-G", "t137"]).output();
    say("ssh_g", match ssh_g {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.starts_with("hostname ") || l.starts_with("user ")).collect::<Vec<_>>().join(";"),
        Ok(o) => format!("failed: {}", String::from_utf8_lossy(&o.stderr).replace('\n', " ")),
        Err(e) => format!("error: {e}"),
    });

    let greeting = UnixStream::connect(&socket).and_then(|mut s| {
        let mut text = String::new();
        s.read_to_string(&mut text)?;
        Ok(text)
    });
    say("socket", greeting.unwrap_or_else(|e| format!("error: {e}")).trim().to_string());

    std::fs::write(dir.join(REPORT), report).unwrap();
}

fn bwrap_or_skip() -> Option<PathBuf> {
    let Some(path) = std::env::var_os("CERBO_BWRAP").filter(|v| !v.is_empty()) else {
        eprintln!(
            "SKIPPED: CERBO_BWRAP is not set (the devshell sets it; or export the bin/bwrap of \
             `nix build nixpkgs#bubblewrap --print-out-paths`)"
        );
        return None;
    };
    match sandbox::confinement(cerbo_core::agent::SandboxMode::Bwrap, Some(path)) {
        Ok(Confinement::Bwrap(path)) => Some(path),
        Ok(Confinement::None) => unreachable!(),
        Err(e) => {
            eprintln!("SKIPPED: bwrap cannot sandbox here: {e}");
            None
        }
    }
}

#[test]
fn the_agent_sees_a_read_only_vault_a_private_world_and_only_its_session_socket() {
    let Some(bwrap) = bwrap_or_skip() else { return };

    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    let vault = base.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::write(vault.join("note.md"), "# note").unwrap();

    // The daemon's main socket, which must stay invisible, and the user's real one if any.
    let main_dir = base.join("run/cerbo");
    std::fs::create_dir_all(&main_dir).unwrap();
    let main_socket = main_dir.join("cerboid.sock");
    let _main = UnixListener::bind(&main_socket).unwrap();
    let runtime_socket = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|d| Path::new(&d).join("cerbo/cerboid.sock").display().to_string())
        .unwrap_or_default();
    std::fs::write("/tmp/outside-marker-137", "x").unwrap();

    // The session socket directory with a listener that greets once.
    let socket_dir = base.join("sock");
    std::fs::create_dir_all(&socket_dir).unwrap();
    let session_listener = UnixListener::bind(socket_dir.join(sandbox::SESSION_SOCKET_NAME)).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = session_listener.accept().unwrap();
        stream.write_all(b"hello-137\n").unwrap();
    });

    let real_home = std::env::var("HOME").unwrap_or_default();
    std::fs::write(socket_dir.join(EXPECT), format!("{real_home}\n{runtime_socket}\n{}\n{}\n", main_socket.display(), base.join("fakehome/.ssh").display())).unwrap();

    let login = base.join("real-auth.json");
    std::fs::write(&login, "{\"token\":\"137\"}").unwrap();
    let cerbo_dir = base.join("cerbo-pkg/bin");
    std::fs::create_dir_all(&cerbo_dir).unwrap();
    std::fs::write(cerbo_dir.join("cerbo"), "#!/bin/sh\n").unwrap();

    let env = HostEnv::from_process();
    let agent_home = sandbox::prepare_home(&base.join("agents"), AgentKind::Opencode).unwrap();
    // A user's own setup to share: ~/.ssh, an ssh-agent and agenix secrets
    // under the runtime directory, as on the real host.
    let fake_home = base.join("fakehome");
    std::fs::create_dir_all(fake_home.join(".ssh")).unwrap();
    std::fs::write(fake_home.join(".ssh/config"), "Host t137\n  HostName 10.0.0.137\n  User u137\n").unwrap();
    let runtime = base.join("rt");
    std::fs::create_dir_all(runtime.join("agenix.d/1")).unwrap();
    std::fs::write(runtime.join("agenix.d/1/key137"), "secret-137\n").unwrap();
    std::os::unix::fs::symlink(runtime.join("agenix.d/1"), runtime.join("agenix")).unwrap();
    std::fs::create_dir_all(runtime.join("gcr")).unwrap();
    let _ssh_agent = UnixListener::bind(runtime.join("gcr/ssh")).unwrap();
    std::fs::write(runtime.join("not-shared"), "x").unwrap();
    let host = HostEnv {
        home: Some(fake_home.clone()),
        xdg_runtime_dir: Some(runtime.clone()),
        ssh_auth_sock: Some(runtime.join("gcr/ssh")),
        ..Default::default()
    };
    let shares = sandbox::host_shares(AgentKind::Opencode, &host, &RealFs);
    let spec = SessionSpec {
        kind: AgentKind::Opencode,
        agent_binary: std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap(),
        vault: vault.clone(),
        socket_dir: socket_dir.clone(),
        agent_home,
        cerbo_bin: cerbo_dir.join("cerbo"),
        login_file: Some(login.clone()),
        real_home: env.home.clone(),
        host_path: env.path.clone(),
        protected: Vec::new(),
        shares,
        files_dir: None,
    };
    let launch = sandbox::plan(&Confinement::Bwrap(bwrap), &spec, &RealFs).unwrap();
    assert!(launch.sandboxed);
    let output = launch
        .command()
        // Whatever the daemon's own environment holds must not reach the agent.
        .env("LEAK_137", "secret")
        .output()
        .unwrap();
    server.join().unwrap();
    std::fs::remove_file("/tmp/outside-marker-137").ok();
    assert!(
        output.status.success(),
        "the sandboxed child failed: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );

    let report = std::fs::read_to_string(socket_dir.join(REPORT)).expect("the child wrote no report");
    let get = |k: &str| {
        report
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .unwrap_or_else(|| panic!("no {k} in {report}"))
            .to_string()
    };

    assert_eq!(get("cwd"), vault.display().to_string(), "the vault is the working directory at its real path");
    assert_eq!(get("vault_note_readable"), "true");
    assert_eq!(get("vault_write_errno"), "30", "writing into the vault is EROFS: {report}");
    assert!(!vault.join("new.md").exists());
    assert_eq!(get("real_home_leaks"), "", "nothing of the real home is visible: {report}");
    assert_eq!(get("runtime_socket_visible"), "false", "{report}");
    assert_eq!(get("main_socket_visible"), "false", "{report}");
    assert_eq!(get("tmp_is_private"), "true");
    assert_eq!(get("socket"), "hello-137", "the session socket is connectable: {report}");
    assert_eq!(get("home"), "/home/agent");
    assert_eq!(get("home_writable"), "true");
    assert_eq!(get("login_content"), "{\"token\":\"137\"}");
    assert_eq!(get("login_writable"), "true");
    assert_eq!(get("ssh_config_has_host"), "true", "{report}");
    assert_eq!(get("ssh_dir_writable"), "false", "~/.ssh is read-only: {report}");
    assert!(!fake_home.join(".ssh/probe").exists());
    assert_eq!(get("secret"), "secret-137", "the agenix secrets are readable at their real path: {report}");
    assert_eq!(get("ssh_agent"), "connected", "{report}");
    assert_eq!(get("ssh_dir_at_real_path"), "true", "{report}");
    // The Nix build sandbox has no ssh: there only the files are checked.
    if cerboid::agents::which("ssh", env.path.as_ref()).is_some() {
        assert_eq!(get("ssh_g"), "user u137;hostname 10.0.0.137", "ssh reads ~/.ssh/config: {report}");
    } else {
        eprintln!("SKIPPED ssh -G: no ssh on PATH here");
    }
    let names = get("env");
    assert!(!names.contains("LEAK_137"), "the environment is cleared: {names}");
    assert!(
        names.split(',').all(|n| {
            matches!(n, "PATH" | "HOME" | "LANG" | "PWD" | "SHLVL" | "_" | "CERBO_SOCKET" | "CERBO_BIN" | "SSH_AUTH_SOCK")
                || n.starts_with("XDG_")
                || n.starts_with("OPENCODE_")
        }),
        "unexpected variables: {names}"
    );
}

#[test]
fn a_missing_bwrap_refuses_the_session_with_the_reason() {
    use cerbo_core::agent::SandboxMode;
    let err = sandbox::confinement(SandboxMode::Bwrap, Some("/nonexistent/bwrap".into())).unwrap_err();
    assert!(err.contains("CERBO_BWRAP"), "{err}");
}

/// The user's real ssh from inside the sandbox, as the agent gets it: the real
/// `~/.ssh`, ssh-agent and system ssh config. Connects to `CERBO_SSH_PROBE_HOST`
/// (BatchMode, runs `true`) and prints what happened. Run by hand:
///
/// ```text
/// CERBO_SSH_PROBE_HOST=beast cargo test -p cerboid --test sandbox_bwrap -- --ignored --nocapture
/// ```
#[test]
#[ignore = "uses the real ~/.ssh and ssh-agent, and CERBO_SSH_PROBE_HOST"]
fn real_ssh_works_from_the_sandbox() {
    let Some(bwrap) = bwrap_or_skip() else { return };
    let Some(probe_host) = std::env::var("CERBO_SSH_PROBE_HOST").ok().filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))) else {
        eprintln!("SKIPPED: CERBO_SSH_PROBE_HOST is not set");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    // The "agent" is bash; OpenCode's argument `acp` makes it run the vault's `acp`.
    let vault = base.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    // A header helper of an MCP server (CERBO_HEADERS_HELPER), run as Claude
    // Code runs it; only whether it produced a header is printed, never the key.
    let helper = std::env::var("CERBO_HEADERS_HELPER").ok().filter(|h| h.starts_with("/nix/store/")).map_or(String::new(), |h| {
        format!("{h} | grep -q Authorization && echo \"headers helper: ok\" || echo \"headers helper: failed\"\n")
    });
    std::fs::write(
        vault.join("acp"),
        format!(
            "echo \"ssh-agent: $(ssh-add -l 2>&1 | wc -l) key(s), rc=$?\"\n\
             ssh -o BatchMode=yes -o ConnectTimeout=5 {probe_host} true; echo \"ssh {probe_host} rc=$?\"\n\
             {helper}"
        ),
    )
    .unwrap();
    let socket_dir = base.join("sock");
    std::fs::create_dir_all(&socket_dir).unwrap();
    let env = HostEnv::from_process();
    let shares = sandbox::host_shares(AgentKind::Opencode, &env, &RealFs);
    eprintln!("shared: ssh {:?}, ssh-agent {:?}, runtime {:?}", shares.ssh_dir, shares.ssh_auth_sock, shares.runtime_paths);
    let bash = std::fs::canonicalize(cerboid::agents::which("bash", env.path.as_ref()).expect("bash on PATH")).unwrap();
    let spec = SessionSpec {
        kind: AgentKind::Opencode,
        agent_binary: bash,
        vault: vault.clone(),
        socket_dir,
        agent_home: sandbox::prepare_home(&base.join("agents"), AgentKind::Opencode).unwrap(),
        cerbo_bin: std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap(),
        login_file: None,
        real_home: env.home.clone(),
        host_path: env.path.clone(),
        protected: Vec::new(),
        shares,
        files_dir: None,
    };
    let launch = sandbox::plan(&Confinement::Bwrap(bwrap), &spec, &RealFs).unwrap();
    let output = launch.command().output().unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    eprintln!("{out}{}", String::from_utf8_lossy(&output.stderr));
    assert!(out.contains(&format!("ssh {probe_host} rc=0")), "ssh from the sandbox failed");
}
