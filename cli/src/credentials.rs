//! Credentials for `cerbo git` network commands (spec
//! `vault-git-credentials`): the OS credential store, then
//! `CERBO_GIT_USERNAME`/`CERBO_GIT_TOKEN` (which never prompt), else a prompt
//! on the terminal. The token is read with echo off and never printed.

use cerbo_core::git::credentials::{self, Access, PassphraseRequest, Prompt, PromptRequest};
use cerbo_core::git::ssh::HostKey;
use cerbo_core::git::{BasicAuth, Credentials};
use std::io::{BufRead, IsTerminal, Write};

/// What a run with no terminal and no environment credentials is told.
const HINT: &str = "Run the command in a terminal to be asked, or set CERBO_GIT_USERNAME and CERBO_GIT_TOKEN";

/// The credentials of one CLI run. Network commands (clone, sync) pass it to
/// the core operations and print [`Credentials::notes`] afterwards.
pub fn cli_credentials() -> Credentials {
    let mut creds = Credentials::new(credentials::os_store())
        .with_env(credentials::env_credentials())
        .with_hint(HINT);
    if std::io::stdin().is_terminal() && std::io::stderr().is_terminal() {
        creds = creds.with_prompt(Box::new(TerminalPrompt));
    }
    creds
}

/// Asks on the terminal: the user name visibly, the token with echo off.
struct TerminalPrompt;

impl Prompt for TerminalPrompt {
    fn ask(&mut self, request: &PromptRequest) -> Option<BasicAuth> {
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        let mut err = std::io::stderr();
        ask_with(request, &mut input, &mut err, read_hidden)
    }

    fn passphrase(&mut self, request: &PassphraseRequest) -> Option<String> {
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        let mut err = std::io::stderr();
        ask_passphrase_with(request, &mut input, &mut err, read_hidden)
    }

    fn trust_host(&mut self, key: &HostKey) -> bool {
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        let mut err = std::io::stderr();
        ask_trust_with(key, &mut input, &mut err)
    }
}

/// Ask for the passphrase of an SSH key file (change `add-ssh-remotes`),
/// read with `read_line` (echo off on a terminal). `None` when the answer
/// is empty or input ends.
pub(crate) fn ask_passphrase_with<R: BufRead, W: Write>(
    request: &PassphraseRequest,
    input: &mut R,
    output: &mut W,
    read_line: impl FnOnce(&mut R) -> Option<String>,
) -> Option<String> {
    if request.wrong {
        let _ = writeln!(output, "That passphrase was wrong.");
    }
    let _ = write!(output, "Passphrase for the SSH key {} (input hidden): ", request.key.display());
    let _ = output.flush();
    let line = read_line(input);
    let _ = writeln!(output);
    let passphrase = line?.trim_end_matches(['\r', '\n']).to_string();
    (!passphrase.is_empty()).then_some(passphrase)
}

/// Ask whether to trust an SSH host not in `known_hosts`, as ssh does:
/// only `yes` trusts it.
pub(crate) fn ask_trust_with<R: BufRead, W: Write>(key: &HostKey, input: &mut R, output: &mut W) -> bool {
    let _ = writeln!(output, "The authenticity of host '{}' can't be established.", key.name());
    let _ = writeln!(output, "{} key fingerprint is {}.", key.key_type, key.fingerprint);
    let _ = write!(output, "Are you sure you want to continue connecting and add it to ~/.ssh/known_hosts (yes/no)? ");
    let _ = output.flush();
    let mut answer = String::new();
    if input.read_line(&mut answer).is_err() {
        return false;
    }
    answer.trim().eq_ignore_ascii_case("yes")
}

/// The prompt's dialogue over `input`/`output`; `read_token` reads the token
/// line (with echo off on a terminal). `None` when the user gives an empty
/// user name or token, or input ends.
pub(crate) fn ask_with<R: BufRead, W: Write>(
    request: &PromptRequest,
    input: &mut R,
    output: &mut W,
    read_token: impl FnOnce(&mut R) -> Option<String>,
) -> Option<BasicAuth> {
    let _ = writeln!(output, "{}", prompt_intro(request));
    let _ = write!(output, "Username for {}: ", request.origin);
    let _ = output.flush();
    let mut username = String::new();
    input.read_line(&mut username).ok()?;
    let username = username.trim().to_string();
    if username.is_empty() {
        return None;
    }
    let _ = write!(output, "Token for {username}@{} (input hidden): ", request.origin);
    let _ = output.flush();
    let token = read_token(input);
    let _ = writeln!(output);
    let token = token?.trim_end_matches(['\r', '\n']).to_string();
    if token.is_empty() {
        return None;
    }
    Some(BasicAuth { username, password: token })
}

/// The line before the questions: why credentials are needed, and whether
/// they will be remembered.
fn prompt_intro(request: &PromptRequest) -> String {
    let why = if request.rejected {
        format!("The server at {} refused the stored credentials.", request.origin)
    } else {
        format!("The server at {} needs a user name and a personal access token.", request.origin)
    };
    let need = match request.access {
        Access::Write => "The token needs write access to the repository (Forgejo and Gitea: write:repository).",
        Access::Read => "The token needs read access to the repository (Forgejo and Gitea: read:repository).",
    };
    let keep = if request.remembered {
        "They are stored in the system credential store once they work."
    } else {
        "No credential store is available: they will not be remembered."
    };
    format!("{why} {need} {keep}")
}

/// One line from `input` with terminal echo off when stdin is a terminal.
fn read_hidden<R: BufRead>(input: &mut R) -> Option<String> {
    let _echo = EchoOff::new();
    let mut line = String::new();
    input.read_line(&mut line).ok()?;
    Some(line)
}

/// Turns terminal echo off on stdin until dropped. A signal that ends the
/// process meanwhile (Ctrl-C, a closed terminal) would skip `Drop` and
/// leave the shell without echo, so while echo is off those signals first
/// restore the terminal, then end the process as they would have.
struct EchoOff {
    #[cfg(unix)]
    saved: Option<libc::termios>,
    #[cfg(unix)]
    previous: Vec<(libc::c_int, libc::sigaction)>,
}

/// The signals whose default action ends the process from a terminal.
#[cfg(unix)]
const ENDING_SIGNALS: [libc::c_int; 4] = [libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGHUP];

/// The terminal attributes to restore from a signal handler, valid while
/// [`ECHO_SAVED_SET`] is true (written before it is set).
#[cfg(unix)]
static mut ECHO_SAVED: std::mem::MaybeUninit<libc::termios> = std::mem::MaybeUninit::uninit();
#[cfg(unix)]
static ECHO_SAVED_SET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Restore the terminal, then let `signal` do what it does by default.
/// Only async-signal-safe calls: tcsetattr, signal, raise.
#[cfg(unix)]
extern "C" fn restore_echo_and_reraise(signal: libc::c_int) {
    // SAFETY: ECHO_SAVED is fully written before ECHO_SAVED_SET is set, and
    // not written again while it is set.
    unsafe {
        if ECHO_SAVED_SET.load(std::sync::atomic::Ordering::SeqCst) {
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, (&raw const ECHO_SAVED).cast::<libc::termios>());
        }
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}

impl EchoOff {
    #[cfg(unix)]
    fn new() -> EchoOff {
        // SAFETY: tcgetattr/tcsetattr on fd 0 with a zeroed termios they
        // fill; sigaction with a zeroed struct naming a valid handler.
        unsafe {
            let mut term: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(libc::STDIN_FILENO, &mut term) != 0 {
                return EchoOff { saved: None, previous: Vec::new() };
            }
            let saved = term;
            (&raw mut ECHO_SAVED).cast::<libc::termios>().write(saved);
            ECHO_SAVED_SET.store(true, std::sync::atomic::Ordering::SeqCst);
            let mut previous = Vec::new();
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = restore_echo_and_reraise as *const () as libc::sighandler_t;
            libc::sigemptyset(&mut action.sa_mask);
            for signal in ENDING_SIGNALS {
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(signal, &action, &mut old) == 0 {
                    previous.push((signal, old));
                }
            }
            let mut echo_off = EchoOff { saved: Some(saved), previous };
            term.c_lflag &= !libc::ECHO;
            term.c_lflag |= libc::ECHONL;
            if libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &term) != 0 {
                echo_off.saved = None;
            }
            echo_off
        }
    }

    #[cfg(not(unix))]
    fn new() -> EchoOff {
        EchoOff {}
    }
}

impl Drop for EchoOff {
    fn drop(&mut self) {
        #[cfg(unix)]
        // SAFETY: restores the attributes read in `new`, then the signal
        // actions `new` replaced.
        unsafe {
            if let Some(saved) = &self.saved {
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, saved);
            }
            for (signal, old) in &self.previous {
                libc::sigaction(*signal, old, std::ptr::null_mut());
            }
            ECHO_SAVED_SET.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// `cerbo git logout <host>`: remove the stored credentials for `host`.
/// Returns the store key and whether an entry was removed.
pub fn logout(host: &str) -> Result<(String, bool), String> {
    let store = credentials::os_store().map_err(|why| format!("no credential store is available: {why}"))?;
    credentials::forget(store.as_ref(), host).map_err(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(rejected: bool, remembered: bool) -> PromptRequest {
        PromptRequest { origin: "https://forge.example".into(), access: Access::Write, rejected, remembered }
    }

    #[test]
    fn asks_user_name_then_token_and_never_echoes_the_token() {
        let mut input = std::io::Cursor::new(b"ann\ntok-137\n".to_vec());
        let mut output = Vec::new();
        let auth = ask_with(&request(false, true), &mut input, &mut output, |i| {
            let mut line = String::new();
            i.read_line(&mut line).ok()?;
            Some(line)
        })
        .unwrap();
        assert_eq!(auth, BasicAuth { username: "ann".into(), password: "tok-137".into() });
        let shown = String::from_utf8(output).unwrap();
        assert!(shown.contains("Username for https://forge.example: "), "{shown}");
        assert!(shown.contains("Token for ann@https://forge.example (input hidden): "), "{shown}");
        assert!(shown.contains("write access"), "{shown}");
        assert!(!shown.contains("tok-137"), "{shown}");
    }

    fn host_key() -> HostKey {
        HostKey::from_blob("forge.example", 22, b"\0\0\0\x0bssh-ed25519\0\0\0\x03key")
    }

    #[test]
    fn asks_ssh_passphrase_hidden_and_says_when_it_was_wrong() {
        let request = PassphraseRequest { key: "/home/ann/.ssh/id_ed25519".into(), wrong: true };
        let mut input = std::io::Cursor::new(b"pass-137\n".to_vec());
        let mut output = Vec::new();
        let read = |i: &mut std::io::Cursor<Vec<u8>>| {
            let mut line = String::new();
            i.read_line(&mut line).ok()?;
            Some(line)
        };
        assert_eq!(ask_passphrase_with(&request, &mut input, &mut output, read).as_deref(), Some("pass-137"));
        let shown = String::from_utf8(output).unwrap();
        assert!(shown.contains("That passphrase was wrong."), "{shown}");
        assert!(shown.contains("/home/ann/.ssh/id_ed25519 (input hidden)"), "{shown}");
        assert!(!shown.contains("pass-137"), "{shown}");
        let mut empty = std::io::Cursor::new(b"\n".to_vec());
        assert_eq!(ask_passphrase_with(&request, &mut empty, &mut Vec::new(), read), None);
    }

    #[test]
    fn trusts_a_host_only_on_yes() {
        let key = host_key();
        let mut output = Vec::new();
        assert!(ask_trust_with(&key, &mut std::io::Cursor::new(b"yes\n".to_vec()), &mut output));
        let shown = String::from_utf8(output).unwrap();
        assert!(shown.contains("forge.example") && shown.contains(&key.fingerprint), "{shown}");
        for no in ["no\n", "y\n", "\n", ""] {
            assert!(!ask_trust_with(&key, &mut std::io::Cursor::new(no.as_bytes().to_vec()), &mut Vec::new()), "{no:?}");
        }
    }

    #[test]
    fn empty_answers_decline() {
        let mut input = std::io::Cursor::new(b"\n".to_vec());
        let mut output = Vec::new();
        assert_eq!(ask_with(&request(false, true), &mut input, &mut output, |_| None), None);
        let mut input = std::io::Cursor::new(b"ann\n\n".to_vec());
        let read = |i: &mut std::io::Cursor<Vec<u8>>| {
            let mut line = String::new();
            i.read_line(&mut line).ok()?;
            Some(line)
        };
        assert_eq!(ask_with(&request(false, true), &mut input, &mut output, read), None);
    }

    /// Ctrl-C at the hidden token prompt ends the process as usual and
    /// leaves the terminal with echo on. Runs in a forked child whose stdin
    /// is a fresh pseudo-terminal.
    #[cfg(unix)]
    #[test]
    fn interrupt_while_echo_is_off_restores_echo() {
        // SAFETY: plain libc calls on descriptors opened here; the child
        // only touches its own copies and ends with _exit or the signal.
        unsafe {
            let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(master >= 0);
            assert!(libc::grantpt(master) == 0 && libc::unlockpt(master) == 0);
            let mut name = [0 as libc::c_char; 128];
            assert_eq!(libc::ptsname_r(master, name.as_mut_ptr(), name.len()), 0);
            let slave = libc::open(name.as_ptr(), libc::O_RDWR | libc::O_NOCTTY);
            assert!(slave >= 0);
            let echo_on = |fd| {
                let mut term: libc::termios = std::mem::zeroed();
                assert_eq!(libc::tcgetattr(fd, &mut term), 0);
                term.c_lflag & libc::ECHO != 0
            };
            assert!(echo_on(slave));
            let pid = libc::fork();
            assert!(pid >= 0);
            if pid == 0 {
                libc::dup2(slave, libc::STDIN_FILENO);
                let echo = EchoOff::new();
                let mut term: libc::termios = std::mem::zeroed();
                libc::tcgetattr(libc::STDIN_FILENO, &mut term);
                if term.c_lflag & libc::ECHO != 0 {
                    libc::_exit(3);
                }
                libc::raise(libc::SIGINT);
                drop(echo);
                libc::_exit(4);
            }
            let mut status = 0;
            assert_eq!(libc::waitpid(pid, &mut status, 0), pid);
            assert!(
                libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGINT,
                "the child did not end by SIGINT (status {status})"
            );
            assert!(echo_on(slave), "echo stayed off after Ctrl-C");
            libc::close(slave);
            libc::close(master);
        }
    }

    #[test]
    fn intro_says_when_nothing_is_remembered() {
        assert!(prompt_intro(&request(false, false)).contains("will not be remembered"));
        assert!(prompt_intro(&request(true, true)).contains("refused"));
    }
}
