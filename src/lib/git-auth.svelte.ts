/**
 * The git sign-in dialog's state (spec `vault-git-credentials`, "Asking for
 * credentials"): a Sync or a submodule Fetch whose remote wants a user name
 * and token asks here, and waits for the person's answer. What they type is
 * handed to the waiting call once and not kept.
 */

import {
  remoteLabel,
  type AskSsh,
  type CredentialsQuestion,
  type HostKey,
  type PassphraseQuestion,
  type TypedCredentials,
} from './git-auth';

export const authState = $state({
  /** What the open dialog asks; null while it is closed. */
  question: null as CredentialsQuestion | null,
  /** What the credentials are for: "Sync", "Fetch". */
  action: '',
  /** The remote that asks, so the person knows which account's token to give; null while unknown. */
  remote: null as { host: string; url: string } | null,
});

let pending: ((answer: TypedCredentials | null) => void) | null = null;
/** The user name typed last, so asking again after a refused token keeps it. */
let typedUsername = '';

/** The user name typed last in this window ('' at first). */
export function lastUsername(): string {
  return typedUsername;
}

/**
 * Open the dialog and wait for the person's answer (null: cancelled).
 * `remoteUrl` looks up the URL of the remote that asks; the dialog names it
 * once known, and opens without it when the lookup fails.
 */
export function askCredentials(
  action: string,
  remoteUrl?: () => Promise<string | null>,
): (question: CredentialsQuestion) => Promise<TypedCredentials | null> {
  return (question) => {
    pending?.(null);
    authState.action = action;
    authState.question = question;
    authState.remote = null;
    remoteUrl?.().then(
      (url) => {
        if (authState.question === question) authState.remote = remoteLabel(url);
      },
      () => {},
    );
    return new Promise((resolve) => {
      pending = resolve;
    });
  };
}

/** The person signed in (or cancelled with null): close the dialog and answer the waiting call. */
export function answerCredentials(answer: TypedCredentials | null): void {
  const resolve = pending;
  pending = null;
  if (answer) typedUsername = answer.username;
  authState.question = null;
  authState.remote = null;
  resolve?.(answer);
}

// ── SSH questions (change `add-ssh-remotes`) ────────────────────────────────

/**
 * The SSH dialog's state: the passphrase of an encrypted key, or whether to
 * trust a host not in `known_hosts`. What the person answers goes to the
 * waiting call once and is not kept here.
 */
export const sshState = $state({
  /** The open passphrase question; null while none is asked. */
  passphrase: null as PassphraseQuestion | null,
  /** The open host-key question; null while none is asked. */
  host: null as { key: HostKey; message: string } | null,
  /** What the answer is for: "Sync", "Fetch", "Clone". */
  action: '',
});

let pendingPassphrase: ((answer: string | null) => void) | null = null;
let pendingTrust: ((answer: boolean) => void) | null = null;

/** The SSH questions of a `withCredentials` call for `action`, asked in the SSH dialog. */
export function askSsh(action: string): AskSsh {
  return {
    passphrase: (question) => {
      pendingPassphrase?.(null);
      sshState.action = action;
      sshState.passphrase = question;
      return new Promise((resolve) => {
        pendingPassphrase = resolve;
      });
    },
    trustHost: (key, message) => {
      pendingTrust?.(false);
      sshState.action = action;
      sshState.host = { key, message };
      return new Promise((resolve) => {
        pendingTrust = resolve;
      });
    },
  };
}

/** The person gave the passphrase (or cancelled with null). */
export function answerPassphrase(answer: string | null): void {
  const resolve = pendingPassphrase;
  pendingPassphrase = null;
  sshState.passphrase = null;
  resolve?.(answer);
}

/** The person trusted the host (true) or did not. */
export function answerTrust(answer: boolean): void {
  const resolve = pendingTrust;
  pendingTrust = null;
  sshState.host = null;
  resolve?.(answer);
}
