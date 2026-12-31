//! What a git remote wants to know before a clone or a fetch goes on.

use cerbo_core::git::{GitError, ssh::HostKey};
use cerbo_core::rpc::{self, GitAuth, RpcError, SshAnswer};
use cerbruno_shell::{Shell, SignInAnswer, SignInAsk, SignInPurpose, SignInQuestion};
use rune::Tx;

use crate::remote;

/// What the person has answered so far. Kept only as long as its dialog.
#[derive(Clone, Default)]
pub(crate) struct Answers {
    pub auth: Option<GitAuth>,
    pub ssh: SshAnswer,
}

/// The remote asked something. `why` is what to show if nobody answers.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub question: SignInQuestion,
    pub why: String,
}

fn https(url: &str, why: String, answers: &Answers) -> Asked {
    Asked {
        question: SignInQuestion::Https {
            host: remote::host(url),
            url: url.to_owned(),
            refused: answers.auth.is_some().then(|| why.clone()),
        },
        why,
    }
}

fn unknown_host(key: &HostKey, why: String) -> Asked {
    Asked {
        question: SignInQuestion::UnknownHost {
            host: key.host.clone(),
            port: key.port,
            key_type: key.key_type.clone(),
            fingerprint: key.fingerprint.clone(),
        },
        why,
    }
}

/// The question behind an error of git, or the error itself.
pub(crate) fn of_git(e: &GitError, url: &str, answers: &Answers) -> Result<Asked, String> {
    let why = e.to_string();
    match e {
        GitError::SshPassphrase { key, wrong } => Ok(Asked {
            question: SignInQuestion::Passphrase {
                key_file: key.display().to_string(),
                wrong: *wrong,
            },
            why,
        }),
        GitError::SshHostUnknown(key) => Ok(unknown_host(key, why)),
        e if e.is_auth() => Ok(https(url, why, answers)),
        _ => Err(plain(why)),
    }
}

/// Why a remote did not answer, without the words of HTTP.
fn plain(why: String) -> String {
    if why.contains("http status code: 404") {
        "There is no repository at this address, or you may not see it.".into()
    } else {
        why
    }
}

/// [`of_git`] for an error of the daemon.
pub(crate) fn of_daemon(e: RpcError, url: &str, answers: &Answers) -> Result<Asked, String> {
    let data = e.data.unwrap_or_default();
    match e.code.as_str() {
        rpc::CODE_AUTH_REQUIRED => Ok(https(url, e.message, answers)),
        rpc::CODE_SSH_PASSPHRASE_REQUIRED => Ok(Asked {
            question: SignInQuestion::Passphrase {
                key_file: data["key"].as_str().unwrap_or_default().to_owned(),
                wrong: data["wrong"].as_bool().unwrap_or_default(),
            },
            why: e.message,
        }),
        rpc::CODE_SSH_HOST_UNKNOWN => match serde_json::from_value::<HostKey>(data) {
            Ok(key) => Ok(unknown_host(&key, e.message)),
            Err(_) => Err(e.message),
        },
        _ => Err(plain(e.message)),
    }
}

/// Ask the person; `then` gets the answers so far with the new one, or why the
/// remote did not go on.
pub(crate) fn ask(
    s: &mut Shell,
    purpose: SignInPurpose,
    asked: Asked,
    mut answers: Answers,
    then: impl FnOnce(&mut Shell, Result<Answers, String>, &mut Tx) + 'static,
    tx: &mut Tx,
) {
    let Asked { question, why } = asked;
    let done = move |s: &mut Shell, answer: SignInAnswer, tx: &mut Tx| {
        let answers = match answer {
            SignInAnswer::Https(auth) => {
                answers.auth = Some(auth);
                Ok(answers)
            }
            SignInAnswer::Ssh(ssh) => {
                answers.ssh.passphrase = ssh.passphrase.or(answers.ssh.passphrase);
                answers.ssh.trust_host = ssh.trust_host.or(answers.ssh.trust_host);
                Ok(answers)
            }
            SignInAnswer::Cancelled => Err(why),
        };
        then(s, answers, tx);
    };
    let sign_in = s.services().sign_in;
    sign_in(s, SignInAsk { purpose, question }, Box::new(done), tx);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const URL: &str = "https://forge.example/you/notes.git";

    #[test]
    fn a_refused_answer_is_asked_again_with_the_reason() {
        let refused = |answers: &Answers| {
            let e = RpcError::new(rpc::CODE_AUTH_REQUIRED, "wrong token");
            match of_daemon(e, URL, answers).unwrap().question {
                SignInQuestion::Https { host, refused, .. } => (host, refused),
                other => panic!("{other:?}"),
            }
        };
        let host = || "forge.example".to_owned();
        assert_eq!(refused(&Answers::default()), (host(), None));
        let answers = Answers {
            auth: Some(GitAuth {
                username: "person".into(),
                token: "test-token".into(),
            }),
            ..Answers::default()
        };
        assert_eq!(refused(&answers), (host(), Some("wrong token".into())));
    }

    #[test]
    fn the_daemon_tells_which_key_and_which_host() {
        let answers = Answers::default();
        let key = json!({ "key": "/keys/id_ed25519", "wrong": true });
        let e = RpcError::new(rpc::CODE_SSH_PASSPHRASE_REQUIRED, "locked").with_data(key);
        assert_eq!(
            of_daemon(e, URL, &answers).unwrap().question,
            SignInQuestion::Passphrase {
                key_file: "/keys/id_ed25519".into(),
                wrong: true
            }
        );
        let host = json!({
            "host": "forge.example", "port": 137, "key_type": "ssh-ed25519",
            "fingerprint": "SHA256:abc", "key": "AAAA",
        });
        let e = RpcError::new(rpc::CODE_SSH_HOST_UNKNOWN, "unknown").with_data(host);
        let asked = of_daemon(e, URL, &answers).unwrap();
        assert!(matches!(
            asked.question,
            SignInQuestion::UnknownHost { port: 137, .. }
        ));
        let e = RpcError::failed("no network");
        assert_eq!(of_daemon(e, URL, &answers), Err("no network".into()));
    }
}
