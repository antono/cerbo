/**
 * The pickers of the Write mode on CodeMirror (design D8): link (`[`, `[[`,
 * `](cerbo://`), emoji (`:name`) and mention (`[Text]{prefix`).
 *
 * This file holds the trigger detection for the CodeMirror document and the
 * extension that feeds it; the dropdown itself is `EditorPickers.svelte`.
 * `@codemirror/autocomplete` is not used: the pickers keep their search field,
 * filter rules, test ids and phone layout.
 */
import { Prec, type Extension, type Text } from '@codemirror/state';
import { EditorView, ViewPlugin, keymap, type ViewUpdate } from '@codemirror/view';
import {
  detectTriggerIn,
  inFencedLines,
  inInlineCode,
  isFenceLine,
  type FenceMemo,
  type LinkTrigger,
  type TriggerSource,
} from './link-picker.js';

// ── Triggers ─────────────────────────────────────────────────────────────────

export interface NamedTrigger {
  kind: 'emoji' | 'mention';
  /** Offset where the replacement starts (the `:` of an emoji, the first character after `{`). */
  start: number;
  /** Text typed after the trigger, up to the caret. */
  query: string;
}

export type PickerTrigger = LinkTrigger | NamedTrigger;

/** `:smi` after a space, a line start or punctuation; `10:30` and `https:` do not count. */
const EMOJI = /(^|[^\w:]):([\w+-]{2,})$/;
/** `[Berlin]{sch`: a mention label, then the prefix being typed. */
const MENTION = /\[[^[\]\n]+\]\{([A-Za-z_][\w.-]*)?$/;

/** The picker that wants to open at `caret`, or null. Reads one line of the document. */
export function detectPicker(source: TriggerSource, caret: number, memo?: FenceMemo): PickerTrigger | null {
  const link = detectTriggerIn(source, caret, { fenceMemo: memo });
  if (link) return link;

  const { start: lineStart, before: line } = source.lineAt(caret);
  const emoji = EMOJI.exec(line);
  const mention = emoji ? null : MENTION.exec(line);
  if (!emoji && !mention) return null;

  const at = emoji ? emoji.index + emoji[1].length : mention!.index;
  if (inInlineCode(line, at) || isFenceLine(line)) return null;
  if (memo?.last && memo.last.lineStart !== lineStart) memo.last = null;
  let inFence = memo?.last?.inFence;
  if (inFence === undefined) {
    inFence = source.inFence(lineStart);
    if (memo) memo.last = { lineStart, inFence };
  }
  if (inFence) return null;

  if (emoji) return { kind: 'emoji', start: lineStart + at, query: emoji[2] };
  const query = mention![1] ?? '';
  return { kind: 'mention', start: lineStart + line.length - query.length, query };
}

/** A CodeMirror document as the detector's source: one line is read, the text is never joined. */
export function docSource(doc: Text): TriggerSource {
  return {
    lineAt(caret) {
      const line = doc.lineAt(caret);
      const split = caret - line.from;
      return { start: line.from, before: line.text.slice(0, split), after: line.text.slice(split) };
    },
    inFence(lineStart) {
      const number = doc.lineAt(lineStart).number;
      return inFencedLines(doc.iterLines(1, number));
    },
  };
}

// ── Emoji and mention candidates ─────────────────────────────────────────────

export interface EmojiCandidate {
  name: string;
  emoji: string;
}

export const EMOJI_RESULT_LIMIT = 40;

/** Names that start with `query` first, then those that contain it. */
export function searchEmoji(
  defs: Record<string, string>,
  query: string,
  limit = EMOJI_RESULT_LIMIT
): EmojiCandidate[] {
  const q = query.toLowerCase();
  if (!q) return [];
  const starts: EmojiCandidate[] = [];
  const contains: EmojiCandidate[] = [];
  for (const name of Object.keys(defs)) {
    const at = name.indexOf(q);
    if (at === 0) starts.push({ name, emoji: defs[name] });
    else if (at > 0) contains.push({ name, emoji: defs[name] });
  }
  return [...starts, ...contains].slice(0, limit);
}

export interface PrefixCandidate {
  prefix: string;
  namespace: string;
}

/** Prefixes of the vault's prefix map that start with `query` first, then those that contain it. */
export function searchPrefixes(prefixes: Record<string, string>, query: string): PrefixCandidate[] {
  const q = query.toLowerCase();
  const starts: PrefixCandidate[] = [];
  const contains: PrefixCandidate[] = [];
  for (const prefix of Object.keys(prefixes).sort()) {
    const at = prefix.toLowerCase().indexOf(q);
    const hit = { prefix, namespace: prefixes[prefix] };
    if (at === 0) starts.push(hit);
    else if (at > 0) contains.push(hit);
  }
  return [...starts, ...contains];
}

// ── The CodeMirror extension ─────────────────────────────────────────────────

export type PickerKey = 'up' | 'down' | 'accept' | 'dismiss';

/** What the dropdown component implements; the extension calls it. */
export interface PickerHost {
  /** The text or the caret changed. `typed` is true for the person's own input. */
  sync(view: EditorView, typed: boolean): void;
  /** The text changed above the caret's line: a remembered fence answer is stale. */
  forgetFence(): void;
  /** Handles a picker key; false lets the editor have it. */
  key(view: EditorView, key: PickerKey): boolean;
  /** The editor lost focus. */
  blur(): void;
}

export interface PickerBridge {
  /** Goes into every editor state. */
  extension: Extension;
  /** The dropdown registers itself here. */
  host: PickerHost | null;
}

/** Input and deletion by the person, not a programmatic replacement. */
function isTyping(update: ViewUpdate): boolean {
  return update.transactions.some(
    (tr) =>
      tr.docChanged &&
      !tr.isUserEvent('input.complete') &&
      (tr.isUserEvent('input') || tr.isUserEvent('delete'))
  );
}

export function createPickerBridge(): PickerBridge {
  const bridge: PickerBridge = { host: null, extension: [] };

  const plugin = ViewPlugin.fromClass(
    class {
      update(update: ViewUpdate) {
        const host = bridge.host;
        if (!host) return;
        if (update.focusChanged && !update.view.hasFocus) host.blur();
        if (!update.docChanged && !update.selectionSet) return;
        if (update.docChanged) {
          const caretLine = update.state.doc.lineAt(update.state.selection.main.head).from;
          let above = false;
          update.changes.iterChangedRanges((_fa, _ta, fromB) => {
            if (fromB < caretLine) above = true;
          });
          if (above) host.forgetFence();
        }
        host.sync(update.view, isTyping(update));
      }
    }
  );

  const bind = (key: PickerKey) => (view: EditorView) => bridge.host?.key(view, key) ?? false;
  bridge.extension = [
    plugin,
    // Before the markdown keymap, so Enter and Tab pick instead of breaking the line.
    Prec.highest(
      keymap.of([
        { key: 'ArrowDown', run: bind('down') },
        { key: 'ArrowUp', run: bind('up') },
        { key: 'Enter', run: bind('accept') },
        { key: 'Tab', run: bind('accept') },
        { key: 'Escape', run: bind('dismiss') },
      ])
    ),
  ];
  return bridge;
}
