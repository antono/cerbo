import { $, browser, expect } from '@wdio/globals';
import { sessionVaultDir } from '../../session.ts';
import { editIndex, git, INDEX_UUID, setCerboIdentity, startClean, waitForChanges } from './vault-git-helpers.ts';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable, expectScrollsToEnd } from '../phone.ts';

// The History tab of the right panel (the commits that changed the open
// page; an opened one offers Preview and Restore, change
// `history-preview-restore`), the Vault info dialog and the About dialog, in
// a git-backed vault.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const text = async (id: string) => ((await byTestId(id).getProperty('textContent')) ?? '').toString();

async function runCommand(query: string, id: string) {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue(`>${query}`);
  const item = $(`.search-modal [data-action="${id}"]`);
  await item.waitForExist({ timeout: 10_000, timeoutMsg: `command mode does not offer ${id}` });
  await item.click();
}

const pageOnDisk = () => readFileSync(join(sessionVaultDir(), 'vault', INDEX_UUID, 'page.md'), 'utf8');
const pageAt = (commit: string) => git('show', `${commit}:vault/${INDEX_UUID}/page.md`);
const texts = (selector: string) =>
  browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => el.textContent ?? ''), selector);
const entryIds = () =>
  browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="history-entry"]')).map((el) => el.getAttribute('data-commit')),
  );

/** Open the History entry of `commit`; answers the entry. */
async function openEntry(commit: string) {
  const entry = $(`[data-testid="history-entry"][data-commit="${commit}"]`);
  await entry.waitForExist({ timeout: 15_000, timeoutMsg: `History does not list ${commit}` });
  if ((await entry.$('.entry-head').getAttribute('aria-expanded')) !== 'true') await entry.$('.entry-head').click();
  await entry.$('[data-testid="history-restore"]').waitForDisplayed({ timeout: 5_000 });
  return entry;
}

/** Wait until History lists HEAD first (it reloads when the status changes). */
async function waitForHeadFirst() {
  const head = git('rev-parse', 'HEAD').trim();
  await browser.waitUntil(async () => (await entryIds())[0] === head, {
    timeout: 15_000,
    timeoutMsg: `History does not list ${head} first: ${JSON.stringify(await entryIds())}`,
  });
}

/** Open the right panel's History tab on a phone, in its sheet. */
async function openPhoneHistory() {
  await $('[data-testid="toolbar-more"]').click();
  const entry = $('.row-menu .menu-item[data-action="panel.right"]');
  await entry.waitForDisplayed({ timeout: 5_000 });
  await entry.click();
  const sheet = byTestId('right-panel-sheet');
  await sheet.waitForDisplayed({ timeout: 5_000 });
  await sheet.$('[data-testid="right-tab-history"]').click();
  await byTestId('history-panel').waitForDisplayed({ timeout: 10_000 });
}

describe('History, Vault info and About', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
    await $('.page-list .page-btn').click();
  });

  it('lists the commits of the open page; an opened one offers Preview and Restore, no diff', async () => {
    editIndex('137 history line');
    await waitForChanges(1);
    git('add', '--all');
    git('commit', '--quiet', '--message=Add the history line', '--message=This line tests the History tab.');
    await waitForChanges(0);

    await browser.keys(['Control', 'Alt', '5']);
    await byTestId('history-panel').waitForDisplayed({ timeout: 10_000 });
    const head = git('rev-parse', 'HEAD').trim();
    const entry = $('[data-testid="history-entry"]:first-child');
    await entry.waitForExist({ timeout: 15_000 });
    expect(await entry.getAttribute('data-commit')).toBe(head);
    expect(((await entry.getProperty('textContent')) ?? '').toString()).toContain('Add the history line');

    await openEntry(head);
    expect(await text('history-body')).toContain('This line tests the History tab.');
    await expect(entry.$('[data-testid="history-preview"]')).toBeDisplayed();
    await expect(byTestId('history-diff')).not.toBeExisting();
  });

  it('previews what a commit changed as a word diff in the main area', async () => {
    const head = git('rev-parse', 'HEAD').trim();
    const entry = await openEntry(head);
    await entry.$('[data-testid="history-preview"]').click();
    const diff = byTestId('object-diff');
    await diff.waitForDisplayed({ timeout: 10_000 });
    expect(await text('object-diff-title')).toContain(head.slice(0, 7));
    expect((await texts('[data-testid="diff-added"]')).join(' ')).toContain('137 history line');
    expect(await texts('[data-testid="diff-removed"]')).toEqual([]);
    await byTestId('object-diff-close').click();
    await diff.waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('restores an older version as a new commit on top', async () => {
    const older = git('rev-parse', 'HEAD').trim();
    editIndex('137 second line');
    await waitForChanges(1);
    git('add', '--all');
    git('commit', '--quiet', '--message=Add a second line');
    await waitForChanges(0);
    const newer = git('rev-parse', 'HEAD').trim();
    await waitForHeadFirst();

    const entry = await openEntry(older);
    await entry.$('[data-testid="history-restore"]').click();
    await browser.waitUntil(() => git('rev-parse', 'HEAD').trim() !== newer, {
      timeout: 15_000,
      timeoutMsg: 'Restore made no commit',
    });
    expect(pageOnDisk()).toBe(pageAt(older));
    expect(git('log', '-1', '--format=%B')).toContain(`Restored from ${older.slice(0, 7)}.`);
    await waitForHeadFirst();
    // The history stays whole.
    const ids = await entryIds();
    expect(ids.indexOf(newer)).toBe(1);
    expect(ids).toContain(older);
    await waitForChanges(0);
  });

  it('asks before Restore replaces uncommitted changes; Cancel changes nothing', async () => {
    const target = (await entryIds())[2]!;
    editIndex('137 uncommitted line');
    await waitForChanges(1);

    let entry = await openEntry(target);
    await entry.$('[data-testid="history-restore"]').click();
    const confirm = byTestId('history-restore-confirm');
    await confirm.waitForDisplayed({ timeout: 10_000 });
    await byTestId('history-restore-cancel').click();
    await confirm.waitForExist({ reverse: true, timeout: 5_000 });
    expect(pageOnDisk()).toContain('137 uncommitted line');

    const head = git('rev-parse', 'HEAD').trim();
    entry = await openEntry(target);
    await entry.$('[data-testid="history-restore"]').click();
    await confirm.waitForDisplayed({ timeout: 10_000 });
    await byTestId('history-restore-confirm-button').click();
    await browser.waitUntil(() => git('rev-parse', 'HEAD').trim() !== head, { timeout: 15_000, timeoutMsg: 'no restore commit' });
    expect(pageOnDisk()).toBe(pageAt(target));
    await waitForChanges(0);
  });

  it('shows the vault path, objects and commit count', async () => {
    await runCommand('vault info', 'vault.info');
    await byTestId('vault-info-dialog').waitForDisplayed({ timeout: 10_000 });
    await byTestId('vault-info-commits').waitForExist({ timeout: 15_000 });
    expect(await text('vault-info-path')).toBe(sessionVaultDir());
    expect(await text('vault-info-commits')).toBe(git('rev-list', '--count', 'HEAD').trim());
    expect(await text('vault-info-objects')).toContain('Notes');
    // Size on disk as one bar with a legend (change `slim-window-toolbar`).
    await expect(byTestId('vault-info-size-bar')).toBeDisplayed();
    const parts = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="vault-info-size-legend"] li')).map((li) => li.getAttribute('data-part')),
    );
    expect(parts).toEqual(expect.arrayContaining(['pages', 'metadata', 'git']));
    expect(await text('vault-info-size-bar')).toBe('');
    expect(await byTestId('vault-info-size-bar').getAttribute('aria-label')).toContain('Page text');
    await browser.keys('Escape');
    await byTestId('vault-info-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('shows the version and the commit of the build', async () => {
    await runCommand('about', 'app.about');
    await byTestId('about-dialog').waitForDisplayed({ timeout: 10_000 });
    await byTestId('about-commit').waitForExist({ timeout: 10_000 });
    expect(await text('about-version-line')).toMatch(/^\d+\.\d+\.\d+/);
    expect(await text('about-commit')).toMatch(/^[0-9a-f]{7}(-dirty)?$/);
    await browser.keys('Escape');
    await byTestId('about-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });

  describe('on a phone', () => {
    before(asPhone);
    after(asDesktop);

    it('History offers Preview and Restore on the screen, and Preview shows the diff', async () => {
      await openPhoneHistory();
      const head = git('rev-parse', 'HEAD').trim();
      await openEntry(head);
      await expectOnScreen(`[data-testid="history-entry"][data-commit="${head}"] [data-testid="history-preview"]`);
      await expectOnScreen(`[data-testid="history-entry"][data-commit="${head}"] [data-testid="history-restore"]`);
      await $(`[data-testid="history-entry"][data-commit="${head}"] [data-testid="history-preview"]`).click();
      // The sheet closes so the diff is seen.
      await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
      await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      await expectOnScreen('[data-testid="object-diff-close"]');
      await expectScrollsToEnd('[data-testid="object-diff-text"]');
      await byTestId('object-diff-close').click();
      await byTestId('object-diff').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('reaches the buttons of the Restore confirmation, also when it is taller than the screen', async () => {
      editIndex('137 phone line');
      await waitForChanges(1);
      await openPhoneHistory();
      const target = (await entryIds())[1]!;
      const head = git('rev-parse', 'HEAD').trim();
      const entry = await openEntry(target);
      await entry.$('[data-testid="history-restore"]').click();
      await byTestId('history-restore-confirm').waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('[data-testid="history-restore-cancel"]');
      await expectOnScreen('[data-testid="history-restore-confirm-button"]');
      const undo = await enlarge('[data-testid="history-restore-body"]');
      try {
        await expectReachable('[data-testid="history-restore-confirm-button"]');
        await byTestId('history-restore-confirm-button').click();
      } finally {
        await undo();
      }
      await browser.waitUntil(() => git('rev-parse', 'HEAD').trim() !== head, { timeout: 15_000, timeoutMsg: 'no restore commit' });
      expect(pageOnDisk()).toBe(pageAt(target));
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
    });

    // The dialogs fit the screen, their body scrolls and Close stays reachable.
    for (const [query, action, id] of [
      ['vault info', 'vault.info', 'vault-info-dialog'],
      ['about', 'app.about', 'about-dialog'],
    ] as const) {
      it(`fits ${id} on the screen with its buttons reachable`, async () => {
        await runCommand(query, action);
        await byTestId(id).waitForDisplayed({ timeout: 10_000 });
        // Wait for the content that makes it tall.
        await byTestId(id === 'about-dialog' ? 'about-commit' : 'vault-info-commits').waitForExist({ timeout: 15_000 });
        await expectOnScreen(`[data-testid="${id}"]`);
        if (id === 'vault-info-dialog') await expectOnScreen('[data-testid="vault-info-size-bar"]');
        await expectScrollsToEnd(`[data-testid="${id}"] .body`);
        await expectOnScreen(`[data-testid="${id}"] .dialog-footer .primary-btn`);
        await byTestId(id).$('.dialog-footer .primary-btn').click();
        await byTestId(id).waitForExist({ reverse: true, timeout: 5_000 });
      });

      // Taller than the screen: the backdrop scrolls, so Close can still be
      // reached.
      it(`reaches the buttons of ${id} when it is taller than the screen`, async () => {
        await runCommand(query, action);
        await byTestId(id).waitForDisplayed({ timeout: 10_000 });
        await byTestId(id === 'about-dialog' ? 'about-commit' : 'vault-info-commits').waitForExist({ timeout: 15_000 });
        const undo = await enlarge(`[data-testid="${id}"]`);
        try {
          const tall = await browser.execute(
            (s) => (document.querySelector(s)?.getBoundingClientRect().bottom ?? 0) > window.innerHeight,
            `[data-testid="${id}"]`,
          );
          expect(tall).toBe(true);
          await expectReachable(`[data-testid="${id}"] .dialog-footer .primary-btn`);
          await byTestId(id).$('.dialog-footer .primary-btn').click();
          await byTestId(id).waitForExist({ reverse: true, timeout: 5_000 });
        } finally {
          await undo();
        }
      });
    }
  });
});
