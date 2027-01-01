/**
 * The Agent tab's feed as a pure function of a session's event list (design
 * D5): replaying a recorded log gives the same feed the live panel showed, so
 * the reducer is tested without an agent or a daemon.
 */

import type { AttachmentInfo } from './attachments';
import type { AgentChoice, ApprovalInfo, ApprovalOutcome, PageRef, SessionEvent, SessionEventBody, SessionState, UsageReport } from './types';
import type { DiffFile } from '../object-types';

export type FeedItem =
  | { kind: 'user'; key: number; text: string; context: PageRef[]; attachments: AttachmentInfo[] }
  | { kind: 'agent'; key: number; text: string }
  | { kind: 'thought'; key: number; text: string }
  | {
      kind: 'tool';
      key: number;
      id: string;
      title: string;
      toolKind: string;
      status: string;
      input?: string;
      output?: string;
    }
  | { kind: 'approval'; key: number; approval: ApprovalInfo; outcome: ApprovalOutcome | null }
  /**
   * An object the agent changed in a turn. `files`: each text file its writes
   * changed, from before the turn's first write to after its last, when every
   * write carried its texts (spec `object-types`); the row then opens a diff.
   */
  | { kind: 'page'; key: number; path: string; files?: DiffFile[] }
  | { kind: 'notice'; key: number; level: 'info' | 'error'; text: string; detail?: string };

export interface SessionView {
  items: FeedItem[];
  /** Approvals asked and not yet answered, in order. */
  pending: ApprovalInfo[];
  /** The newest `seq` seen; 0 for no events. */
  lastSeq: number;
  /** The session's last announced state, or null before any. */
  state: SessionState | null;
  /** A turn is running (`working`). */
  working: boolean;
  /** The model and effort choices of the last `options` event, or null before any. */
  choices: AgentChoice[] | null;
  /** The last `usage` report, or null before any. */
  usage: UsageReport | null;
}

/** Tool status as the row shows it. */
export type ToolStatusKind = 'running' | 'done' | 'failed';

/**
 * A tool call's status after an update. A finished call stays finished: an
 * agent may report it running again afterwards (Claude does for "Compact
 * conversation"), which would spin its group forever.
 */
export function keptStatus(old: string, next: string): string {
  return toolStatusKind(old) !== 'running' && toolStatusKind(next) === 'running' ? old : next;
}

export function toolStatusKind(status: string): ToolStatusKind {
  switch (status) {
    case 'completed':
    case 'done':
      return 'done';
    case 'failed':
    case 'error':
    case 'cancelled':
      return 'failed';
    default:
      return 'running';
  }
}

const STOP_NOTICES: Record<string, string> = {
  cancelled: 'Stopped',
  max_tokens: 'The agent stopped: it reached its length limit',
  max_turn_requests: 'The agent stopped: it reached its request limit',
  refusal: 'The agent declined to continue',
};

/** Build the feed from the events of one session, ordered by `seq`. */
export function buildSessionView(events: readonly SessionEvent[]): SessionView {
  const items: FeedItem[] = [];
  const pending = new Map<number, ApprovalInfo>();
  let state: SessionState | null = null;
  let lastSeq = 0;
  let choices: AgentChoice[] | null = null;
  let usage: UsageReport | null = null;
  // Streaming text joins the item before it; anything else starts a new one.
  let mergeable: 'agent' | 'thought' | null = null;

  const push = (item: FeedItem) => {
    items.push(item);
    mergeable = null;
  };
  /** The agent behind every unanswered approval is gone: close the cards. */
  const cancelPending = () => {
    pending.clear();
    items.forEach((it, i) => {
      if (it.kind === 'approval' && it.outcome === null) items[i] = { ...it, outcome: 'cancelled' };
    });
  };
  const toolIndex = (id: string) => items.findIndex((i) => i.kind === 'tool' && i.id === id);

  for (const { seq, body } of events) {
    lastSeq = Math.max(lastSeq, seq);
    switch (body.type) {
      case 'user_message':
        push({ kind: 'user', key: seq, text: body.text, context: body.context ?? [], attachments: body.attachments ?? [] });
        break;
      case 'agent_text':
      case 'agent_thought': {
        const kind = body.type === 'agent_text' ? 'agent' : 'thought';
        const last = items[items.length - 1];
        if (mergeable === kind && last && last.kind === kind) {
          items[items.length - 1] = { ...last, text: last.text + body.text };
        } else {
          items.push({ kind, key: seq, text: body.text });
          mergeable = kind;
        }
        break;
      }
      case 'tool_call': {
        const i = toolIndex(body.id);
        const old = i >= 0 ? items[i] : null;
        const row: FeedItem = {
          kind: 'tool',
          key: old ? old.key : seq,
          id: body.id,
          title: body.title,
          toolKind: body.kind,
          status: old && old.kind === 'tool' ? keptStatus(old.status, body.status) : body.status,
          input: body.input_summary,
          output: old && old.kind === 'tool' ? old.output : undefined,
        };
        if (i >= 0) items[i] = row;
        else push(row);
        break;
      }
      case 'tool_update': {
        const i = toolIndex(body.id);
        const row = i >= 0 ? items[i] : null;
        if (row && row.kind === 'tool') {
          items[i] = {
            ...row,
            status: keptStatus(row.status, body.status),
            title: body.title ?? row.title,
            input: body.input_summary ?? row.input,
            output: body.output_summary ?? row.output,
          };
        }
        break;
      }
      case 'approval_requested':
        pending.set(body.approval.id, body.approval);
        push({ kind: 'approval', key: seq, approval: body.approval, outcome: null });
        break;
      case 'approval_resolved': {
        pending.delete(body.approval_id);
        const i = items.findIndex((it) => it.kind === 'approval' && it.approval.id === body.approval_id);
        const card = i >= 0 ? items[i] : null;
        if (card && card.kind === 'approval') items[i] = { ...card, outcome: body.outcome };
        break;
      }
      case 'page_changed': {
        // One link per page and turn: an agent that edits a page twice shows
        // one row, whose diff runs from the first write's `before` to the
        // last write's `after`.
        let seen = -1;
        for (let i = items.length - 1; i >= 0 && items[i].kind !== 'user'; i--) {
          const it = items[i];
          if (it.kind === 'page' && it.path === body.path) seen = i;
        }
        const files = changedFiles(body);
        if (seen < 0) {
          push(files ? { kind: 'page', key: seq, path: body.path, files } : { kind: 'page', key: seq, path: body.path });
        } else {
          const row = items[seen];
          if (row.kind === 'page') {
            // A write without texts (a rename, a too-large text) leaves the
            // diff it cannot complete out.
            items[seen] =
              files && row.files
                ? { ...row, files: mergeFiles(row.files, files) }
                : { kind: 'page', key: row.key, path: row.path };
          }
        }
        break;
      }
      case 'turn_ended': {
        mergeable = null;
        const text = STOP_NOTICES[body.stop_reason];
        if (text) push({ kind: 'notice', key: seq, level: 'info', text });
        break;
      }
      case 'state':
        state = body.state;
        mergeable = null;
        if (body.state === 'ended' || body.state === 'failed') cancelPending();
        if (body.state === 'failed') {
          push({
            kind: 'notice',
            key: seq,
            level: 'error',
            text: body.reason ? `The agent stopped: ${body.reason}` : 'The agent stopped unexpectedly',
            detail: body.stderr_tail,
          });
        } else if (body.state === 'ended') {
          push({
            kind: 'notice',
            key: seq,
            level: 'info',
            text: body.reason ? `Session ended: ${body.reason}` : 'Session ended',
          });
        }
        break;
      case 'resumed':
        // A resumed session starts without the approvals the old process held.
        cancelPending();
        push({
          kind: 'notice',
          key: seq,
          level: 'info',
          text: body.how === 'load' ? 'Session resumed' : 'Session resumed from its transcript',
        });
        break;
      case 'error':
        push({ kind: 'notice', key: seq, level: 'error', text: body.message });
        break;
      case 'options':
        choices = body.choices;
        break;
      case 'usage': {
        const { type: _type, ...report } = body;
        usage = report;
        break;
      }
      // An event type from a newer daemon is skipped, not fatal.
    }
  }

  return { items, pending: [...pending.values()], lastSeq, state, working: state === 'working', choices, usage };
}

/**
 * Add `incoming` to `existing`: drops events already held and keeps `seq`
 * order. Live events and a replay may overlap, so the store merges instead of
 * appending. `gap` says an event is missing inside the result, so the caller
 * should fetch the events after the last contiguous one.
 */
export function mergeEvents(
  existing: readonly SessionEvent[],
  incoming: readonly SessionEvent[],
): { events: SessionEvent[]; gap: boolean } {
  const known = new Set(existing.map((e) => e.seq));
  const fresh = incoming.filter((e, i) => !known.has(e.seq) && incoming.findIndex((o) => o.seq === e.seq) === i);
  if (fresh.length === 0) return { events: existing as SessionEvent[], gap: false };
  const events = [...existing, ...fresh].sort((a, b) => a.seq - b.seq);
  let gap = false;
  for (let i = 1; i < events.length; i++) {
    if (events[i].seq !== events[i - 1].seq + 1) gap = true;
  }
  return { events, gap };
}

/** How many feed items render at most; older ones sit behind "Show earlier". */
export const FEED_WINDOW = 150;

/** The newest `limit` items, and how many older ones are held back. */
export function windowItems<T>(items: readonly T[], limit: number): { shown: T[]; hidden: number } {
  if (items.length <= limit) return { shown: items.slice(), hidden: 0 };
  return { shown: items.slice(items.length - limit), hidden: items.length - limit };
}

/** Longest text a message shows before "Show more"; bigger chunks would stall layout. */
export const TEXT_LIMIT = 4000;

/** `text` cut to `limit` characters (at a code point), and whether it was cut. */
export function clipText(text: string, limit = TEXT_LIMIT): { text: string; clipped: boolean } {
  if (text.length <= limit) return { text, clipped: false };
  let end = limit;
  const c = text.charCodeAt(end - 1);
  if (c >= 0xd800 && c <= 0xdbff) end--; // do not split a surrogate pair
  return { text: text.slice(0, end), clipped: true };
}

export type DiffLineKind = 'add' | 'remove' | 'hunk' | 'context';

type PageChanged = Extract<SessionEventBody, { type: 'page_changed' }>;

/**
 * The files a `page_changed` event carries texts of: its `files`, or, in a
 * feed written before them, `before` / `after` as `page.md`. None: the write
 * carried no texts.
 */
export function changedFiles(body: PageChanged): DiffFile[] | null {
  if (body.files && body.files.length > 0) return body.files.map((f) => ({ path: f.path, before: f.before, after: f.after }));
  if (body.before !== undefined && body.after !== undefined) return [{ path: 'page.md', before: body.before, after: body.after }];
  return null;
}

/**
 * Two writes' files as one change: each file keeps its first `before` and
 * takes its last `after`; a file only the later write touched joins with its
 * own texts. Files the change leaves as they were drop out.
 */
export function mergeFiles(earlier: DiffFile[], later: DiffFile[]): DiffFile[] {
  const out = earlier.map((f) => ({ ...f }));
  for (const f of later) {
    const known = out.find((o) => o.path === f.path);
    if (known) known.after = f.after;
    else out.push({ ...f });
  }
  return out.filter((f) => f.before !== f.after);
}

/** The lines of a unified diff with their kind, for colouring. */
export function diffLines(diff: string): { kind: DiffLineKind; text: string }[] {
  return diff
    .replace(/\n$/, '')
    .split('\n')
    .map((text) => {
      let kind: DiffLineKind = 'context';
      if (text.startsWith('@@')) kind = 'hunk';
      else if (text.startsWith('+') && !text.startsWith('+++')) kind = 'add';
      else if (text.startsWith('-') && !text.startsWith('---')) kind = 'remove';
      return { kind, text };
    });
}

/** Keys of a tool's JSON input that best say what the call is about, in order. */
const PREVIEW_KEYS = ['command', 'cmd', 'file_path', 'path', 'filePath', 'page', 'url', 'query', 'pattern', 'title', 'description'];

/** The input of a tool call as JSON, or null when it is plain text. */
function parseJson(text: string): unknown {
  const t = text.trim();
  if (!(t.startsWith('{') || t.startsWith('['))) return null;
  try {
    return JSON.parse(t);
  } catch {
    return null;
  }
}

/** Keys of a tool's JSON input that name a vault object by its UUID (cerbo's MCP tools). */
const ID_KEYS = ['page', 'view', 'object', 'from', 'to'];

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** The title of the vault object with this UUID, when the vault has one. */
export type TitleOf = (uuid: string) => string | undefined;

/**
 * One line that says what a tool call works on, for its collapsed row. It is
 * for people: the objects a call names by UUID show by their titles (`from` →
 * `to` for a link), and a bare UUID is the last resort. The expanded row keeps
 * the input as it is, UUIDs and all.
 */
export function toolPreview(input: string | undefined, titleOf: TitleOf = () => undefined): string {
  if (!input) return '';
  const value = parseJson(input);
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    const obj = value as Record<string, unknown>;
    const titles = ID_KEYS.map((k) => obj[k])
      .filter((v): v is string => typeof v === 'string' && v !== '')
      .map((v) => titleOf(v.trim()))
      .filter((t): t is string => !!t);
    if (titles.length > 0) return titles.map(firstLine).join(' → ');
    const strings = (keys: string[]) =>
      keys.map((k) => obj[k]).filter((v): v is string => typeof v === 'string' && v.trim() !== '');
    const candidates = [...strings(PREVIEW_KEYS), ...strings(Object.keys(obj))];
    const first = candidates.find((v) => !UUID_RE.test(v.trim())) ?? candidates[0];
    if (first !== undefined) return firstLine(first);
  }
  const line = firstLine(input);
  return (UUID_RE.test(line) && titleOf(line)) || line;
}

/**
 * The name a tool row shows: an MCP tool's `mcp__<server>__<tool>` becomes
 * its tool name in words (`mcp__cerbo__read_page` → `Read page`); any other
 * title is the agent's own and stays. The expanded row shows the raw name.
 */
export function toolLabel(title: string): string {
  const m = /^mcp__.+__(.+)$/.exec(title.trim());
  if (!m) return title;
  const words = m[1].replace(/[_-]+/g, ' ').trim();
  return words ? words[0].toUpperCase() + words.slice(1) : title;
}

function firstLine(text: string): string {
  return text.trim().split('\n', 1)[0] ?? '';
}

/** A tool's input or output as shown expanded: JSON indented, text as it is. */
export function prettyToolText(text: string): string {
  const value = parseJson(text);
  return value === null ? text : JSON.stringify(value, null, 2);
}

/** A tool call of the feed. */
export type ToolItem = Extract<FeedItem, { kind: 'tool' }>;

/** A thought of the feed. */
export type ThoughtItem = Extract<FeedItem, { kind: 'thought' }>;

/** An object the agent changed, as the feed holds it. */
export type ChangeItem = Extract<FeedItem, { kind: 'page' }>;

/** What a group holds: the agent's calls, its thoughts and the objects it changed. */
export type StepItem = ToolItem | ThoughtItem | ChangeItem;

/**
 * Tool calls, thoughts and changed objects that follow each other, drawn as
 * one line (changes `group-tool-calls`, `thinking-in-tool-group`,
 * `changes-in-tool-group`).
 */
export interface ToolGroupEntry {
  kind: 'tools';
  /** The first step's key: the group keeps it, and its open state, as steps join. */
  key: number;
  steps: StepItem[];
}

/** What the feed draws: an item, or a run of steps. */
export type FeedEntry = Exclude<FeedItem, StepItem> | ToolGroupEntry;

/**
 * The feed with every run of consecutive tool calls, thoughts and changed
 * objects folded into one group. Any other item (a message, an approval, a notice) ends a run.
 */
export function groupFeed(items: readonly FeedItem[]): FeedEntry[] {
  const out: FeedEntry[] = [];
  for (const item of items) {
    if (item.kind !== 'tool' && item.kind !== 'thought' && item.kind !== 'page') {
      out.push(item);
      continue;
    }
    const last = out[out.length - 1];
    if (last && last.kind === 'tools') last.steps.push(item);
    else out.push({ kind: 'tools', key: item.key, steps: [item] });
  }
  return out;
}

/** The first line of a thought, without markdown's bold marks, for its row. */
export function thoughtPreview(text: string): string {
  return firstLine(text).replaceAll('**', '');
}

/** What a group's line says. */
export interface ToolGroupSummary {
  running: boolean;
  /** Tool calls in the group; its thoughts are not counted. */
  calls: number;
  failed: number;
  /** Objects the agent changed, counted apart from the calls. */
  changed: number;
  /** "Read page · 3 calls" while one runs, "7 tool calls · 1 failed · 2 changed" after. */
  text: string;
}

/** `thinking`: the group's newest step is a thought the agent is still in. */
export function toolGroupSummary(steps: readonly StepItem[], thinking = false): ToolGroupSummary {
  const tools = steps.filter((s) => s.kind === 'tool');
  const calls = tools.length;
  const changed = steps.filter((s) => s.kind === 'page').length;
  const states = tools.map((t) => toolStatusKind(t.status));
  const failed = states.filter((s) => s === 'failed').length;
  const runningAt = states.lastIndexOf('running');
  if (runningAt >= 0) {
    const label = toolLabel(tools[runningAt].title);
    return { running: true, calls, failed, changed, text: calls === 1 ? label : `${label} · ${calls} calls` };
  }
  if (calls === 0 && (thinking || changed === 0)) return { running: thinking, calls, failed, changed, text: 'Thinking' };
  if (thinking) return { running: true, calls, failed, changed, text: `Thinking · ${calls === 1 ? '1 call' : `${calls} calls`}` };
  if (calls === 0) return { running: false, calls, failed, changed, text: changed === 1 ? '1 object changed' : `${changed} objects changed` };
  const parts = [calls === 1 ? '1 tool call' : `${calls} tool calls`];
  if (failed > 0) parts.push(`${failed} failed`);
  if (changed > 0) parts.push(`${changed} changed`);
  return { running: false, calls, failed, changed, text: parts.join(' · ') };
}
