import { appendFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { $, browser, expect } from '@wdio/globals';
import { sessionVaultDir } from '../../session.ts';
import { editorInput, editorText } from '../editor-helpers.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// A page changed outside the app while the person types (spec
// `current-page-filesystem-sync`, "Edit mode conflict choice"): the app reads
// the file first, and an edit typed during that read must not be replaced by
// the file's text without asking.

const DIALOG = '[data-testid="external-change-dialog"]';

async function openInWriteMode(): Promise<string> {
  await $('.page-editor').waitForExist({ timeout: 30_000 });
  if (!(await $('.page-editor.write-mode').isExisting())) await $('[data-testid="floating-mode"]').click();
  await editorInput().waitForDisplayed({ timeout: 10_000 });
  await $('.page-editor[data-caret-restored]:not([data-caret-restored=""])').waitForExist({ timeout: 10_000 });
  const uuid = await browser.execute(() => document.querySelector('.page-editor')?.getAttribute('data-page') ?? '');
  return join(sessionVaultDir(), 'vault', uuid, 'page.md');
}

/** Type `line` at the end of the page when the app has read its file, just before it gets the answer. */
async function typeDuringNextRead(line: string) {
  await browser.execute((text) => {
    const real = window.fetch;
    window.fetch = async (...args) => {
      const answer = await real.apply(window, args);
      if (window.fetch !== real && String(args[0]).endsWith('/page_read')) {
        window.fetch = real;
        const view = (window as unknown as { __cerboEditor: { state: { doc: { length: number } }; dispatch(spec: unknown): void } }).__cerboEditor;
        view.dispatch({ changes: { from: view.state.doc.length, insert: `\n${text}\n` }, userEvent: 'input.type' });
      }
      return answer;
    };
  }, line);
}

function suite(size: 'desktop' | 'phone') {
  it(`asks before an outside change replaces an edit typed meanwhile (${size})`, async () => {
    const file = await openInWriteMode();
    if (size === 'phone') await asPhone();
    const outside = `outside-${size}-137`;
    const mine = `mine-${size}-137`;
    await typeDuringNextRead(mine);
    appendFileSync(file, `\n${outside}\n`);

    await $(DIALOG).waitForDisplayed({ timeout: 15_000, timeoutMsg: 'the app did not ask about the outside change' });
    expect(await editorText()).toContain(mine);
    // Longer than the autosave delay: nothing is written before the choice.
    await browser.pause(1_200);
    expect(readFileSync(file, 'utf8')).toContain(outside);
    expect(readFileSync(file, 'utf8')).not.toContain(mine);

    await expectOnScreen('[data-testid="external-change-load"]');
    await expectOnScreen('[data-testid="external-change-overwrite"]');
    await $('[data-testid="external-change-overwrite"]').click();
    await $(DIALOG).waitForExist({ reverse: true, timeout: 5_000 });
    await browser.waitUntil(() => readFileSync(file, 'utf8').includes(mine), {
      timeout: 10_000,
      timeoutMsg: 'the kept edit was not written',
    });
    // The page counts as saved again, so the next outside change does not ask.
    await $('[data-testid="toolbar-more"][title="More actions"]').waitForExist({ timeout: 10_000 });
  });
}

describe('a page changed outside the app', () => {
  suite('desktop');

  it('shows the new text without asking when nothing was typed', async () => {
    const file = await openInWriteMode();
    appendFileSync(file, '\nquiet-137\n');
    await browser.waitUntil(async () => (await editorText()).includes('quiet-137'), {
      timeout: 15_000,
      timeoutMsg: 'the editor did not show the outside change',
    });
    await expect($(DIALOG)).not.toExist();
  });
});

describe('a page changed outside the app, on a phone', () => {
  after(asDesktop);
  suite('phone');
});
