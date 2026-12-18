// How specs reach the page editor: only through `data-testid`s and the
// `window.__cerboEditor` hook (the CodeMirror view), never through the editor
// library's own classes, so the editor behind them can change (spec
// `live-preview-editing`). Write mode edits `page-editor-input` (the
// contenteditable); preview renders into `page-preview`.
import { $, browser } from '@wdio/globals';

export const EDITOR_INPUT = '[data-testid="page-editor-input"]';
export const EDITOR_SCROLLER = '[data-testid="page-editor-scroller"]';
export const PREVIEW = '[data-testid="page-preview"]';

/** The write-mode input. */
export const editorInput = () => $(EDITOR_INPUT);

/** The rendered page. */
export const preview = () => $(PREVIEW);

/**
 * In-page source of a function `(el: HTMLElement) => string` that reads the page
 * text out of the editor element. A string so scripts that run inside the page
 * (timing probes) can embed it; the one place that knows how the editor keeps
 * its text.
 */
export const EDITOR_TEXT_SOURCE = `(function (el) { var v = window.__cerboEditor; return v ? v.state.doc.toString() : ''; })`;

/** The editor view, in page-side scripts written as strings. */
const VIEW = `window.__cerboEditor`;

/** The page text as the editor holds it right now (empty when no editor is mounted). */
export function editorText(): Promise<string> {
  return browser.execute(
    `var el = document.querySelector(arguments[0]); return el ? (${EDITOR_TEXT_SOURCE})(el) : '';`,
    EDITOR_INPUT,
  ) as Promise<string>;
}

/**
 * Types `text` at the caret, replacing the selection, the way typing does: one
 * input event. (browser.keys drops repeated characters in WebKitWebDriver.)
 */
export async function typeInEditor(text: string): Promise<void> {
  await browser.execute(
    (sel, t) => {
      const input = document.querySelector<HTMLElement>(sel)!;
      input.focus();
      document.execCommand('insertText', false, t);
    },
    EDITOR_INPUT,
    text,
  );
}

/** Replaces the whole page text as one edit, like a paste over a full selection. */
export async function setEditorText(text: string): Promise<void> {
  await browser.execute(
    `var v = ${VIEW}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: arguments[0] }, userEvent: 'input.paste' });`,
    text,
  );
}

/** Whether the write-mode input has the keyboard focus. */
export function editorFocused(): Promise<boolean> {
  return browser.execute(
    (sel) => {
      const el = document.querySelector<HTMLElement>(sel);
      return !!el && document.activeElement === el;
    },
    EDITOR_INPUT,
  );
}

/** Focuses the write-mode input (no-op when none is mounted). */
export async function focusEditor(): Promise<void> {
  await browser.execute((sel) => document.querySelector<HTMLElement>(sel)?.focus(), EDITOR_INPUT);
}

/** Moves focus out of whatever holds it, so a bare key like `i` is not typed into an input. */
export async function blurActive(): Promise<void> {
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
}

/** The selection as offsets into the page text; `from === to` is a caret. */
export function caret(): Promise<{ from: number; to: number }> {
  return browser.execute(
    (sel) => {
      const v = (window as unknown as { __cerboEditor?: { state: { selection: { main: { from: number; to: number } } } } }).__cerboEditor;
      const main = v?.state.selection.main;
      return { from: main?.from ?? 0, to: main?.to ?? 0 };
    },
    EDITOR_INPUT,
  );
}

/** Focuses the editor and selects `from`..`to` (a caret at `from` without `to`). */
export async function setCaret(from: number, to: number = from): Promise<void> {
  await browser.execute(
    (sel, a, b) => {
      const el = document.querySelector<HTMLElement>(sel)!;
      el.focus();
      const v = (window as unknown as { __cerboEditor: { dispatch(spec: unknown): void } }).__cerboEditor;
      v.dispatch({ selection: { anchor: a, head: b } });
    },
    EDITOR_INPUT,
    from,
    to,
  );
}

/** Focuses the editor and selects all its text, so the next typeInEditor() replaces the page. */
export async function selectAllInEditor(): Promise<void> {
  const length = (await editorText()).length;
  await setCaret(0, length);
}

/** Selects the first occurrence of `word` at or after `fromOffset`; returns its offset (-1 when absent). */
export async function selectInEditor(word: string, fromOffset = 0): Promise<number> {
  const at = (await editorText()).indexOf(word, fromOffset);
  if (at >= 0) await setCaret(at, at + word.length);
  return at;
}

/** Puts the caret at the end of the page text. */
export async function caretToEnd(): Promise<void> {
  await setCaret((await editorText()).length);
}

/**
 * Runs `fn` in the page with the write-mode input as its first argument. For
 * the few specs that dispatch events (drop, paste, contextmenu) or read
 * geometry; the arguments and the result must be serialisable.
 */
export function withEditor<A extends unknown[], R>(
  fn: (el: HTMLElement, ...args: A) => R,
  ...args: A
): Promise<Awaited<R>> {
  return browser.execute(
    (sel, src, ...rest) => {
      const el = document.querySelector<HTMLElement>(sel)!;
      return (new Function(`return (${src})`)() as (e: HTMLElement, ...a: unknown[]) => unknown)(el, ...rest);
    },
    EDITOR_INPUT,
    fn.toString(),
    ...(args as unknown[]),
  ) as Promise<Awaited<R>>;
}

/** `length` characters of the page text from offset `from`, read in the page (cheap on a large page). */
export function editorSlice(from: number, length: number): Promise<string> {
  return browser.execute(
    (a, n) => {
      const v = (window as unknown as { __cerboEditor?: { state: { sliceDoc(from: number, to: number): string } } }).__cerboEditor;
      return v ? v.state.sliceDoc(a, a + n) : '';
    },
    from,
    length,
  );
}

/**
 * Replaces the whole page text and clicks `selector` in the same task, with no
 * frame in between: an edit followed at once by leaving the page.
 */
export async function setEditorTextThenClick(text: string, selector: string): Promise<void> {
  await browser.execute(
    (t, target) => {
      const v = (window as unknown as { __cerboEditor: { state: { doc: { length: number } }; dispatch(spec: unknown): void } }).__cerboEditor;
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: t }, userEvent: 'input.paste' });
      (document.querySelector(target) as HTMLElement).click();
    },
    text,
    selector,
  );
}

/** The top-left of the write-mode input in viewport pixels. */
export function editorTopLeft(): Promise<{ left: number; top: number }> {
  return withEditor((el) => {
    const box = el.getBoundingClientRect();
    return { left: box.left, top: box.top };
  });
}

/**
 * What the editor draws, line by line: the text actually shown (hidden syntax
 * marks are not in it) and the live-preview kind of the line (`h2`, `quote`,
 * `fence`, `code`, or '').
 */
export function shownLines(): Promise<{ text: string; kind: string }[]> {
  return browser.execute((sel) => {
    const lines = document.querySelectorAll(`${sel} .cm-line`);
    return Array.from(lines, (l) => ({ text: l.textContent ?? '', kind: l.getAttribute('data-lp') ?? '' }));
  }, EDITOR_INPUT);
}

/**
 * Clicks the right edge of the `charIndex`-th character (0-based) of the
 * shown text of the `lineIndex`-th editor line, i.e. between that character
 * and the next one, the way a person clicks on styled text.
 */
export async function clickShownChar(lineIndex: number, charIndex: number): Promise<void> {
  const point = (await browser.execute(
    (sel, li, ci) => {
      const line = document.querySelectorAll(`${sel} .cm-line`)[li];
      const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
      let left = ci + 1;
      for (let n = walker.nextNode(); n; n = walker.nextNode()) {
        const len = (n.textContent ?? '').length;
        if (left <= len) {
          const r = document.createRange();
          r.setStart(n, left - 1);
          r.setEnd(n, left);
          const b = r.getBoundingClientRect();
          return { x: Math.round(b.right) - 1, y: Math.round((b.top + b.bottom) / 2) };
        }
        left -= len;
      }
      return null;
    },
    EDITOR_INPUT,
    lineIndex,
    charIndex,
  )) as { x: number; y: number } | null;
  if (!point) throw new Error(`no shown character ${charIndex} on line ${lineIndex}`);
  await browser.action('pointer').move({ x: point.x, y: point.y }).down().up().perform();
}
