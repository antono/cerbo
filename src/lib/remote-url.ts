/**
 * The HTTPS / SSH switch of a remote URL field (change `add-ssh-remotes`,
 * design D6; spec `vault-git`, "Git setup in Vault info"): which kind a URL
 * is, and the same repository's URL in the other form.
 *
 *   https://host[:port]/owner/repo.git  ⇄  git@host:owner/repo.git
 *   ssh://[user@]host[:port]/owner/repo.git  →  https://host/owner/repo.git
 *
 * A URL of neither known form is left as it is: the switch then only shows
 * the kind the person chose. Pure helpers, so vitest runs them.
 */

import { IS_MOBILE } from './platform';

export type RemoteKind = 'https' | 'ssh';

/** Whether this build can use SSH remotes: the desktop, not a phone. */
export const SSH_SUPPORTED = !IS_MOBILE;

const SSH_SCHEME = /^(ssh|git\+ssh|ssh\+git):\/\//i;
/** scp-like `user@host:path`: a user, no slash before the colon. */
const SCP_LIKE = /^([^@/:\s]+)@(\[[^\]]+\]|[^/:\s]+):(?!\/\/)(.+)$/;

/** The kind of `url`, or `null` when it is empty or neither. */
export function remoteKind(url: string): RemoteKind | null {
  const u = url.trim();
  if (!u) return null;
  if (/^https?:\/\//i.test(u)) return 'https';
  if (SSH_SCHEME.test(u) || SCP_LIKE.test(u)) return 'ssh';
  return null;
}

interface Parts {
  host: string;
  path: string;
}

/** Host and repository path of an https or SSH URL; `null` for other text. */
function parts(url: string): Parts | null {
  const u = url.trim();
  const scp = SCP_LIKE.exec(u);
  if (scp && !SSH_SCHEME.test(u)) {
    return { host: scp[2].replace(/^\[|\]$/g, ''), path: scp[3].replace(/^\/+/, '') };
  }
  const full = /^(?:https?|ssh|git\+ssh|ssh\+git):\/\/(?:[^@/]*@)?(\[[^\]]+\]|[^/:]+)(?::\d+)?\/(.+)$/i.exec(u);
  if (!full) return null;
  return { host: full[1].replace(/^\[|\]$/g, ''), path: full[2].replace(/^\/+/, '') };
}

function bracketed(host: string): string {
  return host.includes(':') ? `[${host}]` : host;
}

/** `url` as an SSH URL (`git@host:owner/repo.git`), or as it is. */
export function toSsh(url: string): string {
  if (remoteKind(url) === 'ssh') return url;
  const p = parts(url);
  return p ? `git@${bracketed(p.host)}:${p.path}` : url;
}

/** `url` as an https URL (`https://host/owner/repo.git`), or as it is. */
export function toHttps(url: string): string {
  if (remoteKind(url) === 'https') return url;
  const p = parts(url);
  return p ? `https://${bracketed(p.host)}/${p.path}` : url;
}

/** `url` in the form of `kind`. */
export function convertRemote(url: string, kind: RemoteKind): string {
  return kind === 'ssh' ? toSsh(url) : toHttps(url);
}

/** The field's placeholder for `kind`. */
export function remotePlaceholder(kind: RemoteKind): string {
  return kind === 'ssh' ? 'git@forge.example:you/notes.git' : 'https://forge.example/you/notes.git';
}
