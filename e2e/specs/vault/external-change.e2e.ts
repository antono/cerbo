import { $, browser, expect } from '@wdio/globals';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { caretToEnd, editorInput, editorText, preview, typeInEditor } from '../editor-helpers.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// A page changed on disk while it is open (by an agent, the CLI, a sync):
// with unsaved edits the editor asks (Preview diff, Load changes, Overwrite;
// Escape overwrites); with none it reloads without asking, in either mode.
//
// Edits are typed right before the outside write, while their autosave is
// still waiting (800 ms), so the editor holds them unsaved when the change
// is reported.
//
// The spec edits the fixture "Index" page's file in the session's copy of the
// vault. WebKitWebDriver reports no rendered text, so the assertions read the DOM.


const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const pageFile = () => join(sessionVaultDir(), 'vault', INDEX_UUID, 'page.md');

const dialog = () => $('.confirm-modal');
const textarea = () => editorInput();
const modeToggle = () => $('[data-testid="floating-mode"]');

const button = (label: string) => $('.confirm-modal .modal-actions').$(`button*=${label}`);

function readPage(): string {
  return readFileSync(pageFile(), 'utf8');
}

async function toMode(target: 'write' | 'preview') {
  if ((await modeToggle().getAttribute('data-mode')) !== target) await modeToggle().click();
  await browser.waitUntil(async () => (await modeToggle().getAttribute('data-mode')) === target, { timeout: 10_000 });
  if (target === 'write') await textarea().waitForDisplayed({ timeout: 10_000 });
  else await preview().waitForExist({ timeout: 10_000 });
}

/** Type `text` at the end of the page in the editor. */
async function typeAtEnd(text: string) {
  await textarea().click();
  await browser.keys(['Control', 'End']);
  await browser.keys(text.split(''));
}

/** Wait until the page file on disk holds `text` (autosave or an overwrite reached it). */
async function waitForDisk(predicate: (content: string) => boolean, msg: string) {
  await browser.waitUntil(async () => predicate(readPage()), { timeout: 15_000, timeoutMsg: msg });
}

describe('external page changes', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await browser.execute(() => document.querySelector<HTMLElement>('.page-list .page-btn')!.click());
    await browser.waitUntil(
      async () => ((await $('[data-testid="toolbar-page-menu"]').getProperty('textContent')) ?? '').toString().trim() === 'Index',
      { timeout: 10_000 },
    );
    await toMode('write');
  });

  it('asks when the open page changes on disk while it has unsaved edits', async () => {
    await typeAtEnd('\nLocal 137');
    writeFileSync(pageFile(), '# Index\n\nExternal one 137\n');
    await dialog().waitForDisplayed({ timeout: 15_000 });
    expect(await browser.execute(() => document.querySelector('.confirm-modal h3')?.textContent)).toBe(
      'External changes detected',
    );
    await expect(button('Preview diff')).toBeExisting();
    await expect(button('Load changes')).toBeExisting();
    await expect(button('Overwrite')).toBeExisting();
    // Nothing changed in the editor yet.
    expect(await editorText()).not.toContain('External one 137');
  });

  it('previews the diff between the draft and the file', async () => {
    await button('Preview diff').click();
    const diff = $('.confirm-modal .diff-wrap');
    await diff.waitForExist({ timeout: 10_000 });
    await browser.waitUntil(
      () => browser.execute(() => (document.querySelector('.confirm-modal .diff-wrap')?.textContent ?? '').includes('External one 137')),
      { timeout: 10_000, timeoutMsg: 'the diff does not show the added line' },
    );
    // In the preview the Preview button is gone; Load and Overwrite stay.
    await expect(button('Preview diff')).not.toExist();
    await expect(button('Load changes')).toBeExisting();
  });

  it('loads the changes into the editor', async () => {
    await button('Load changes').click();
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
    await browser.waitUntil(async () => (await editorText()).includes('External one 137'), {
      timeout: 10_000,
      timeoutMsg: 'the editor does not hold the loaded text',
    });
  });

  it('overwrites the file with the draft', async () => {
    await typeAtEnd('\nDraft 137');
    const draft = await editorText();
    writeFileSync(pageFile(), '# Index\n\nExternal two\n');
    await dialog().waitForDisplayed({ timeout: 15_000 });
    await button('Overwrite').click();
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });

    await waitForDisk((c) => !c.includes('External two') && c.includes('Draft 137'), 'the draft did not overwrite the file');
    expect(await editorText()).toBe(draft);
    // The app's own write does not ask again.
    await browser.pause(1_000);
    await expect(dialog()).not.toExist();
  });

  it('overwrites on Escape', async () => {
    await typeAtEnd('\nMore 137');
    writeFileSync(pageFile(), '# Index\n\nExternal three\n');
    await dialog().waitForDisplayed({ timeout: 15_000 });
    await browser.keys('Escape');
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
    await waitForDisk((c) => !c.includes('External three') && c.includes('More 137'), 'Escape did not overwrite the file');
  });

  it('reloads without asking in write mode when nothing is unsaved', async () => {
    // Let the overwrite's own change event pass.
    await browser.pause(1_000);
    writeFileSync(pageFile(), '# Index\n\nExternal clean 137\n');
    await browser.waitUntil(async () => (await editorText()).includes('External clean 137'), {
      timeout: 15_000,
      timeoutMsg: 'the editor did not reload',
    });
    await expect(dialog()).not.toExist();
    // Reloading wrote nothing back over the change.
    await browser.pause(1_500);
    expect(readPage()).toBe('# Index\n\nExternal clean 137\n');
  });

  it('reloads without asking in preview mode', async () => {
    await toMode('preview');
    writeFileSync(pageFile(), '# Index\n\nExternal four 137\n');
    await browser.waitUntil(
      () => browser.execute(() => (document.querySelector('[data-testid="page-preview"]')?.textContent ?? '').includes('External four 137')),
      { timeout: 15_000, timeoutMsg: 'the preview did not reload' },
    );
    await expect(dialog()).not.toExist();
    // Back in write mode the editor holds the reloaded text.
    await toMode('write');
    expect(await editorText()).toContain('External four 137');
  });
});

// The same dialog on a phone-sized window: its buttons are reachable, also
// when the dialog is taller than the screen, and Load / Overwrite still work.
describe('external page changes (phone)', () => {
  before(async () => {
    await asDesktop();
    await toMode('write');
    await browser.pause(1_500);
    await asPhone();
  });
  after(asDesktop);

  it('keeps the dialog buttons on screen', async () => {
    await caretToEnd();
    await typeInEditor('\nPhone local 137');
    writeFileSync(pageFile(), '# Index\n\nPhone external 137\n');
    await dialog().waitForDisplayed({ timeout: 15_000 });
    for (const label of ['Preview diff', 'Load changes', 'Overwrite']) {
      await expectOnScreen(`.confirm-modal .modal-actions button:nth-of-type(${['Preview diff', 'Load changes', 'Overwrite'].indexOf(label) + 1})`);
    }
  });

  it('reaches the buttons when the dialog is taller than the screen', async () => {
    const undo = await enlarge('.confirm-modal');
    try {
      await expectReachable('.confirm-modal .modal-actions button:last-of-type');
      await expectReachable('.confirm-modal .modal-actions button:first-of-type');
    } finally {
      await undo();
    }
  });

  it('loads the changes into the editor, and Undo does not bring the draft back', async () => {
    await button('Load changes').click();
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
    await browser.waitUntil(async () => (await editorText()).includes('Phone external 137'), { timeout: 10_000 });
    await textarea().click();
    await browser.keys(['Control', 'z']);
    expect(await editorText()).toContain('Phone external 137');
    // Nothing of the draft reached the file.
    await browser.pause(1_500);
    expect(readPage()).toBe('# Index\n\nPhone external 137\n');
  });

  it('overwrites the file with the draft', async () => {
    // browser.keys drops spaces and repeated characters here; insert as typing does.
    await caretToEnd();
    await typeInEditor('\nPhone draft 137');
    writeFileSync(pageFile(), '# Index\n\nPhone external two\n');
    await dialog().waitForDisplayed({ timeout: 15_000 });
    await button('Overwrite').click();
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
    await waitForDisk((c) => !c.includes('Phone external two') && c.includes('Phone draft 137'), 'the draft did not overwrite the file');
  });
});
