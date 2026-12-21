/**
 * Text mode of the search box (spec `object-search`, change
 * `page-search-text-mode-and-history` design D3): a hybrid search of the
 * pages' text, run a short pause after typing, where only the newest query's
 * answer ever reaches the list.
 */
import { invoke } from '@tauri-apps/api/core';
import { isSuperseded } from './similar-notes';
import { foldText } from './search-results';

/** Mirrors `HybridHit` in `core/src/semantic/hybrid.rs`. */
export interface TextHit {
  uuid: string;
  title: string;
  score: number;
  matched: string[];
  /** The heading path of the best section by meaning. */
  section?: string;
  /** About a line around the word match, for pages found by words. */
  snippet?: string;
}

/** Mirrors `HybridResults`. */
export interface TextResults {
  hits: TextHit[];
  /** Set when only words were searched, saying why. */
  note?: string;
}

/** At most this many text hits are listed. */
export const TEXT_LIMIT = 20;
/** The pause after the last key before a search runs, in milliseconds. */
export const TEXT_DEBOUNCE_MS = 150;

export type TextSearchState =
  | { status: 'idle' }
  | { status: 'busy'; results: TextResults | null }
  | { status: 'done'; results: TextResults }
  | { status: 'failed'; message: string; results: TextResults | null };

export type RunSearch = (query: string, limit: number) => Promise<TextResults>;

/** The backend call: `search_text_hybrid`. */
export const runTextSearch: RunSearch = (query, limit) => invoke<TextResults>('search_text_hybrid', { query, limit });

/**
 * Debounces queries and keeps only the newest answer. `onChange` gets every
 * new state; the hits of the last answer stay while the next search runs.
 */
export class TextSearch {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private latest = 0;
  private last: TextResults | null = null;

  constructor(
    private readonly onChange: (state: TextSearchState) => void,
    private readonly run: RunSearch = runTextSearch,
    private readonly delay = TEXT_DEBOUNCE_MS,
  ) {}

  /** Search `query` after the pause; an empty query clears the list. */
  set(query: string): void {
    if (this.timer) clearTimeout(this.timer);
    const id = ++this.latest;
    const text = query.trim();
    if (!text) {
      this.last = null;
      this.onChange({ status: 'idle' });
      return;
    }
    this.onChange({ status: 'busy', results: this.last });
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.search(id, text);
    }, this.delay);
  }

  private async search(id: number, text: string): Promise<void> {
    try {
      const results = await this.run(text, TEXT_LIMIT);
      if (id !== this.latest) return;
      this.last = results;
      this.onChange({ status: 'done', results });
    } catch (e) {
      if (id !== this.latest || isSuperseded(e)) return;
      const message = typeof e === 'object' && e !== null && 'message' in e ? String(e.message) : String(e);
      this.onChange({ status: 'failed', message, results: this.last });
    }
  }

  /** Stop: no answer reaches `onChange` any more. */
  dispose(): void {
    if (this.timer) clearTimeout(this.timer);
    this.latest += 1;
  }
}

/** A piece of a snippet, `strong` where it holds one of the query's words. */
export interface Segment {
  text: string;
  strong: boolean;
}

/**
 * `text` cut into pieces where the query's words (two letters or more)
 * occur, compared as the search box compares titles (case, `ё`/`е`).
 */
export function highlightSegments(text: string, query: string): Segment[] {
  const words = foldText(query)
    .split(/[\s\p{P}\p{S}]+/u)
    .filter((w) => w.length >= 2);
  if (!words.length || !text) return text ? [{ text, strong: false }] : [];
  const folded = foldText(text);
  const marks = new Array<boolean>(text.length).fill(false);
  for (const word of words) {
    for (let at = folded.indexOf(word); at !== -1; at = folded.indexOf(word, at + 1)) {
      marks.fill(true, at, at + word.length);
    }
  }
  const segments: Segment[] = [];
  for (let i = 0; i < text.length; ) {
    let j = i;
    while (j < text.length && marks[j] === marks[i]) j++;
    segments.push({ text: text.slice(i, j), strong: marks[i] });
    i = j;
  }
  return segments;
}
