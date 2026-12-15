/**
 * The git sign-in dialog's state (spec `vault-git-credentials`, "Asking for
 * credentials"): a Sync or a submodule Fetch whose remote wants a user name
 * and token asks here, and waits for the person's answer. What they type is
 * handed to the waiting call once and not kept.
 */

import { remoteLabel, type CredentialsQuestion, type TypedCredentials } from './git-auth';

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
