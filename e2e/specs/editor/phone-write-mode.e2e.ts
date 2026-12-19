import { $, browser, expect } from '@wdio/globals';
import { LARGE_PAGE_UUID } from '../../fixtures/large-page.ts';
import { asDesktop, asPhone, expectOnScreen, expectScrollsToEnd, PHONE } from '../phone.ts';
import { editorInput, editorText, EDITOR_SCROLLER, setCaret, shownLines, typeInEditor } from '../editor-helpers.ts';

// Spec `live-preview-editing`, "Live preview on the phone" (task 5.1): the
// 137 KB page in Write mode on a phone-sized window scrolls to its end, a
// caret placed or typed at the end stays above the bottom edge (also with the
// window shrunk to the height left over by an on-screen keyboard), and the
// hidden and revealed syntax work there. The pickers' phone runs live in
// vault/link-picker.e2e.ts.

/** Height left over by an on-screen keyboard; the window will not go below about 480 px. */
const KEYBOARD_UP_HEIGHT = 480;

async function openLargePageInWrite() {
  await asDesktop();
  const row = $(`.page-list .item.page[data-uuid="${LARGE_PAGE_UUID}"] .page-btn`);
  await row.waitForDisplayed({ timeout: 30_000 });
  await browser.waitUntil(
    async () => {
      const active = await browser.execute(
        (id: string) => !!document.querySelector(`.page-list .item.page.active[data-uuid="${id}"]`),
        LARGE_PAGE_UUID,
      );
      if (!active) await row.click().catch(() => {});
      return active;
    },
    { timeout: 30_000, interval: 1_000, timeoutMsg: 'the large page did not open' },
  );
  if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
  await editorInput().waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(async () => (await editorText()).length > 100_000, { timeout: 20_000, timeoutMsg: 'the large page text did not load' });
}

/** The caret's rectangle against the window, read from CodeMirror. */
async function caretBox() {
  return browser.execute(() => {
    const v = (window as unknown as { __cerboEditor: { state: { selection: { main: { head: number } } }; coordsAtPos(p: number): { top: number; bottom: number } | null } }).__cerboEditor;
    const c = v.coordsAtPos(v.state.selection.main.head);
    return { top: c?.top ?? -1, bottom: c?.bottom ?? -1, vh: document.documentElement.clientHeight };
  });
}

async function expectCaretOnScreen() {
  await browser.waitUntil(
    async () => {
      const b = await caretBox();
      return b.top >= 0 && b.bottom <= b.vh;
    },
    { timeout: 5_000, timeoutMsg: `caret not within the window: ${JSON.stringify(await caretBox())}` },
  );
}

describe('Write mode on the phone: the 137 KB page', () => {
  before(async () => {
    await openLargePageInWrite();
    await asPhone();
  });
  after(asDesktop);

  it('keeps the editor on screen and styles the page', async () => {
    await expectOnScreen(EDITOR_SCROLLER);
    await setCaret(0);
    await browser.waitUntil(async () => (await shownLines()).some((l) => l.kind === 'h1' || l.kind === 'h2'), {
      timeout: 10_000,
      timeoutMsg: 'no styled heading on the large page',
    });
  });

  it('scrolls to the end of the page', async () => {
    await expectScrollsToEnd(EDITOR_SCROLLER);
    const atEnd = await browser.execute((s) => {
      const el = document.querySelector(s) as HTMLElement;
      return el.scrollTop > 1_000;
    }, EDITOR_SCROLLER);
    expect(atEnd).toBe(true);
  });

  it('keeps the caret above the bottom edge when it moves to the end', async () => {
    const end = (await editorText()).length;
    await browser.execute((n) => {
      const v = (window as unknown as { __cerboEditor: { dispatch(s: unknown): void } }).__cerboEditor;
      v.dispatch({ selection: { anchor: n }, scrollIntoView: true });
    }, end);
    await expectCaretOnScreen();
  });

  it('keeps the caret above the bottom edge while typing with the keyboard up', async () => {
    await browser.setWindowSize(PHONE.width, KEYBOARD_UP_HEIGHT);
    await browser.waitUntil(async () => (await browser.execute(() => document.documentElement.clientHeight)) <= KEYBOARD_UP_HEIGHT, { timeout: 10_000 });
    const before = (await editorText()).length;
    await setCaret(before);
    await typeInEditor('\n\nline one 137\nline two 137\nline three 137');
    expect((await editorText()).length).toBeGreaterThan(before);
    await expectCaretOnScreen();
    await browser.setWindowSize(PHONE.width, PHONE.height);
  });
});
