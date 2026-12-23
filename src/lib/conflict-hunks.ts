/**
 * The disputed places of a text conflict (change `sync-conflict-review`,
 * design D1 and D2; spec `vault-git` "Conflicts stop sync"). The page as git
 * merged it holds a `<<<<<<<` / `=======` / `>>>>>>>` block wherever both
 * sides changed the same lines; here it is cut into runs of merged text and
 * those places, each decided on its own, and put together again as the
 * resolved page.
 */
import type { Conflict } from './git-sync';

/** What a person decided for one place: the remote's text, this machine's, or both. */
export type Choice = 'remote' | 'local' | 'both';

export type Segment =
  | { type: 'same'; text: string }
  | { type: 'conflict'; local: string; remote: string };

/** How many lines of merged text stay around a place. */
export const CONTEXT_LINES = 3;

/** The text cut into lines, each with its line break. */
function lines(text: string): string[] {
  return text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
}

const START = /^<{7}( |\r?$)/;
const BASE = /^\|{7}( |\r?$)/;
const MIDDLE = /^={7}\r?$/;
const END = /^>{7}( |\r?$)/;

/**
 * `merged` as runs of merged text and disputed places. Only a full block
 * (start, separator, end) is a place: a lone marker-like line, such as the
 * `=======` under a setext heading, stays text. A `|||||||` base part
 * (diff3 style) is left out.
 */
export function parseMerged(merged: string): Segment[] {
  const all = lines(merged);
  const out: Segment[] = [];
  let same = '';
  for (let i = 0; i < all.length; i++) {
    const line = all[i].replace(/\n$/, '');
    if (START.test(line)) {
      let local = '';
      let remote = '';
      let part: 'local' | 'base' | 'remote' = 'local';
      let end = -1;
      for (let j = i + 1; j < all.length; j++) {
        const l = all[j].replace(/\n$/, '');
        if (START.test(l)) break;
        if (part === 'local' && BASE.test(l)) part = 'base';
        else if (part !== 'remote' && MIDDLE.test(l)) part = 'remote';
        else if (part === 'remote' && END.test(l)) {
          end = j;
          break;
        } else if (part === 'local') local += all[j];
        else if (part === 'remote') remote += all[j];
      }
      if (end >= 0) {
        if (same) out.push({ type: 'same', text: same });
        same = '';
        out.push({ type: 'conflict', local, remote });
        i = end;
        continue;
      }
    }
    same += all[i];
  }
  if (same) out.push({ type: 'same', text: same });
  return out;
}

/** The segments of a text conflict; without marker blocks the whole page is one place. */
export function segmentsOf(conflict: Pick<Conflict, 'merged' | 'local' | 'remote'>): Segment[] {
  if (typeof conflict.merged === 'string') {
    const parsed = parseMerged(conflict.merged);
    if (parsed.some((s) => s.type === 'conflict')) return parsed;
  }
  return [{ type: 'conflict', local: conflict.local ?? '', remote: conflict.remote ?? '' }];
}

/** Whether a conflict is reviewed place by place: a text conflict with both texts. */
export function canReview(conflict: Conflict): boolean {
  return conflict.kind === 'text' && typeof conflict.local === 'string' && typeof conflict.remote === 'string';
}

/** How many disputed places the segments hold. */
export function placeCount(segments: readonly Segment[]): number {
  return segments.filter((s) => s.type === 'conflict').length;
}

/** The text a choice gives for one place. Both: this machine's lines, then the remote's. */
export function chosenText(place: { local: string; remote: string }, choice: Choice): string {
  if (choice === 'remote') return place.remote;
  if (choice === 'local') return place.local;
  const local = place.local && !place.local.endsWith('\n') && place.remote ? `${place.local}\n` : place.local;
  return local + place.remote;
}

/**
 * The resolved page: merged text as it is, each place replaced by its choice.
 * `choices` holds one entry per place, in order; null while any is undecided.
 */
export function resolvedText(segments: readonly Segment[], choices: readonly (Choice | null | undefined)[]): string | null {
  let text = '';
  let place = 0;
  for (const segment of segments) {
    if (segment.type === 'same') {
      text += segment.text;
      continue;
    }
    const choice = choices[place++];
    if (!choice) return null;
    text += chosenText(segment, choice);
  }
  return text;
}

/** A run of merged text as shown: its first and last lines, and how many lines between are hidden. */
export interface Context {
  head: string;
  hidden: number;
  tail: string;
}

/**
 * Merged text cut to the lines next to a place: the last `keep` lines before
 * the next place and the first `keep` after the one before; none at the
 * start or end of the page where no place is next to them.
 */
export function context(text: string, placeBefore: boolean, placeAfter: boolean, keep = CONTEXT_LINES): Context {
  const all = lines(text);
  const headCount = placeBefore ? keep : 0;
  const tailCount = placeAfter ? keep : 0;
  if (all.length <= headCount + tailCount + 1) return { head: text, hidden: 0, tail: '' };
  return {
    head: all.slice(0, headCount).join(''),
    hidden: all.length - headCount - tailCount,
    tail: tailCount ? all.slice(all.length - tailCount).join('') : '',
  };
}
