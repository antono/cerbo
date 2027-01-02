import { $, browser, expect } from '@wdio/globals';
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { editIndex, git, INDEX_UUID, setCerboIdentity, startClean, waitForChanges } from './vault-git-helpers.ts';
import { createPage } from './new-page-helpers.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable, expectScrollsToEnd } from '../phone.ts';

// The vault history and the trash (change `add-vault-history`; specs
// `vault-history-view` and `trash-view`): two buttons next to the git
// indicator, each showing its view in the main area. The history lists the
// uncommitted objects (View diff, Discard changes) over the commits (an
// opened one lists its objects with Preview); the trash lists the deleted
// objects (Restore) and empties itself after a confirmation.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const texts = (selector: string) =>
  browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => el.textContent ?? ''), selector);
const attrs = (selector: string, name: string) =>
  browser.execute((sel, n) => Array.from(document.querySelectorAll(sel)).map((el) => el.getAttribute(n)), selector, name);

/** The text of the first element matching `selector` (WebDriver's getText reads clipped text as empty). */
const textOf = async (selector: string) => ((await $(selector).getProperty('textContent')) ?? '').toString().trim();

/** Commit what is changed on disk, so the next test starts clean. */
async function commitLeftovers() {
  if (git('status', '--porcelain').trim()) {
    git('add', '--all');
    git('commit', '--quiet', '--message=leftovers');
  }
  await waitForChanges(0);
}

const indexFile = () => join(sessionVaultDir(), 'vault', INDEX_UUID, 'page.md');
const indexAtHead = () => git('show', `HEAD:vault/${INDEX_UUID}/page.md`);
const head = () => git('rev-parse', 'HEAD').trim();
const trashEntries = () => {
  const dir = join(sessionVaultDir(), 'trash');
  return existsSync(dir) ? readdirSync(dir).filter((name) => /^\d{8}T/.test(name)) : [];
};
const treeTitles = () => texts('.page-list .item.page .label');
const uncommitted = (uuid: string) => `[data-testid="vault-history-object"][data-uuid="${uuid}"]`;
const commitRow = (commit: string) => `[data-testid="vault-history-commit"][data-commit="${commit}"]`;

async function openHistory() {
  if (!(await byTestId('vault-history').isExisting())) await byTestId('vault-history-button').click();
  await byTestId('vault-history').waitForDisplayed({ timeout: 10_000 });
}

async function openTrash() {
  if (!(await byTestId('trash-view').isExisting())) await byTestId('trash-button').click();
  await byTestId('trash-view').waitForDisplayed({ timeout: 10_000 });
}

async function closeViews() {
  for (const id of ['object-diff-close', 'vault-history-close', 'trash-close']) {
    if (await byTestId(id).isExisting()) await byTestId(id).click();
  }
  await byTestId('vault-history').waitForExist({ reverse: true, timeout: 5_000 });
  await byTestId('trash-view').waitForExist({ reverse: true, timeout: 5_000 });
}

/** Wait until the Trash button counts `count` objects (it shows no number for none). */
async function waitForTrashCount(count: number) {
  await browser.waitUntil(
    async () => {
      await browser.execute(() => window.dispatchEvent(new Event('focus')));
      return (await byTestId('trash-button').getAttribute('data-count')) === String(count);
    },
    { timeout: 20_000, interval: 500, timeoutMsg: `the Trash button never counted ${count}` },
  );
}

/** Move the Index page to the trash on disk, as `cerbo page delete` does. */
function trashIndexOnDisk(): string {
  const entry = `${new Date().toISOString().replace(/[-:]/g, '').replace(/\.(\d{3})Z$/, '.$1000Z')}-${INDEX_UUID}`;
  mkdirSync(join(sessionVaultDir(), 'trash'), { recursive: true });
  renameSync(join(sessionVaultDir(), 'vault', INDEX_UUID), join(sessionVaultDir(), 'trash', entry));
  return entry;
}

/** The uuid of the uncommitted object titled `title` in the history. */
async function uncommittedUuid(title: string): Promise<string> {
  let uuid: string | null = null;
  await browser.waitUntil(
    async () => {
      uuid = await browser.execute((t) => {
        const rows = Array.from(document.querySelectorAll('[data-testid="vault-history-object"]'));
        const row = rows.find((r) => r.querySelector('[data-testid="object-row-title"]')?.textContent === t);
        return row?.getAttribute('data-uuid') ?? null;
      }, title);
      return uuid !== null;
    },
    { timeout: 15_000, timeoutMsg: `the history lists no uncommitted "${title}"` },
  );
  return uuid!;
}

async function discard(uuid: string, answer: 'yes' | 'cancel') {
  await $(`${uncommitted(uuid)} [data-testid="vault-history-discard"]`).click();
  await byTestId('vault-history-discard-confirm').waitForDisplayed({ timeout: 10_000 });
  await byTestId(`vault-history-discard-${answer}`).click();
  await byTestId('vault-history-discard-confirm').waitForExist({ reverse: true, timeout: 10_000 });
}

describe('Vault history and trash', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
  });

  afterEach(async function () {
    if (this.currentTest?.state !== 'failed') return;
    const error = byTestId('trash-error');
    if (await error.isExisting()) console.log(`[vault-history] the trash view says: ${await error.getText()}`);
    await closeViews().catch(() => {});
    // Put the vault back to its last commit, so one failure stays one failure.
    git('reset', '--quiet', '--hard');
    git('clean', '--quiet', '-d', '--force');
    await waitForChanges(0).catch(() => {});
  });

  it('opens the vault history from the toolbar and closes it', async () => {
    await expect(byTestId('vault-history-button')).toBeDisplayed();
    await openHistory();
    await expect(byTestId('vault-history-clean')).toBeDisplayed();
    await browser.waitUntil(async () => (await attrs('[data-testid="vault-history-commit"]', 'data-commit'))[0] === head(), {
      timeout: 15_000,
      timeoutMsg: 'the history does not list HEAD first',
    });
    await expect(byTestId('floating-mode')).not.toExist();
    await byTestId('vault-history-close').click();
    await byTestId('vault-history').waitForExist({ reverse: true, timeout: 5_000 });
    await expect(byTestId('floating-mode')).toExist();
    // The button toggles.
    await byTestId('vault-history-button').click();
    await byTestId('vault-history').waitForDisplayed({ timeout: 5_000 });
    await byTestId('vault-history-button').click();
    await byTestId('vault-history').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('shows the diff of an uncommitted edit and comes back to the history', async () => {
    editIndex('scribble one');
    await waitForChanges(1);
    await openHistory();
    const row = $(uncommitted(INDEX_UUID));
    await row.waitForDisplayed({ timeout: 15_000 });
    expect(await row.getAttribute('data-changes')).toContain('edited');
    await row.$('[data-testid="vault-history-diff"]').click();
    await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
    expect((await texts('[data-testid="diff-added"]')).join(' ')).toContain('scribble one');
    expect(await textOf('[data-testid="object-diff-title"]')).toContain('Uncommitted changes');
    await byTestId('object-diff-close').click();
    await byTestId('vault-history').waitForDisplayed({ timeout: 5_000 });
  });

  it('discards an edit only after a yes, and makes no commit', async () => {
    const before = head();
    await openHistory();
    await discard(INDEX_UUID, 'cancel');
    expect(readFileSync(indexFile(), 'utf8')).toContain('scribble one');
    await expect($(uncommitted(INDEX_UUID))).toExist();

    await discard(INDEX_UUID, 'yes');
    await browser.waitUntil(() => readFileSync(indexFile(), 'utf8') === indexAtHead(), {
      timeout: 15_000,
      timeoutMsg: 'the page did not go back to the last commit',
    });
    await byTestId('vault-history-clean').waitForDisplayed({ timeout: 15_000 });
    expect(head()).toBe(before);
    expect(git('status', '--porcelain').trim()).toBe('');
    // The editor shows the committed text again.
    await byTestId('vault-history-close').click();
    await browser.waitUntil(async () => !(await textOf('.editor-wrap')).includes('scribble one'), {
      timeout: 10_000,
      timeoutMsg: 'the editor still shows the discarded edit',
    });
  });

  it('keeps the trash open when it is opened while a discard still runs', async () => {
    editIndex('scribble two');
    await waitForChanges(1);
    await openHistory();
    await $(`${uncommitted(INDEX_UUID)} [data-testid="vault-history-discard"]`).click();
    await byTestId('vault-history-discard-confirm').waitForDisplayed({ timeout: 10_000 });
    // The lists are read again after the discard: open the trash right then.
    await browser.execute(() => {
      const press = (id: string) => (document.querySelector(`[data-testid="${id}"]`) as HTMLElement).click();
      const real = window.fetch;
      window.fetch = (...args) => {
        if (String(args[0]).endsWith('/page_list')) {
          window.fetch = real;
          document.documentElement.dataset.trashPressed = 'true';
          press('trash-button');
        }
        return real.apply(window, args);
      };
      press('vault-history-discard-yes');
    });
    await $('html[data-trash-pressed]').waitForExist({ timeout: 15_000, timeoutMsg: 'the page list was not read again' });
    await browser.waitUntil(() => readFileSync(indexFile(), 'utf8') === indexAtHead(), { timeout: 15_000 });
    await waitForChanges(0);
    await browser.pause(500);
    await expect(byTestId('trash-view')).toBeDisplayed();
    await expect(byTestId('vault-history')).not.toExist();
    await closeViews();
  });

  it('lists commits newest first and previews an object of an opened commit', async () => {
    const older = head();
    editIndex('second version');
    await waitForChanges(1);
    git('add', '--all');
    git('commit', '--quiet', '--message=Second version');
    await waitForChanges(0);
    const newer = head();
    await openHistory();
    await browser.waitUntil(async () => (await attrs('[data-testid="vault-history-commit"]', 'data-commit'))[0] === newer, {
      timeout: 15_000,
      timeoutMsg: 'the new commit does not head the list',
    });
    const ids = await attrs('[data-testid="vault-history-commit"]', 'data-commit');
    expect(ids.indexOf(older)).toBe(1);
    expect(await textOf(`${commitRow(newer)} [data-testid="vault-history-subject"]`)).toBe('Second version');

    await $(`${commitRow(newer)} .entry-head`).click();
    const object = $(`${commitRow(newer)} [data-testid="vault-history-commit-object"][data-uuid="${INDEX_UUID}"]`);
    await object.waitForDisplayed({ timeout: 10_000 });
    await object.$('[data-testid="vault-history-preview"]').click();
    await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
    expect((await texts('[data-testid="diff-added"]')).join(' ')).toContain('second version');
    await byTestId('object-diff-close').click();
    // Back in the history, with the same commit open.
    await byTestId('vault-history').waitForDisplayed({ timeout: 5_000 });
    expect(await $(`${commitRow(newer)} .entry-head`).getAttribute('aria-expanded')).toBe('true');
    await object.waitForDisplayed({ timeout: 10_000 });
    await expect(object.$('[data-testid="vault-history-restore"]')).not.toExist();

    // The title opens the object.
    await object.$('[data-testid="object-row-open"]').click();
    await byTestId('vault-history').waitForExist({ reverse: true, timeout: 5_000 });
    await expect(byTestId('floating-mode')).toExist();
  });

  it('discards a new object into the trash, and the trash restores it', async () => {
    // A new page may change the sidebar's layout object too: the row is what counts.
    await createPage('Draft idea');
    await openHistory();
    const draft = await uncommittedUuid('Draft idea');
    expect(await $(uncommitted(draft)).getAttribute('data-changes')).toContain('created');
    await $(`${uncommitted(draft)} [data-testid="vault-history-discard"]`).click();
    await byTestId('vault-history-discard-confirm').waitForDisplayed({ timeout: 10_000 });
    expect(await textOf('[data-testid="vault-history-discard-text"]')).toContain('moved to the trash');
    await byTestId('vault-history-discard-yes').click();
    await waitForTrashCount(1);
    await expect(byTestId('trash-count')).toBeDisplayed();
    // The trash count can update before the page list reloads its tree.
    await browser.waitUntil(async () => !(await treeTitles()).includes('Draft idea'), {
      timeout: 10_000,
      timeoutMsg: 'the discarded page is still in the tree',
    });
    expect(existsSync(join(sessionVaultDir(), 'vault', draft))).toBe(false);

    // The trash replaces the history in the main area.
    await openTrash();
    await expect(byTestId('vault-history')).not.toExist();
    const entry = $(`[data-testid="trash-entry"][data-uuid="${draft}"]`);
    await entry.waitForDisplayed({ timeout: 10_000 });
    expect(await textOf(`[data-testid="trash-entry"][data-uuid="${draft}"] [data-testid="object-row-title"]`)).toBe('Draft idea');
    await entry.$('[data-testid="trash-restore"]').click();
    await waitForTrashCount(0);
    await expect(byTestId('trash-count')).not.toExist();
    await byTestId('trash-empty-state').waitForDisplayed({ timeout: 10_000 });
    await expect(byTestId('trash-empty')).not.toExist();
    await browser.waitUntil(async () => (await treeTitles()).includes('Draft idea'), { timeout: 10_000, timeoutMsg: 'the restored page is not in the tree' });
    expect(existsSync(join(sessionVaultDir(), 'vault', draft))).toBe(true);
    await byTestId('trash-close').click();
    await byTestId('trash-view').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('empties the trash only after a yes', async () => {
    await openHistory();
    const draft = await uncommittedUuid('Draft idea');
    await discard(draft, 'yes');
    await waitForTrashCount(1);
    await openTrash();
    await byTestId('trash-empty').click();
    await byTestId('trash-empty-confirm').waitForDisplayed({ timeout: 10_000 });
    expect(await textOf('[data-testid="trash-empty-text"]')).toContain('1 object');
    expect(await textOf('[data-testid="trash-empty-text"]')).toContain("vault's history");
    await byTestId('trash-empty-cancel').click();
    await byTestId('trash-empty-confirm').waitForExist({ reverse: true, timeout: 5_000 });
    expect(trashEntries()).toHaveLength(1);
    await expect($(`[data-testid="trash-entry"][data-uuid="${draft}"]`)).toExist();

    await byTestId('trash-empty').click();
    await byTestId('trash-empty-confirm').waitForDisplayed({ timeout: 10_000 });
    await byTestId('trash-empty-yes').click();
    await byTestId('trash-empty-state').waitForDisplayed({ timeout: 10_000 });
    await waitForTrashCount(0);
    expect(trashEntries()).toHaveLength(0);
    await byTestId('trash-close').click();
    await commitLeftovers();
  });

  it('brings a trashed object back when its changes are discarded', async () => {
    trashIndexOnDisk();
    await waitForChanges(1);
    await waitForTrashCount(1);
    await openHistory();
    const row = $(uncommitted(INDEX_UUID));
    await row.waitForDisplayed({ timeout: 15_000 });
    await browser.waitUntil(async () => ((await row.getAttribute('data-changes')) ?? '').includes('trashed'), { timeout: 10_000 });
    await discard(INDEX_UUID, 'yes');
    await browser.waitUntil(() => existsSync(indexFile()) && readFileSync(indexFile(), 'utf8') === indexAtHead(), {
      timeout: 15_000,
      timeoutMsg: 'the trashed page did not come back',
    });
    await waitForChanges(0);
    await waitForTrashCount(0);
    await browser.waitUntil(async () => (await treeTitles()).includes('Index'), { timeout: 10_000, timeoutMsg: 'Index is not in the tree again' });
    await byTestId('vault-history-close').click();
  });

  describe('on a phone', () => {
    before(async () => {
      await closeViews();
      await asPhone();
    });
    after(async () => {
      await closeViews();
      await asDesktop();
    });

    it('reaches the history, its rows and the discard confirmation', async () => {
      await expectOnScreen('[data-testid="vault-history-button"]');
      await expectOnScreen('[data-testid="trash-button"]');
      editIndex('phone scribble');
      await waitForChanges(1);
      await openHistory();
      await expectOnScreen('[data-testid="vault-history-close"]');
      const row = uncommitted(INDEX_UUID);
      await $(row).waitForDisplayed({ timeout: 15_000 });
      await expectReachable(`${row} [data-testid="vault-history-diff"]`);
      await expectReachable(`${row} [data-testid="vault-history-discard"]`);

      // The diff covers the view and closes back to it.
      await $(`${row} [data-testid="vault-history-diff"]`).click();
      await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('[data-testid="object-diff-close"]');
      await byTestId('object-diff-close').click();
      await byTestId('vault-history').waitForDisplayed({ timeout: 5_000 });

      // An opened commit: its objects and their Preview.
      const first = (await attrs('[data-testid="vault-history-commit"]', 'data-commit'))[0]!;
      await expectReachable(`${commitRow(first)} .entry-head`);
      await $(`${commitRow(first)} .entry-head`).click();
      await $(`${commitRow(first)} [data-testid="vault-history-commit-object"]`).waitForExist({ timeout: 10_000 });
      await expectReachable(`${commitRow(first)} [data-testid="vault-history-preview"]`);
      await expectScrollsToEnd('[data-testid="vault-history-scroll"]');

      // The confirmation, also when it is taller than the screen.
      await expectReachable(`${row} [data-testid="vault-history-discard"]`);
      await $(`${row} [data-testid="vault-history-discard"]`).click();
      await byTestId('vault-history-discard-confirm').waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('[data-testid="vault-history-discard-cancel"]');
      await expectOnScreen('[data-testid="vault-history-discard-yes"]');
      const undo = await enlarge('[data-testid="vault-history-discard-body"]');
      try {
        await expectReachable('[data-testid="vault-history-discard-yes"]');
        await byTestId('vault-history-discard-yes').click();
      } finally {
        await undo();
      }
      await byTestId('vault-history-clean').waitForDisplayed({ timeout: 15_000 });
      expect(readFileSync(indexFile(), 'utf8')).toBe(indexAtHead());
      await byTestId('vault-history-close').click();
    });

    it('reaches the trash, Restore and the Empty trash confirmation', async () => {
      trashIndexOnDisk();
      await waitForTrashCount(1);
      await expectOnScreen('[data-testid="trash-count"]');
      await openTrash();
      await expectOnScreen('[data-testid="trash-close"]');
      await expectOnScreen('[data-testid="trash-empty"]');
      await expectReachable(`[data-testid="trash-entry"][data-uuid="${INDEX_UUID}"] [data-testid="trash-restore"]`);
      await expectScrollsToEnd('[data-testid="trash-scroll"]');

      await byTestId('trash-empty').click();
      await byTestId('trash-empty-confirm').waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('[data-testid="trash-empty-yes"]');
      const undo = await enlarge('[data-testid="trash-empty-body"]');
      try {
        await expectReachable('[data-testid="trash-empty-yes"]');
        await expectReachable('[data-testid="trash-empty-cancel"]');
        await byTestId('trash-empty-cancel').click();
      } finally {
        await undo();
      }
      await byTestId('trash-empty-confirm').waitForExist({ reverse: true, timeout: 5_000 });

      await $(`[data-testid="trash-entry"][data-uuid="${INDEX_UUID}"] [data-testid="trash-restore"]`).click();
      await waitForTrashCount(0);
      await browser.waitUntil(() => existsSync(indexFile()), { timeout: 10_000, timeoutMsg: 'Index did not come back' });
      await byTestId('trash-close').click();
    });
  });
});
