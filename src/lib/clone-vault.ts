/**
 * "Add vault from git" (spec `vault-git`, "Add a vault by cloning"): clone a
 * vault repository into a missing or empty folder, or into Cerbo's vault
 * storage when no folder is given (spec `vault-storage`, "Clone into
 * storage"), and register it. The
 * desktop layer answers with one of four outcomes; a token goes to it once,
 * when the person types it, and never comes back.
 */

/** A registered vault, as `vault_clone` answers it. */
import { remoteKind, SSH_SUPPORTED } from './remote-url';

export interface ClonedVault {
  id: string;
  name: string;
  path: string;
}

/** What `vault_clone` answers. */
export type CloneAnswer =
  | { status: 'cloned'; vault: ClonedVault; initialised: boolean; notDownloaded: string[]; notes: string[] }
  /** Old `.cerbo/` layout: kept and registered; opening it shows the migration dialog. */
  | { status: 'oldLayout'; vault: ClonedVault }
  /** Nothing kept: the person confirms before a new vault is initialised. */
  | { status: 'emptyRepository' }
  /** The remote wants a user name and token, or refused the ones given. */
  | { status: 'authRequired'; message: string; rejected: boolean }
  /** An SSH remote: the key file is encrypted (`wrong`: the passphrase given was refused). */
  | { status: 'sshPassphraseRequired'; message: string; key: string; wrong: boolean }
  /** An SSH remote: the host is not in known_hosts yet. */
  | { status: 'sshHostUnknown'; message: string; hostKey: HostKey };

/** An SSH server's host key, as cerbo asks about it (change `add-ssh-remotes`). */
export interface HostKey {
  host: string;
  port: number;
  key_type: string;
  /** `SHA256:…`, as OpenSSH shows it. */
  fingerprint: string;
  key: string;
}

export interface CloneRequest {
  url: string;
  /** The folder to clone into; empty or absent: the vault storage. */
  path?: string;
  name?: string;
  initEmpty?: boolean;
  username?: string;
  token?: string;
  /** The SSH key's passphrase, after `sshPassphraseRequired`. */
  passphrase?: string;
  /** The fingerprint the person confirmed, after `sshHostUnknown`. */
  trustHost?: string;
}

export type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

/** The repository's name from its URL: `https://forge.example/u/notes.git` → `notes`. */
export function repoName(url: string): string {
  const path = url.trim().replace(/[?#].*$/, '').replace(/[/\\]+$/, '');
  const last = path.split(/[/\\:]/).pop() ?? '';
  return last.replace(/\.git$/i, '');
}

/**
 * The name a clone gets when the person does not type one: the folder's
 * last segment, or with no folder (into storage, where folders are ids) the
 * repository's name from the URL (design D3 of `add-vault-storage`).
 */
export function defaultCloneName(url: string, path: string): string {
  return path.trim() ? folderName(path) : repoName(url);
}

/** The default vault name for a target folder: its last segment. */
export function folderName(path: string): string {
  const parts = path.trim().split(/[/\\]/).filter((p) => p !== '');
  return parts.pop() ?? '';
}

/** `folder` joined with `name`, with the separator the folder uses. */
export function joinPath(folder: string, name: string): string {
  if (!name) return folder;
  const sep = folder.includes('\\') && !folder.includes('/') ? '\\' : '/';
  return folder.replace(/[/\\]+$/, '') + sep + name;
}

/**
 * Why the form cannot be sent yet, or `null`. The remote's own checks run in
 * Rust too; these catch what the person can fix before anything happens. A
 * URL holding a token is never echoed back.
 */
export function formProblem(url: string, sshSupported = SSH_SUPPORTED): string | null {
  const u = url.trim();
  if (!u) return 'Enter the repository URL.';
  if (remoteKind(u) === 'ssh') {
    if (!sshSupported) return 'SSH remotes are desktop-only for now; use the repository’s https:// URL.';
    // A password in an SSH URL is refused; the user names the account.
    if (/^[a-z+]+:\/\/[^/@]*:[^/@]*@/i.test(u)) return 'Remove the password from the URL; Cerbo signs in with your SSH key.';
    return null;
  }
  const authority = /^[a-z][a-z0-9+.-]*:\/\/([^/]*)/i.exec(u)?.[1];
  if (authority?.includes('@')) {
    return 'Remove the user name or token from the URL; Cerbo asks for credentials and keeps them in the system credential store.';
  }
  return null;
}

/** Run the clone. */
export function cloneVault(invoke: Invoke, request: CloneRequest): Promise<CloneAnswer> {
  return invoke<CloneAnswer>('vault_clone', {
    url: request.url.trim(),
    path: request.path?.trim() ?? '',
    name: request.name?.trim() || null,
    initEmpty: request.initEmpty ?? false,
    username: request.username?.trim() || null,
    token: request.token || null,
    passphrase: request.passphrase || null,
    trustHost: request.trustHost || null,
  });
}

/** The message to show once the vault is open, or `null` when all went well. */
export function cloneNotice(answer: CloneAnswer): string | null {
  if (answer.status !== 'cloned') return null;
  const lines: string[] = [];
  const n = answer.notDownloaded.length;
  if (n > 0) {
    lines.push(`${n} attachment${n === 1 ? ' was' : 's were'} not downloaded; the next sync downloads ${n === 1 ? 'it' : 'them'}.`);
  }
  lines.push(...answer.notes);
  return lines.length ? lines.join(' ') : null;
}
