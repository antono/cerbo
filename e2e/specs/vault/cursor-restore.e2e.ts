import { $, $$, browser, expect } from '@wdio/globals';
import { createPage } from './new-page-helpers.ts';
import { asDesktop, asPhone } from '../phone.ts';
import { caret, editorFocused, editorText, setCaret, setEditorText, withEditor } from '../editor-helpers.ts';

// Spec `editor-position-restore`: the caret and scroll of the write view come
// back to where editing a page ended, after opening another page, after
// leaving write mode with Esc, and after an app restart.
//
// The page text is set through the DOM and the caret placed with
// the editor selection, then a real key press makes the edit at that line.
// Every step that places the caret first waits for the editor's own restore
// (`data-caret-restored`), which would otherwise move the caret again.

const LINE = 137;
const ESC_LINE = 60;
const SECOND = 'Cursor Second';

/** Click the sidebar row of the page titled `title`; returns its uuid. */
async function openRow(title: string): Promise<string> {
  const uuid = await browser.execute(
    (t) =>
      Array.from(document.querySelectorAll('.page-list .item.page'))
        .find((li) => li.querySelector('.label')?.textContent === t)
        ?.getAttribute('data-uuid'),
    title,
  );
  if (!uuid) throw new Error(`no page row "${title}"`);
  await $(`.page-list .item.page[data-uuid="${uuid}"] .page-btn`).click();
  return uuid;
}

/** The write view's text once it starts with `# title`. */
async function waitForEditorOf(title: string) {
  await browser.waitUntil(async () => (await editorText()).startsWith(`# ${title}`), {
    timeout: 10_000,
    timeoutMsg: `write view did not show "${title}"`,
  });
}

/** Wait until the editor has restored the caret of page `uuid`. */
async function waitForRestore(uuid: string) {
  await $(`.page-editor[data-caret-restored="${uuid}"]`).waitForExist({
    timeout: 10_000,
    timeoutMsg: `caret of ${uuid} was not restored`,
  });
}

/** 1-based line of the write view's caret, and whether the editor has focus. */
async function caretLine(): Promise<{ line: number; focused: boolean }> {
  const text = await editorText();
  const { from } = await caret();
  return { line: text.slice(0, from).split('\n').length, focused: await editorFocused() };
}

function scrollTop(): Promise<number> {
  return browser.execute(() => (document.querySelector('[data-testid="page-editor-scroller"]') as HTMLElement).scrollTop);
}

/** Wait for the caret on `line` with the textarea focused. */
async function waitForCaretOn(line: number) {
  let last = { line: 0, focused: false };
  await browser
    .waitUntil(async () => {
      last = await caretLine();
      return last.line === line && last.focused;
    }, { timeout: 10_000 })
    .catch(() => {
      throw new Error(`caret was on line ${last.line} (focused: ${last.focused}), expected line ${line}`);
    });
}

describe('caret restore', () => {
  let indexUuid = '';
  let leftAt = 0;

  it('opens a second page in write mode', async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await createPage(SECOND);
    await waitForEditorOf(SECOND);
  });

  it(`edits Index at line ${LINE}, scrolled down`, async () => {
    indexUuid = await openRow('Index');
    await waitForEditorOf('Index');
    await waitForRestore(indexUuid);
    const body = Array.from({ length: 200 }, (_, i) => `line ${i + 2}`);
    const text = ['# Index', ...body].join('\n');
    await setEditorText(text);
    const offset = text.indexOf(`line ${LINE}\n`) + 2;
    await setCaret(offset);
    await browser.keys('X');
    await browser.waitUntil(async () => (await caretLine()).line === LINE, { timeout: 5_000 });
    // Keep the caret line about 100 px below the top of the view.
    const rowHeight = await withEditor((t) => parseFloat(getComputedStyle(t).lineHeight) || 20);
    leftAt = await browser.execute((line, rowHeight) => {
      const scroller = document.querySelector('[data-testid="page-editor-scroller"]') as HTMLElement;
      scroller.scrollTop = Math.max(0, (line - 1) * rowHeight - 100);
      return scroller.scrollTop;
    }, LINE, rowHeight);
    expect(leftAt).toBeGreaterThan(0);
    // Let the page autosave (800 ms) land: leaving sooner drops the edit.
    await browser.pause(1500);
  });

  it('returns the caret and scroll after visiting another page', async () => {
    const secondUuid = await openRow(SECOND);
    await waitForEditorOf(SECOND);
    await waitForRestore(secondUuid);
    await openRow('Index');
    await waitForEditorOf('Index');
    await waitForRestore(indexUuid);
    await waitForCaretOn(LINE);
    expect(Math.abs((await scrollTop()) - leftAt)).toBeLessThanOrEqual(2);
  });

  it('returns the caret after leaving write mode with Esc', async () => {
    const escOffset = (await editorText()).indexOf(`line ${ESC_LINE}\n`);
    await setCaret(escOffset);
    await browser.keys('Escape');
    await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
    await browser.keys('i');
    await waitForEditorOf('Index');
    await waitForRestore(indexUuid);
    await waitForCaretOn(ESC_LINE);
  });

  it('returns the caret after an app restart', async () => {
    await browser.keys('Escape');
    await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
    // The save on Esc is on its way to cursor.toml.
    await browser.pause(1500);
    // Same launcher, so the same config dir: a fresh app on the same state.
    await browser.reloadSession();
    await $$('.page-list .page-btn')[0].waitForDisplayed({ timeout: 30_000 });
    await openRow('Index');
    await $('.page-editor:not(.write-mode)').waitForExist({ timeout: 10_000 });
    await browser.keys('i');
    await waitForEditorOf('Index');
    await waitForRestore(indexUuid);
    await waitForCaretOn(ESC_LINE);
  });
});

/** The caret's line lies wholly inside the editor's scroller and the window. */
async function expectCaretOnScreen() {
  const r = await browser.execute(() => {
    const v = (window as unknown as { __cerboEditor: { state: { selection: { main: { head: number } } }; coordsAtPos(p: number): { top: number; bottom: number } | null; scrollDOM: HTMLElement } }).__cerboEditor;
    const c = v.coordsAtPos(v.state.selection.main.head);
    const box = v.scrollDOM.getBoundingClientRect();
    return { found: !!c, top: c?.top ?? 0, bottom: c?.bottom ?? 0, boxTop: box.top, boxBottom: box.bottom, vh: document.documentElement.clientHeight };
  });
  expect(r.found).toBe(true);
  expect(r.top).toBeGreaterThanOrEqual(Math.max(r.boxTop, 0) - 1);
  expect(r.bottom).toBeLessThanOrEqual(Math.min(r.boxBottom, r.vh) + 1);
}

// The same restore on a phone-sized window: the caret line is on screen.
describe('caret restore on a phone', () => {
  const PHONE_LINE = 150;
  let indexUuid = '';

  after(asDesktop);

  it('opens Index in write mode at the narrow layout', async () => {
    await asPhone();
    // The narrow layout hides the sidebar; Index is still open, in Write mode.
    await $('.page-editor.write-mode').waitForExist({ timeout: 10_000 });
    indexUuid = await browser.execute(() => document.querySelector('.page-editor')?.getAttribute('data-page') ?? '');
    await waitForEditorOf('Index');
    await waitForRestore(indexUuid);
    await waitForCaretOn(ESC_LINE);
    await expectCaretOnScreen();
  });

  it('returns the caret after Esc and reopening, with its line on screen', async () => {
    const offset = (await editorText()).indexOf(`line ${PHONE_LINE}\n`);
    await setCaret(offset);
    await browser.keys('Escape');
    await $('.page-editor.write-mode').waitForExist({ reverse: true, timeout: 10_000 });
    await browser.keys('i');
    await waitForEditorOf('Index');
    await waitForRestore(indexUuid);
    await waitForCaretOn(PHONE_LINE);
    await expectCaretOnScreen();
  });
});
