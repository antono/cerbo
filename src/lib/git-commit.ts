/**
 * The Commit dialog and the commit at exit (change `add-vault-git`, tasks 9.2
 * and 9.5; spec `vault-git` "Agent drafts the commit message", spec
 * `application-lifecycle` "Secure Application Exit").
 *
 * The dialog shows the subject Cerbo builds at once; the trailers are
 * committed but not shown (change `hide-commit-trailers`). Next to the
 * subject, the body: the vault's agent drafts it, and the person can edit it. If
 * no agent is available, or its draft does not come within 30 seconds, the
 * body stays empty and the person commits with or without one. A commit
 * never waits on the agent.
 *
 * Kept free of Tauri and Svelte: `invoke` is passed in, so vitest drives it.
 */

import { errorText } from './git-status';

export type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

/** What cerboid's `git_draft_request` answers. */
export interface DraftRequest {
  subject: string;
  /** `Cerbo-Format: 1`, `Cerbo-Trigger: user`, `Cerbo-Object: …`, … */
  trailers: string[];
  diffs: { uuid: string; title: string; diff: string }[];
  omitted: { uuid: string; title: string }[];
  /** The whole request as one prompt for the agent. */
  prompt: string;
  /**
   * The changes this request describes, as cerboid saw them: sent back with
   * the commit, so changes made meanwhile are not committed under it.
   */
  fingerprint: string;
}

/** How long the dialog waits for the agent's draft. */
export const DRAFT_TIMEOUT_MS = 30_000;

/** Where the body draft stands. */
export type DraftState =
  /** Asked; the person can type meanwhile. */
  | { status: 'drafting' }
  /** The agent's body is in the field. */
  | { status: 'drafted' }
  /** No agent is available: the body is the person's. */
  | { status: 'noAgent' }
  /** The draft did not come in time. */
  | { status: 'timedOut' }
  /** The agent could not draft (failed, refused, no text). */
  | { status: 'failed'; message: string };

/** The note under the body field for a draft state; null for none. */
export function draftNote(state: DraftState): string | null {
  switch (state.status) {
    case 'drafting':
      return 'The agent is drafting a description…';
    case 'drafted':
      return 'Drafted by the agent. Edit it as you like.';
    case 'noAgent':
      return 'No agent is available. Describe the change yourself, or commit without a description.';
    case 'timedOut':
      return 'The agent did not answer within 30 seconds. Commit without a description, or write one.';
    case 'failed':
      return `The agent could not draft a description (${state.message}). Commit without one, or write one.`;
  }
}

/** The subject and trailers of the commit, or null when nothing is to commit. */
export async function loadDraftRequest(invoke: Invoke, vaultId: string): Promise<DraftRequest | null> {
  return (await invoke<DraftRequest | null>('git_draft_request', { vaultId })) ?? null;
}

/**
 * Ask `agent` for the body, giving up after `timeoutMs`. Never rejects: the
 * answer is the body with `drafted`, or why there is none. The session on
 * the daemon side ends by itself at the same limit.
 */
export async function requestBody(
  invoke: Invoke,
  vaultId: string,
  agent: string | null,
  prompt: string,
  timeoutMs: number = DRAFT_TIMEOUT_MS,
): Promise<{ state: DraftState; body: string }> {
  if (!agent) return { state: { status: 'noAgent' }, body: '' };
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<{ state: DraftState; body: string }>((resolve) => {
    timer = setTimeout(() => resolve({ state: { status: 'timedOut' }, body: '' }), timeoutMs);
  });
  const draft = invoke<string>('git_draft_body', { vaultId, agent, prompt }).then(
    (body) => ({ state: { status: 'drafted' } as DraftState, body: cleanBody(body) }),
    (e) => ({ state: { status: 'failed', message: errorText(e) } as DraftState, body: '' }),
  );
  try {
    return await Promise.race([draft, timeout]);
  } finally {
    clearTimeout(timer);
  }
}

/**
 * A drafted body as the field shows it: no code fence around it, and no line
 * only Cerbo writes (`Cerbo-…`, `Co-authored-by:`; Cerbo strips them on
 * commit as well, spec `vault-git-commit-message` "Body").
 */
export function cleanBody(body: string): string {
  let text = body.trim();
  const fenced = /^```[^\n]*\n([\s\S]*?)\n```$/.exec(text);
  if (fenced) text = fenced[1].trim();
  return text
    .split('\n')
    .filter((line) => !/^\s*(Cerbo-|Co-authored-by:)/i.test(line))
    .join('\n')
    .trim();
}

/** The whole message as it will be committed: subject, body, trailers. */
export function messagePreview(request: Pick<DraftRequest, 'subject' | 'trailers'>, body: string): string {
  const parts = [request.subject];
  const kept = cleanBody(body);
  if (kept) parts.push(kept);
  parts.push(request.trailers.join('\n'));
  return parts.join('\n\n');
}

/** What the Commit button reports. */
export interface CommitAnswer {
  committed: boolean;
  commit?: string;
  subject?: string;
}

/**
 * Commit with the body the person kept. `expected` is the `fingerprint` of
 * the draft request the dialog showed: when the vault changed since, cerboid
 * commits nothing and rejects with code `conflict` ({@link isConflict}).
 */
export async function commitChanges(
  invoke: Invoke,
  vaultId: string,
  body: string,
  expected: string | null = null,
): Promise<CommitAnswer> {
  const kept = cleanBody(body);
  return invoke<CommitAnswer>('git_commit', { vaultId, body: kept || null, expected });
}

/** Whether a rejected commit was refused because the vault changed meanwhile. */
export function isConflict(e: unknown): boolean {
  return !!e && typeof e === 'object' && (e as { code?: unknown }).code === 'conflict';
}

/**
 * What the dialog says after a refused commit, comparing what it showed with
 * the draft request loaded again: the objects (and other changes) that are
 * new, changed again or no longer there.
 */
export function changedNote(before: DraftRequest, after: DraftRequest | null): string {
  if (!after) return 'The changes were committed or undone meanwhile: there is nothing to commit now.';
  const lines = (r: DraftRequest) => r.trailers.filter((t) => !/^Cerbo-(Format|Trigger):/i.test(t));
  const old = new Set(lines(before));
  const now = new Set(lines(after));
  const added = [...now].filter((t) => !old.has(t)).length;
  const gone = [...old].filter((t) => !now.has(t)).length;
  const parts: string[] = [];
  if (added) parts.push(`${added} new or different change${added === 1 ? '' : 's'}`);
  if (gone) parts.push(`${gone} no longer there`);
  const what = parts.length ? parts.join(', ') : 'pages changed again';
  return `The vault changed while this dialog was open (${what}). Nothing was committed. Look at the changes below, check the description, and commit again.`;
}

/** The outcome of the commit at exit. */
export type ExitCommitOutcome =
  | { ok: true; committed: boolean }
  /**
   * `uncertain`: no answer came in time, so the commit may still complete;
   * otherwise the changes are not committed.
   */
  | { ok: false; message: string; uncertain: boolean };

/**
 * Commit the open vault's uncommitted changes before the app exits
 * (`Cerbo-Trigger: exit`; the desktop layer gives it 10 seconds). Never
 * rejects: a failure is the message the "Quit anyway / Cancel" dialog shows.
 */
export async function exitCommit(invoke: Invoke, vaultId: string | null): Promise<ExitCommitOutcome> {
  if (!vaultId) return { ok: true, committed: false };
  try {
    const answer = await invoke<CommitAnswer>('git_exit_commit', { vaultId });
    return { ok: true, committed: !!answer?.committed };
  } catch (e) {
    const uncertain = !!e && typeof e === 'object' && (e as { code?: unknown }).code === 'commit_unknown';
    return { ok: false, message: errorText(e), uncertain };
  }
}
