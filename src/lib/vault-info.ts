/**
 * The About dialog, the Vault info dialog and the History panel: the shapes
 * the desktop commands answer (`app_about`, `vault_info`, `git_log`,
 * `git_show`) and the pure helpers that turn them into text.
 *
 * Free of Tauri and Svelte, so they run under vitest.
 */

// ── About ────────────────────────────────────────────────────────────────

export interface DaemonStatus {
  state: 'connecting' | 'connected' | 'unavailable';
  message?: string;
  daemon_version?: string;
}

/** What `app_about` answers. */
export interface AboutInfo {
  name: string;
  version: string;
  gitRev: string | null;
  gitDate: string | null;
  profile: 'debug' | 'release';
  os: string;
  arch: string;
  tauriVersion: string;
  webviewVersion: string | null;
  protocol: number;
  daemon: DaemonStatus;
  configDir: string;
  cacheDir: string;
  /** Cerbo's vault storage (spec `vault-storage`); null when it cannot be resolved. */
  storageDir: string | null;
  license: string;
}

/** "0.1.0 (1ef7acb)", "0.1.0 (1ef7acb-dirty, debug)". */
export function versionLine(info: Pick<AboutInfo, 'version' | 'gitRev' | 'profile'>): string {
  const extra = [info.gitRev, info.profile === 'debug' ? 'debug' : null].filter(Boolean);
  return extra.length > 0 ? `${info.version} (${extra.join(', ')})` : info.version;
}

/** The daemon line: "connected, 0.1.0", "connecting…", "unavailable: why". */
export function daemonText(d: DaemonStatus): string {
  if (d.state === 'connected') return d.daemon_version ? `connected, ${d.daemon_version}` : 'connected';
  if (d.state === 'connecting') return 'connecting…';
  return d.message ? `unavailable: ${d.message}` : 'unavailable';
}

/** The rows of the About dialog, label and value; also what Copy puts on the clipboard. */
export function aboutRows(info: AboutInfo): [string, string][] {
  const rows: [string, string][] = [
    ['Version', info.version],
    ['Commit', info.gitRev ?? 'unknown'],
  ];
  if (info.gitDate) rows.push(['Commit date', shortDate(info.gitDate)]);
  rows.push(
    ['Build', info.profile],
    ['Platform', `${info.os} ${info.arch}`],
    ['Tauri', info.tauriVersion],
    ['WebView', info.webviewVersion ?? 'unknown'],
    ['Daemon', daemonText(info.daemon)],
    ['Protocol', String(info.protocol)],
    ['Config', info.configDir],
    ['Cache', info.cacheDir],
    ['Vault storage', info.storageDir ?? 'unknown'],
    ['License', info.license],
  );
  return rows;
}

/** Plain text for a bug report. */
export function aboutText(info: AboutInfo): string {
  return [`${info.name} ${versionLine(info)}`, ...aboutRows(info).map(([k, v]) => `${k}: ${v}`)].join('\n');
}

// ── Vault info ───────────────────────────────────────────────────────────

export interface CommitBrief {
  commit: string;
  subject: string;
  author: string;
  date: string;
}

/** What `vault_info` answers. */
export interface VaultStats {
  path: string;
  disk: { total: number; objects: number; trash: number; git: number; files: number };
  objects: { byType: Record<string, number>; total: number; trashed: number; notDownloaded: number };
  git: {
    branch: string | null;
    remotes: { name: string; url: string }[];
    commitCount: number;
    firstCommit: CommitBrief | null;
    lastCommit: CommitBrief | null;
    gitDir: string;
    submodule: boolean;
  } | null;
}

/** Object types in the order shown, with their plural names. */
const TYPE_LABELS: [string, string][] = [
  ['Product', 'Pages'],
  ['Source', 'Imported sources'],
  ['Attachment', 'Attachments'],
  ['View', 'Views'],
  ['Ontology', 'Ontologies'],
];

/** The object counts as rows, known types first, unknown types after by name; empty types left out. */
export function typeRows(byType: Record<string, number>): [string, number][] {
  const known = new Map(TYPE_LABELS);
  const rows: [string, number][] = TYPE_LABELS.filter(([t]) => byType[t]).map(([t, label]) => [label, byType[t]]);
  for (const t of Object.keys(byType).sort()) {
    if (!known.has(t) && byType[t]) rows.push([t, byType[t]]);
  }
  return rows;
}

/** "0 B", "137 B", "1.3 KB", "137 MB" (1024-based, like file managers). */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = -1;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}

/** "137 commits", "1 commit". */
export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** The date of an RFC 3339 time as `2026-12-07`, or the text itself when it is not one. */
export function shortDate(iso: string): string {
  const m = /^(\d{4}-\d{2}-\d{2})/.exec(iso);
  return m ? m[1] : iso;
}

// ── History ──────────────────────────────────────────────────────────────

/** One entry of `git_log` for an object. */
export interface LogEntry {
  commit: string;
  author: string;
  email: string;
  time: number;
  date: string;
  subject: string;
  body?: string;
  trailers: {
    trigger?: string;
    objects: { uuid: string; title: string; changes: string[]; previous_title?: string; agents?: string[] }[];
    co_authors?: string[];
  };
  /** That object's changes in this commit (`edited`, `renamed`, …). */
  changes?: string[];
}

/** What `git_show` answers, as far as the History panel reads it. */
export interface CommitShow {
  commit: string;
  pages: { uuid: string; title: string; diff: string }[];
}

const AGENT_DOMAIN = '@agents.cerbo.invalid';

/** Agents that changed `uuid` in this commit: from its object trailer, else its co-authors. */
export function entryAgents(entry: LogEntry, uuid: string): string[] {
  const own = entry.trailers.objects.find((o) => o.uuid.toLowerCase() === uuid.toLowerCase());
  if (own?.agents?.length) return own.agents;
  return (entry.trailers.co_authors ?? [])
    .filter((c) => c.includes(AGENT_DOMAIN))
    .map((c) => /<([^@>]+)@/.exec(c)?.[1] ?? c);
}

/** Who made the commit, in words: "Anna", "Anna with agent claude". */
export function entryWho(entry: LogEntry, uuid: string): string {
  const agents = entryAgents(entry, uuid);
  const author = entry.email.endsWith(AGENT_DOMAIN) ? `agent ${entry.author}` : entry.author;
  return agents.length > 0 && !entry.email.endsWith(AGENT_DOMAIN) ? `${author} with ${agents.map((a) => `agent ${a}`).join(', ')}` : author;
}

/** The title change in this commit, `Old → New`, or null. */
export function entryRename(entry: LogEntry, uuid: string): string | null {
  const own = entry.trailers.objects.find((o) => o.uuid.toLowerCase() === uuid.toLowerCase());
  return own?.previous_title ? `${own.previous_title} → ${own.title}` : null;
}

/** When, relative to `now` (ms): "just now", "5 min ago", "3 h ago", "yesterday", "4 days ago", else the date. */
export function whenText(time: number, now: number): string {
  const seconds = Math.max(0, Math.round(now / 1000 - time));
  if (seconds < 60) return 'just now';
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  const days = Math.floor(hours / 24);
  if (days === 1) return 'yesterday';
  if (days < 7) return `${days} days ago`;
  return new Date(time * 1000).toISOString().slice(0, 10);
}

export type DiffLineKind = 'add' | 'del' | 'hunk' | 'ctx';

/** The lines of a unified diff (no file headers), each with its kind. */
export function diffLines(diff: string): { kind: DiffLineKind; text: string }[] {
  const lines = diff.replace(/\n$/, '').split('\n');
  return lines
    .filter((l) => !l.startsWith('\\ No newline'))
    .map((text) => ({
      kind: text.startsWith('@@') ? 'hunk' : text.startsWith('+') ? 'add' : text.startsWith('-') ? 'del' : 'ctx',
      text,
    }));
}

/** Lines added and removed in a diff: `{ added: 3, removed: 1 }`. */
export function diffStat(diff: string): { added: number; removed: number } {
  let added = 0;
  let removed = 0;
  for (const l of diffLines(diff)) {
    if (l.kind === 'add') added++;
    else if (l.kind === 'del') removed++;
  }
  return { added, removed };
}
