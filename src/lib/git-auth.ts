/**
 * Asking for git credentials when a Sync or a submodule Fetch needs them
 * (spec `vault-git-credentials`, "Asking for credentials"; design D7).
 * cerboid answers a person's sync or fetch with the error code
 * `auth_required` when the remote wants a user name and token that none of
 * the stored credentials satisfy. The window then asks in a dialog and runs
 * the same call again with what the person typed; cerboid stores them in the
 * OS credential store only once the call worked. A token goes out once per
 * attempt and is never kept here.
 *
 * Pure helpers, free of Tauri and Svelte, so they run under vitest.
 */

/** The error code cerboid gives when the remote wants credentials. */
export const AUTH_REQUIRED = 'auth_required';

/** What the person typed in the dialog. */
export interface TypedCredentials {
  username: string;
  token: string;
}

/** What the dialog is asked to show. */
export interface CredentialsQuestion {
  /** cerboid's message: which server, and the access the token needs. */
  message: string;
  /** The server refused the user name and token typed last time. */
  rejected: boolean;
}

/**
 * Shows the dialog; resolves with what the person typed, or `null` when they
 * cancel.
 */
export type AskCredentials = (question: CredentialsQuestion) => Promise<TypedCredentials | null>;

/**
 * The remote the sign-in dialog names: its host (with a port that is not the
 * scheme's default) for the title, and the URL without any user name,
 * password, query or fragment, so a pasted token never shows. `null` when
 * `url` is not an http(s) URL.
 */
export function remoteLabel(url: string | null | undefined): { host: string; url: string } | null {
  if (!url) return null;
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return null;
  }
  if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return null;
  parsed.username = '';
  parsed.password = '';
  parsed.search = '';
  parsed.hash = '';
  return { host: parsed.host, url: parsed.toString() };
}

/** Whether a failed command says the remote wants credentials. */
export function isAuthRequired(e: unknown): e is { code: string; message: string } {
  return !!e && typeof e === 'object' && (e as { code?: unknown }).code === AUTH_REQUIRED;
}

function messageOf(e: unknown): string {
  if (e && typeof e === 'object' && typeof (e as { message?: unknown }).message === 'string') {
    return (e as { message: string }).message;
  }
  return String(e);
}

/**
 * Run `call` (a sync or a fetch) and, while it fails with `auth_required`,
 * ask for a user name and token and run it again with them. Resolves with the
 * call's answer; rejects with the call's error when it fails otherwise, or
 * with the last `auth_required` error when the person cancels.
 */
export async function withCredentials<T>(
  call: (credentials: TypedCredentials | null) => Promise<T>,
  ask: AskCredentials,
): Promise<T> {
  let typed: TypedCredentials | null = null;
  for (;;) {
    try {
      return await call(typed);
    } catch (e) {
      if (!isAuthRequired(e)) throw e;
      const answer = await ask({ message: messageOf(e), rejected: typed !== null });
      if (!answer || answer.username.trim() === '' || answer.token === '') throw e;
      typed = { username: answer.username.trim(), token: answer.token };
    }
  }
}

/** The arguments of `git_sync` and `vault_fetch` with what the person typed, if anything. */
export function credentialArgs(typed: TypedCredentials | null): { username: string | null; token: string | null } {
  return { username: typed?.username ?? null, token: typed?.token ?? null };
}
