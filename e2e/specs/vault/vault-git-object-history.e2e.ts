import { $, $$, browser, expect } from '@wdio/globals';
import { appendFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { DATABASE_PAGE_UUID, DATABASE_UUID } from '../../fixtures/database.ts';
import { ATTACHMENTS_PAGE_UUID } from '../../fixtures/attachments.ts';
import { git, indicator, setCerboIdentity, waitForChanges } from './vault-git-helpers.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// History of objects that are not notes (change `object-types-and-diffs`,
// spec `object-types`): a database is diffable, so its entries offer Preview
// (a word diff of each changed file: its schema and its tables) and Restore
// (all its files back as the commit left them); an attachment is not, so its
// entries offer Restore only. The fixtures (`e2e/fixtures/database.ts`,
// `e2e/fixtures/attachments.ts`) hold the database "Library", the page
// "Reading" that links to it, the image "dot.png" and the page "Files".

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const texts = (selector: string) =>
  browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => el.textContent ?? ''), selector);
const entryIds = () =>
  browser.execute(() => Array.from(document.querySelectorAll('[data-testid="history-entry"]')).map((el) => el.getAttribute('data-commit')));

const books = () => join(sessionVaultDir(), 'vault', DATABASE_UUID, 'tables', 'books.csv');
const booksAt = (commit: string) => git('show', `${commit}:vault/${DATABASE_UUID}/tables/books.csv`);

/** Open page `uuid` from the tree and follow its `i`th cerbo: link. */
async function openLinked(page: string, links: number, i: number) {
  const row = $(`.page-list .item.page[data-uuid="${page}"] .page-btn`);
  await row.waitForExist({ timeout: 30_000 });
  await browser.waitUntil(
    async () => {
      if ((await $$('[data-cerbo-link]').length) === links) return true;
      await row.click();
      await browser.pause(500);
      return (await $$('[data-cerbo-link]').length) === links;
    },
    { timeout: 20_000, interval: 250, timeoutMsg: `the page ${page} never showed its links` },
  );
  await browser.execute((n) => document.querySelectorAll<HTMLElement>('[data-cerbo-link]')[n].click(), i);
}

const openDatabase = async () => {
  await openLinked(DATABASE_PAGE_UUID, 1, 0);
  await byTestId('database-viewer').waitForExist({ timeout: 10_000 });
};

/** Show the History tab of the right panel (desktop: Ctrl+Alt+5; phone: its sheet). */
async function showHistory(phone = false) {
  if (phone) {
    await $('[data-testid="toolbar-more"]').click();
    const entry = $('.row-menu .menu-item[data-action="panel.right"]');
    await entry.waitForDisplayed({ timeout: 5_000 });
    await entry.click();
    const sheet = byTestId('right-panel-sheet');
    await sheet.waitForDisplayed({ timeout: 5_000 });
    await sheet.$('[data-testid="right-tab-history"]').click();
  } else if (!(await byTestId('history-panel').isDisplayed())) {
    // The shortcut hides the tab when it already shows.
    await browser.keys(['Control', 'Alt', '5']);
  }
  await byTestId('history-panel').waitForDisplayed({ timeout: 10_000 });
}

async function openEntry(commit: string) {
  const entry = $(`[data-testid="history-entry"][data-commit="${commit}"]`);
  await entry.waitForExist({ timeout: 15_000, timeoutMsg: `History does not list ${commit}` });
  if ((await entry.$('.entry-head').getAttribute('aria-expanded')) !== 'true') await entry.$('.entry-head').click();
  await entry.$('[data-testid="history-restore"]').waitForDisplayed({ timeout: 5_000 });
  return entry;
}

async function waitForHeadFirst() {
  const head = git('rev-parse', 'HEAD').trim();
  await browser.waitUntil(async () => (await entryIds())[0] === head, {
    timeout: 15_000,
    timeoutMsg: `History does not list ${head} first: ${JSON.stringify(await entryIds())}`,
  });
}

/** Add a book on disk and commit it; answers the commit before and the new one. */
async function commitBook(title: string) {
  const before = git('rev-parse', 'HEAD').trim();
  appendFileSync(books(), `b${Date.now()},${title},a1,137,\n`);
  await waitForChanges(1);
  git('add', '--all');
  git('commit', '--quiet', `--message=Add ${title}`);
  await waitForChanges(0);
  return { before, after: git('rev-parse', 'HEAD').trim() };
}

/** Commit what the app's open changed, so the spec starts clean (the fixture has several pages). */
async function startClean() {
  await $(`.page-list .item.page[data-uuid="${DATABASE_PAGE_UUID}"]`).waitForExist({ timeout: 30_000 });
  await indicator().waitForExist({ timeout: 30_000 });
  if (git('status', '--porcelain').trim()) {
    git('add', '--all');
    git('commit', '--quiet', '--message=after open');
  }
  await waitForChanges(0);
}

describe('History of a database and an attachment', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
  });

  it('previews a database commit as a diff of the table it changed', async () => {
    await openDatabase();
    const { after } = await commitBook('Fiasco');
    await showHistory();
    await waitForHeadFirst();
    const entry = await openEntry(after);
    await entry.$('[data-testid="history-preview"]').click();
    const diff = byTestId('object-diff');
    await diff.waitForDisplayed({ timeout: 10_000 });
    expect(await texts('[data-testid="object-diff-file"]')).toHaveLength(1);
    expect(await $('[data-testid="object-diff-file"]').getAttribute('data-path')).toBe('tables/books.csv');
    expect((await texts('[data-testid="diff-added"]')).join(' ')).toContain('Fiasco');
    await expect(byTestId('database-viewer')).not.toExist();
    await byTestId('object-diff-close').click();
    await byTestId('database-viewer').waitForExist({ timeout: 5_000 });
  });

  it('restores a database with all its files as a new commit', async () => {
    const { before: older, after } = await commitBook('Eden');
    await waitForHeadFirst();
    expect((await entryIds())[1]).toBe(older);
    const entry = await openEntry(older);
    await entry.$('[data-testid="history-restore"]').click();
    await browser.waitUntil(() => git('rev-parse', 'HEAD').trim() !== after, { timeout: 15_000, timeoutMsg: 'Restore made no commit' });
    expect(readFileSync(books(), 'utf8')).toBe(booksAt(older));
    expect(readFileSync(books(), 'utf8')).not.toContain('Eden');
    // The viewer shows the database as restored.
    await byTestId('database-viewer').waitForExist({ timeout: 10_000 });
    await browser.waitUntil(async () => !(await texts('[data-testid="database-table"] td')).some((t) => t.includes('Eden')), {
      timeout: 10_000,
      timeoutMsg: 'the viewer still shows the restored-away row',
    });
    await waitForChanges(0);
  });

  it('offers only Restore for an attachment', async () => {
    await openLinked(ATTACHMENTS_PAGE_UUID, 2, 0);
    await byTestId('image-viewer').waitForExist({ timeout: 10_000 });
    await showHistory();
    const first = $('[data-testid="history-entry"]');
    await first.waitForExist({ timeout: 15_000 });
    const entry = await openEntry((await first.getAttribute('data-commit'))!);
    await expect(entry.$('[data-testid="history-restore"]')).toBeDisplayed();
    await expect(entry.$('[data-testid="history-preview"]')).not.toExist();
  });

  describe('on a phone', () => {
    // The tree is out of sight on a phone: the database opens before.
    before(async () => {
      await openDatabase();
      await asPhone();
    });
    after(asDesktop);

    it('previews a database commit and closes the diff', async () => {
      const { after } = await commitBook('Solaris again');
      await showHistory(true);
      await waitForHeadFirst();
      const entry = await openEntry(after);
      const inEntry = `[data-testid="history-entry"][data-commit="${after}"]`;
      await expectOnScreen(`${inEntry} [data-testid="history-preview"]`);
      await expectOnScreen(`${inEntry} [data-testid="history-restore"]`);
      await entry.$('[data-testid="history-preview"]').click();
      await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
      expect((await texts('[data-testid="diff-added"]')).join(' ')).toContain('Solaris again');
      await expectOnScreen('[data-testid="object-diff-close"]');
      await byTestId('object-diff-close').click();
      await byTestId('database-viewer').waitForExist({ timeout: 5_000 });
    });
  });
});
