import { $, browser, expect } from '@wdio/globals';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { createPage } from '../vault/new-page-helpers.ts';
import { editorInput, selectAllInEditor, setCaret, setEditorText, shownLines, typeInEditor } from '../editor-helpers.ts';

// Cerbo links in the Write mode (task 4.3): a link to an object and a
// wikilink are shown by their text, resolved or broken by the object list;
// Ctrl/Cmd-click opens a resolved target after saving the edited page.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const GONE_UUID = '11111111-2222-3333-4444-555555555555';
const TARGET = 'Link Target 137';
const indexFile = () => join(sessionVaultDir(), 'vault', INDEX_UUID, 'page.md');

const modeToggle = () => $('[data-testid="floating-mode"]');
const openedTitle = async () => ((await $('[data-testid="toolbar-page-menu"]').getProperty('textContent')) ?? '').toString();
const lineWith = async (part: string) => (await shownLines()).find((l) => l.text.includes(part))?.text;

/** The styled link pieces: shown text and resolved state. */
const linkSpans = () =>
  browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="page-editor-input"] .cm-lp-cerbo-link'), (el) => ({
      text: el.textContent ?? '',
      resolved: el.getAttribute('data-cerbo-resolved') === 'true',
    })),
  );

/** A Ctrl-click, sent as the mousedown the editor listens to. */
const ctrlClick = (text: string) =>
  browser.execute((t) => {
    const el = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="page-editor-input"] .cm-lp-cerbo-link')).find((e) => e.textContent === t)!;
    const box = el.getBoundingClientRect();
    el.dispatchEvent(
      new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, ctrlKey: true, clientX: box.left + 2, clientY: box.top + box.height / 2 }),
    );
  }, text);

let targetUuid = '';
let doc = '';

describe('cerbo links in the editor', () => {
  before(async () => {
    await asDesktop();
    await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"]`).waitForExist({ timeout: 30_000 });
    // A page to link to.
    await createPage(TARGET);
    await selectAllInEditor();
    await typeInEditor(`# ${TARGET}\n\nbody\n`);
    await browser.waitUntil(() => browser.execute(() => !!document.querySelector('.page-list .item.page.active[data-uuid]')), { timeout: 10_000 });
    targetUuid = await browser.execute(() => document.querySelector('.page-list .item.page.active')!.getAttribute('data-uuid')!);
    await browser.waitUntil(() => readFileSync(join(sessionVaultDir(), 'vault', targetUuid, 'page.md'), 'utf8').includes('body'), { timeout: 15_000 });
    // Back on Index, in Write mode.
    await browser.execute((id) => document.querySelector<HTMLElement>(`.page-list .item.page[data-uuid="${id}"] .page-btn`)?.click(), INDEX_UUID);
    await browser.waitUntil(async () => (await openedTitle()).includes('Index'), { timeout: 10_000 });
    if ((await modeToggle().getAttribute('data-mode')) !== 'write') await modeToggle().click();
    await editorInput().waitForDisplayed({ timeout: 10_000 });
    doc = [
      '# Index',
      '',
      `Resolved [Berlin](cerbo:///${targetUuid}) link.`,
      '',
      `Broken [Gone](cerbo:///${GONE_UUID}) link.`,
      '',
      `Wiki [[${TARGET}]] and [[Nowhere 137]] here.`,
      '',
      'last',
      '',
    ].join('\n');
    await setEditorText(doc);
    await setCaret(doc.length);
  });
  after(asDesktop);

  for (const [size, resize] of [
    ['desktop', asDesktop],
    ['phone', asPhone],
  ] as const) {
    describe(size, () => {
      before(resize);

      it('shows a link to an existing object as its text, styled resolved', async () => {
        await browser.waitUntil(async () => (await lineWith('Resolved')) === 'Resolved Berlin link.', { timeout: 5_000, timeoutMsg: 'link syntax still shown' });
        expect(await linkSpans()).toContainEqual({ text: 'Berlin', resolved: true });
      });

      it('styles a link to an unknown object as broken', async () => {
        expect(await lineWith('Broken')).toBe('Broken Gone link.');
        expect(await linkSpans()).toContainEqual({ text: 'Gone', resolved: false });
      });

      it('shows wikilinks by their title, resolved or broken', async () => {
        expect(await lineWith('Wiki')).toBe(`Wiki ${TARGET} and Nowhere 137 here.`);
        const spans = await linkSpans();
        expect(spans).toContainEqual({ text: TARGET, resolved: true });
        expect(spans).toContainEqual({ text: 'Nowhere 137', resolved: false });
      });

      it('shows the whole link markdown with the caret in it', async () => {
        await setCaret(doc.indexOf('Berlin') + 2);
        await browser.waitUntil(async () => (await lineWith('Resolved')) === `Resolved [Berlin](cerbo:///${targetUuid}) link.`, { timeout: 5_000 });
        await setCaret(doc.length);
      });

      it('keeps the editor on screen', async () => {
        await expectOnScreen('[data-testid="page-editor-input"]');
      });
    });
  }

  describe('opening a link', () => {
    before(asDesktop);

    it('does not open a broken link', async () => {
      await setCaret(doc.length);
      await ctrlClick('Gone');
      await browser.pause(500);
      expect(await openedTitle()).toContain('Index');
    });

    it('opens a resolved link on Ctrl-click, saving the edited page first', async () => {
      // An edit, then the click at once: the page must be on disk before it is left.
      const edited = `${doc}edit 137\n`;
      await setEditorText(edited);
      await setCaret(edited.length);
      await ctrlClick('Berlin');
      await browser.waitUntil(async () => (await openedTitle()).includes(TARGET), { timeout: 10_000, timeoutMsg: 'the link did not open its page' });
      expect(readFileSync(indexFile(), 'utf8')).toContain('edit 137');
    });
  });
});
