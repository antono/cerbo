import { $, $$, browser, expect } from '@wdio/globals';
import { createPage } from './new-page-helpers.ts';
import { editorInput, preview } from '../editor-helpers.ts';

// Spec `desktop-window-toolbar` (changes `unify-window-toolbar` and
// `slim-window-toolbar`): no page path in the toolbar, the page entries and
// save dot on ⋯, the control order and accessible names of every control.
//
// WebKitWebDriver reports no rendered text for these elements, so the
// assertions read the DOM (`textContent`, attributes) instead of `getText()`.

const FOLDER_PAGE = 'Toolbar Leaf';
const FOLDER = 'Projects/Toolbar';

const tb = (id: string) => $(`[data-testid="${id}"]`);
const menuItem = (action: string) => $(`.row-menu .menu-item[data-action="${action}"]`);

async function openPageRow(title: string) {
  await browser.waitUntil(
    async () => {
      const clicked = await browser.execute((t) => {
        const li = Array.from(document.querySelectorAll('.page-list .item.page')).find(
          (row) => row.querySelector('.label')?.textContent === t,
        );
        (li?.querySelector('.row-btn') as HTMLButtonElement | null)?.click();
        return !!li;
      }, title);
      if (!clicked) return false;
      return (await browser.execute(() => document.title.split(' — ')[0])) === title;
    },
    { timeout: 10_000, timeoutMsg: `page "${title}" did not open` },
  );
}

describe('window toolbar', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    // A page inside a nested folder: its path must not reach the toolbar.
    await createPage(FOLDER_PAGE, FOLDER);
    await openPageRow(FOLDER_PAGE);
  });

  it('gives every control an accessible name', async () => {
    const unnamed = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="window-toolbar"] button'))
        .filter((b) => !(b.getAttribute('aria-label') ?? b.textContent ?? '').trim())
        .map((b) => b.outerHTML.slice(0, 120)),
    );
    expect(unnamed).toEqual([]);
    await expect(tb('toolbar-close')).toHaveAttribute('aria-label', 'Quit Cerbo');
    // The New menu (spec `object-creation`); Ctrl+N still makes a page.
    await expect(tb('toolbar-new')).toHaveAttribute('aria-label', 'New');
    await expect(tb('toolbar-new')).toHaveAttribute('aria-haspopup', 'menu');
  });

  it('shows no page path or title, and keeps the controls in order', async () => {
    for (const gone of ['toolbar-path', 'toolbar-page-menu', 'toolbar-segment', 'toolbar-object-type']) {
      await expect(tb(gone)).not.toExist();
    }
    expect(await browser.execute(() => document.querySelector('[data-testid="window-toolbar"]')!.textContent)).not.toContain(FOLDER_PAGE);
    expect(await browser.execute(() => document.title)).toMatch(new RegExp(`^${FOLDER_PAGE} — `));
    const order = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="window-toolbar"] [data-testid]')).map((e) => e.getAttribute('data-testid')),
    );
    const want = ['toolbar-vault', 'toolbar-left-panel', 'toolbar-new', 'toolbar-back', 'toolbar-forward', 'toolbar-search', 'toolbar-right-panel', 'toolbar-more', 'toolbar-close'];
    expect(order.filter((id) => want.includes(id!))).toEqual(want);
  });

  it('search is an icon button', async () => {
    const box = await tb('toolbar-search').getSize();
    expect(box.width).toBeLessThanOrEqual(48);
    await tb('toolbar-search').click();
    await $('.search-input').waitForDisplayed({ timeout: 5_000 });
    await browser.keys('Escape');
  });

  it('renames the page from the ⋯ menu, whose page entries come first', async () => {
    await tb('toolbar-more').click();
    await menuItem('page.rename').waitForDisplayed({ timeout: 5_000 });
    const items = await $$('.row-menu .menu-item').map((i) => i.getAttribute('data-action'));
    expect(items.slice(0, 5)).toEqual(['page.rename', 'page.move', 'page.copyLink', 'page.reveal', 'page.delete']);
    expect(items).not.toContain('git.sync');
    await menuItem('page.rename').click();
    const input = $('#rename-title');
    await input.waitForDisplayed({ timeout: 10_000 });
    await expect(input).toHaveValue(FOLDER_PAGE);
    await browser.keys('Escape');
    await input.waitForExist({ reverse: true, timeout: 10_000 });
  });

  it('floats the edit/preview toggle at the bottom right of the editor, not in the toolbar', async () => {
    expect(await $('.window-toolbar [data-testid="floating-mode"]').isExisting()).toBe(false);
    const toggle = tb('floating-mode');
    await expect(toggle).toBeDisplayed();
    const box = await browser.execute(() => {
      const r = (s: string) => document.querySelector(s)!.getBoundingClientRect();
      const t = r('[data-testid="floating-mode"]');
      const e = r('.editor-wrap');
      return { right: e.right - t.right < 40 && t.right <= e.right, bottom: e.bottom - t.bottom < 40 && t.bottom <= e.bottom };
    });
    expect(box).toEqual({ right: true, bottom: true });
    const before = await toggle.getAttribute('data-mode');
    await toggle.click();
    await expect(toggle).not.toHaveAttribute('data-mode', before!);
    await toggle.click();
    await expect(toggle).toHaveAttribute('data-mode', before!);
  });

  it('shows the save dot while an edit is unsaved', async () => {
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
    if ((await tb('floating-mode').getAttribute('data-mode')) !== 'write') await tb('floating-mode').click();
    const textarea = editorInput();
    await textarea.waitForDisplayed({ timeout: 10_000 });
    await textarea.click();
    await browser.keys(['End', ' ', '1', '3', '7']);
    await tb('toolbar-save-dot').waitForExist({ timeout: 5_000 });
    await tb('toolbar-save-dot').waitForExist({ reverse: true, timeout: 10_000 });
    expect(await $('.save-indicator').isExisting()).toBe(false);
    await tb('floating-mode').click();
    await preview().waitForExist({ timeout: 10_000 });
  });

  it('toggles both panels and shows them pressed', async () => {
    const left = tb('toolbar-left-panel');
    await expect(left).toHaveAttribute('aria-pressed', 'true');
    await left.click();
    await $('.page-list').waitForExist({ reverse: true, timeout: 5_000 });
    await expect(left).toHaveAttribute('aria-pressed', 'false');
    await left.click();
    await $('.page-list').waitForExist({ timeout: 5_000 });

    const right = tb('toolbar-right-panel');
    const shown = (await right.getAttribute('aria-pressed')) === 'true';
    await right.click();
    await $('.right-panels').waitForExist({ reverse: shown, timeout: 5_000 });
    await right.click();
    await $('.right-panels').waitForExist({ reverse: !shown, timeout: 5_000 });
  });

  it('names the target theme in the ⋯ menu and flips it', async () => {
    const dark = await browser.execute(() => document.documentElement.classList.contains('dark'));
    await tb('toolbar-more').click();
    const theme = menuItem('theme.toggle');
    await theme.waitForDisplayed({ timeout: 5_000 });
    await expect(theme.$('.menu-label')).toHaveElementProperty('textContent', dark ? 'Light theme' : 'Dark theme');
    await theme.click();
    await theme.waitForExist({ reverse: true, timeout: 5_000 });

    await tb('toolbar-more').click();
    await menuItem('theme.toggle').waitForDisplayed({ timeout: 5_000 });
    await expect(menuItem('theme.toggle').$('.menu-label')).toHaveElementProperty(
      'textContent',
      dark ? 'Dark theme' : 'Light theme',
    );
    // Put the theme back.
    await menuItem('theme.toggle').click();
  });

  it('asks before quitting from the ⋯ menu and from the close button', async () => {
    await tb('toolbar-more').click();
    await menuItem('app.quit').waitForDisplayed({ timeout: 5_000 });
    await menuItem('app.quit').click();
    const dialog = $('.confirm-modal');
    await dialog.waitForDisplayed({ timeout: 5_000 });
    await dialog.$('.btn-ghost').click();
    await dialog.waitForExist({ reverse: true, timeout: 5_000 });

    await tb('toolbar-close').click();
    await dialog.waitForDisplayed({ timeout: 5_000 });
    await dialog.$('.btn-ghost').click();
    await dialog.waitForExist({ reverse: true, timeout: 5_000 });
  });
});
