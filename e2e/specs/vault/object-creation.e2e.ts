import { $, browser, expect } from '@wdio/globals';
import { createPage } from './new-page-helpers.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable, waitForSettled } from '../phone.ts';

// Spec `object-creation` (change `add-object-creation`, task 3.4): one New
// menu for every object kind, the same kinds in the sidebar's Add menu, New
// inside a folder, "New <kind>" commands, a view made without a dialog and
// then renamed and deleted from the view switcher, on desktop and phone.
//
// WebKitWebDriver reports no rendered text for these elements, so the
// assertions read the DOM (`textContent`, attributes) instead of `getText()`.

const FOLDER = 'projects/2026';
const tb = (id: string) => $(`[data-testid="${id}"]`);
const kindItem = (kind: string) => $(`.row-menu .menu-item[data-action="new:${kind}"]`);

/** The `new:<kind>` entries of the open row menu, in order. */
function menuKinds(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('.row-menu .menu-item'))
      .map((b) => b.getAttribute('data-action') ?? '')
      .filter((a) => a.startsWith('new:'))
      .map((a) => a.slice(4)),
  );
}

async function waitForMenu() {
  await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
}

async function closeMenu() {
  await browser.keys('Escape');
  await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
}

/** Right-click at the centre of `selector`. */
async function rightClick(selector: string) {
  const p = await browser.execute((s) => {
    const r = document.querySelector(s)!.getBoundingClientRect();
    return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
  }, selector);
  await browser.action('pointer').move({ origin: 'viewport', ...p }).down({ button: 2 }).up({ button: 2 }).perform();
}

/** The vault's view titles, as the view switcher lists them (`view_list`). */
function viewTitles(): Promise<string[]> {
  return browser.execute(async () => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string) => Promise<unknown> } }).__TAURI_INTERNALS__;
    return ((await t.invoke('view_list')) as { title: string }[]).map((v) => v.title);
  });
}

/** The title the view switcher shows. */
function shownView(): Promise<string> {
  return browser.execute(() => document.querySelector('[data-testid="view-switcher-select"]')?.textContent?.trim() ?? '');
}

async function expectShownView(title: string) {
  await browser.waitUntil(async () => (await shownView()) === title, {
    timeout: 10_000,
    timeoutMsg: `the view switcher shows "${await shownView()}", expected "${title}"`,
  });
}

/** Type `text` over the selection, as typing does (`browser.keys` drops repeated letters). */
async function typeOver(text: string) {
  await browser.execute((t) => document.execCommand('insertText', false, t), text);
}

async function renameDialogShowsSelected(title: string) {
  const input = $('[data-testid="rename-view-input"]');
  await input.waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(
    () =>
      browser.execute((t) => {
        const el = document.activeElement as HTMLInputElement | null;
        return el?.dataset.testid === 'rename-view-input' && el.value.slice(el.selectionStart ?? 0, el.selectionEnd ?? 0) === t;
      }, title),
    { timeout: 10_000, timeoutMsg: `"${title}" is not selected in the rename dialog` },
  );
}

describe('object creation', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await asDesktop();
    // A folder to create in.
    await createPage('Seed', FOLDER);
  });

  it('lists Page, View, Database, Canvas and Folder in the toolbar New menu', async () => {
    await tb('toolbar-new').click();
    await waitForMenu();
    expect(await menuKinds()).toEqual(['page', 'view', 'database', 'canvas', 'folder']);
    await closeMenu();
  });

  it('lists the same kinds in the Add menu of empty sidebar space', async () => {
    await rightClick('.page-list .root-drop');
    await waitForMenu();
    expect(await menuKinds()).toEqual(['page', 'view', 'database', 'canvas', 'folder']);
    await closeMenu();
  });

  it('makes a page inside a folder from its row menu, and offers no view there', async () => {
    await rightClick(`.page-list .item.folder[data-path="${FOLDER}"] .row-btn`);
    await waitForMenu();
    expect(await menuKinds()).toEqual(['page', 'database', 'canvas', 'folder']);
    await kindItem('page').click();
    await browser.waitUntil(
      () =>
        browser.execute(
          (p) =>
            Array.from(document.querySelectorAll(`.page-list .item.page[data-path="${p}"] .label`)).some(
              (l) => l.textContent === 'Untitled',
            ),
          FOLDER,
        ),
      { timeout: 10_000, timeoutMsg: `no "Untitled" page appeared in ${FOLDER}` },
    );
    await browser.keys('Escape');
  });

  it('asks for a folder name and makes nothing until it is confirmed', async () => {
    await tb('toolbar-new').click();
    await waitForMenu();
    await kindItem('folder').click();
    const input = $('#new-folder-path');
    await input.waitForDisplayed({ timeout: 10_000 });
    await browser.keys('Escape');
    await input.waitForExist({ reverse: true, timeout: 5_000 });
    expect(await $('.page-list .item.folder[data-path=""]').isExisting()).toBe(false);
  });

  it('makes an "Untitled view", shows it and lets it be named at once', async () => {
    await tb('toolbar-new').click();
    await waitForMenu();
    await kindItem('view').click();
    await renameDialogShowsSelected('Untitled view');
    await typeOver('Reading');
    await browser.keys('Enter');
    await $('[data-testid="rename-view-dialog"]').waitForExist({ reverse: true, timeout: 10_000 });
    await expectShownView('Reading');
    await expect(tb('view-menu')).toHaveAttribute('aria-label', 'View menu: Reading');
    expect(await viewTitles()).toContain('Reading');
  });

  it('makes a view from the "New view" command', async () => {
    await browser.keys(['Control', 'Shift', 'p']);
    await $('.search-modal .search-input').waitForDisplayed({ timeout: 10_000 });
    await browser.keys('new view'.split(''));
    await browser.waitUntil(
      () => browser.execute(() => document.querySelector('.search-modal .command-item.selected')?.getAttribute('data-action')),
      { timeout: 10_000, timeoutMsg: 'no command selected' },
    ).then((id) => expect(id).toBe('object.new.view'));
    await browser.keys('Enter');
    await renameDialogShowsSelected('Untitled view');
    await browser.keys('Escape');
    await $('[data-testid="rename-view-dialog"]').waitForExist({ reverse: true, timeout: 10_000 });
    await expect(tb('view-menu')).toHaveAttribute('aria-label', 'View menu: Untitled view');
  });

  it('renames and deletes a view from the view menu', async () => {
    await tb('view-menu').click();
    await waitForMenu();
    await $('.row-menu .menu-item[data-action="view.rename"]').click();
    await renameDialogShowsSelected('Untitled view');
    await typeOver('Scratch');
    await $('[data-testid="rename-view-confirm"]').click();
    await $('[data-testid="rename-view-dialog"]').waitForExist({ reverse: true, timeout: 10_000 });
    await expectShownView('Scratch');
    await expect(tb('view-menu')).toHaveAttribute('aria-label', 'View menu: Scratch');

    await tb('view-menu').click();
    await waitForMenu();
    await $('.row-menu .menu-item[data-action="view.delete"]').click();
    const confirm = $('.confirm-modal .btn-danger');
    await confirm.waitForDisplayed({ timeout: 10_000 });
    await confirm.click();
    await confirm.waitForExist({ reverse: true, timeout: 10_000 });
    // Back on "All notes", which has no view menu.
    await tb('view-menu').waitForExist({ reverse: true, timeout: 10_000 });
    await expectShownView('All notes');
    const titles = await viewTitles();
    expect(titles).not.toContain('Scratch');
    expect(titles).toContain('Reading');
  });

  it('keeps Ctrl+N making a page and nothing else', async () => {
    await createPage('Made by Ctrl N');
    expect(await $('.row-menu').isExisting()).toBe(false);
    expect(await $('[data-testid="rename-view-dialog"]').isExisting()).toBe(false);
  });

  describe('on a phone', () => {
    before(async () => {
      await asPhone();
    });
    after(async () => {
      await asDesktop();
    });

    it('reaches the New menu and every kind in it from the drawer', async () => {
      await tb('toolbar-left-panel').click();
      await waitForSettled('[data-testid="tree-drawer"]');
      await tb('drawer-new').click();
      await waitForMenu();
      expect(await menuKinds()).toEqual(['page', 'view', 'database', 'canvas', 'folder']);
      for (const kind of ['page', 'view', 'database', 'canvas', 'folder']) {
        await expectOnScreen(`.row-menu .menu-item[data-action="new:${kind}"]`);
      }
    });

    it('reaches the folder dialog buttons, also when the dialog is taller than the screen', async () => {
      await kindItem('folder').click();
      await $('#new-folder-path').waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('.dialog-modal .primary-btn');
      const undo = await enlarge('.dialog-modal');
      try {
        await expectReachable('.dialog-modal .primary-btn');
      } finally {
        await undo();
      }
      await browser.keys('Escape');
      await $('#new-folder-path').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('reaches the rename dialog of a new view', async () => {
      if (!(await $('[data-testid="tree-drawer"]').isExisting())) {
        await tb('toolbar-left-panel').click();
        await $('[data-testid="tree-drawer"]').waitForDisplayed({ timeout: 5_000 });
      }
      await tb('drawer-new').click();
      await waitForMenu();
      await kindItem('view').click();
      await renameDialogShowsSelected('Untitled view');
      await expectOnScreen('[data-testid="rename-view-confirm"]');
      const undo = await enlarge('[data-testid="rename-view-dialog"]');
      try {
        await expectReachable('[data-testid="rename-view-confirm"]');
      } finally {
        await undo();
      }
      await browser.keys('Escape');
      await $('[data-testid="rename-view-dialog"]').waitForExist({ reverse: true, timeout: 10_000 });
    });
  });
});
