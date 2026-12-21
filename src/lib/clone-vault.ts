/**
 * "Add vault from git" (spec `vault-git`, "Add a vault by cloning"): clone a
 * vault repository into a missing or empty folder, or into Cerbo's vault
 * storage when no folder is given (spec `vault-storage`, "Clone into
 * storage"), and register it. The
 * desktop layer answers with one of four outcomes; a token goes to it once,
 * when the person types it, and never comes back.
 */

import { Channel } from '@tauri-apps/api/core';
import { vaultFolderName } from './vault-storage';
import { remoteKind, SSH_SUPPORTED } from './remote-url';

/** A registered vault, as `vault_clone` answers it. */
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
  return last.replace(/\.git$/i, '').replace(/\.cerbo$/, '');
}

/**
 * The warning a clone of `url` gets when its repository is not named
 * `<slug>.cerbo.git` (spec `vault-folder-name`, "Warning for a repository
 * without the suffix"), or `null`. The clone goes ahead all the same.
 */
export function cloneUrlWarning(url: string): string | null {
  const path = url.trim().replace(/[?#].*$/, '').replace(/[/\\]+$/, '');
  const last = (path.split(/[/\\:]/).pop() ?? '').replace(/\.git$/i, '');
  if (!last || /.\.cerbo$/.test(last)) return null;
  const folder = vaultFolderName(last);
  return folder ? `The repository is not named like a Cerbo vault; rename it to ${folder}.git so a plain git clone gives the folder ${folder}.` : null;
}

/** The folder a clone of `url` gets in the vault storage: `<slug>.cerbo`, or `null`. */
export function cloneFolderName(url: string, name = ''): string | null {
  return vaultFolderName(name.trim() || repoName(url));
}

/**
 * The name a clone gets when the person does not type one: the folder's
 * last segment without `.cerbo`, or with no folder (into storage) the
 * repository's name from the URL without `.git` and `.cerbo`.
 */
export function defaultCloneName(url: string, path: string): string {
  return path.trim() ? folderName(path) : repoName(url);
}

/** The default vault name for a target folder: its last segment without `.cerbo`. */
export function folderName(path: string): string {
  const parts = path.trim().split(/[/\\]/).filter((p) => p !== '');
  return (parts.pop() ?? '').replace(/(.)\.cerbo$/, '$1');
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

/** A clone's stages, in the order it passes them (spec "Clone progress"). */
export type CloneStage = 'connecting' | 'receiving' | 'resolving' | 'checking_out' | 'downloading' | 'registering';

/** One progress update from `vault_clone`; `total` is `null` until known. */
export interface CloneProgress {
  stage: CloneStage;
  done: number;
  total: number | null;
  bytes: number | null;
}

export const STAGE_LABELS: Record<CloneStage, string> = {
  connecting: 'Connecting',
  receiving: 'Receiving',
  resolving: 'Resolving',
  checking_out: 'Checking out',
  downloading: 'Downloading attachments',
  registering: 'Registering the vault',
};

const STAGE_UNITS: Partial<Record<CloneStage, string>> = {
  receiving: 'objects',
  resolving: 'deltas',
  checking_out: 'files',
};

/** `1370` → `1.3 KiB`; bytes below 1 KiB as `137 B`. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KiB', 'MiB', 'GiB', 'TiB'];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

/** The bar's value, 0–100, or `null` for a spinner (no total yet). */
export function percent(p: CloneProgress): number | null {
  if (p.total === null || p.total <= 0) return null;
  return Math.min(100, Math.round((Math.min(p.done, p.total) * 100) / p.total));
}

/** The counts under the bar: `137 / 1370 objects · 1.2 MiB`, or `''`. */
export function progressText(p: CloneProgress): string {
  const parts: string[] = [];
  if (p.total !== null && p.total > 0) {
    const unit = STAGE_UNITS[p.stage];
    parts.push(`${Math.min(p.done, p.total)} / ${p.total}${unit ? ` ${unit}` : ''}`);
  }
  if (p.bytes) parts.push(formatBytes(p.bytes));
  return parts.join(' · ');
}

/**
 * The progress to show after `next` arrives: within one stage (and total) it
 * never goes back, since updates around a stage change can come out of order.
 */
export function mergeProgress(shown: CloneProgress | null, next: CloneProgress): CloneProgress {
  if (shown && shown.stage === next.stage && shown.total === next.total && next.done < shown.done) {
    return { ...shown, bytes: Math.max(shown.bytes ?? 0, next.bytes ?? 0) || shown.bytes };
  }
  return next;
}

/** Makes the channel `vault_clone` sends its progress to; a fake in tests. */
export type MakeChannel = (onMessage: (p: CloneProgress) => void) => unknown;

const tauriChannel: MakeChannel = (onMessage) => new Channel<CloneProgress>(onMessage);

/** Run the clone; `onProgress` gets how far it got, throttled by the desktop layer. */
export function cloneVault(
  invoke: Invoke,
  request: CloneRequest,
  onProgress: (p: CloneProgress) => void = () => {},
  makeChannel: MakeChannel = tauriChannel,
): Promise<CloneAnswer> {
  return invoke<CloneAnswer>('vault_clone', {
    url: request.url.trim(),
    path: request.path?.trim() ?? '',
    name: request.name?.trim() || null,
    initEmpty: request.initEmpty ?? false,
    username: request.username?.trim() || null,
    token: request.token || null,
    passphrase: request.passphrase || null,
    trustHost: request.trustHost || null,
    onProgress: makeChannel(onProgress),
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
