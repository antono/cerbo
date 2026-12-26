import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, expectOnScreen, waitForSettled } from '../phone.ts';
import { createPage } from './new-page-helpers.ts';

// A view that lists a page by hand is one of its backlinks (change
// `views-in-backlinks`): the Links panel shows it with the view icon, and a
// click shows the view in the sidebar while the page stays open.

const PAGE = 'Listed Page';
const OTHER = 'Unlisted Page';
const VIEW = 'Work view';

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const openedTitle = () => browser.execute(() => document.title.split(' — ')[0].trim());
const viewEntry = '[data-testid="backlinks-section"] [data-testid="backlink-view"]';

function rowUuid(title: string): Promise<string> {
  return browser.execute(
    (t) =>
      Array.from(document.querySelectorAll('.page-list .item.page'))
        .find((row) => row.querySelector('.label')?.textContent === t)
        ?.getAttribute('data-uuid') ?? '',
    title,
  );
}

async function openRow(title: string): Promise<void> {
  const uuid = await rowUuid(title);
  expect(uuid).not.toBe('');
  await $(`.page-list .item.page[data-uuid="${uuid}"] .row-btn`).click();
  await browser.waitUntil(async () => (await openedTitle()) === title, { timeout: 10_000, timeoutMsg: `${title} did not open` });
}

/** The view the sidebar shows, as saved per vault (none in the default view). */
const savedViews = () =>
  browser.execute(async () => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string) => Promise<{ activeViews?: Record<string, string> }> } }).__TAURI_INTERNALS__;
    return Object.values((await t.invoke('ui_settings_load')).activeViews ?? {});
  });

/** The active view's title; null in the default view. */
const activeView = async (): Promise<string | null> => ((await savedViews()).length ? VIEW : null);

async function showAllNotes(): Promise<void> {
  if ((await activeView()) === null) return;
  await byTestId('view-switcher-select').click();
  const option = $('[data-testid="view-switcher-select-option"]=All notes');
  await option.waitForDisplayed({ timeout: 5_000 });
  await option.click();
  await browser.waitUntil(async () => (await activeView()) === null, { timeout: 10_000, timeoutMsg: 'the default view did not come back' });
}

describe('views in backlinks', () => {
  let viewUuid = '';

  before(async function () {
    this.timeout(90_000);
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await createPage(PAGE);
    await createPage(OTHER);
    const page = await rowUuid(PAGE);
    viewUuid = await browser.execute(async (uuid, title) => {
      const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
      return (await t.invoke('view_create', { title, nodes: [{ kind: 'page', uuid }] })) as string;
    }, page, VIEW);
    expect(viewUuid).toMatch(/^[0-9a-f-]{36}$/);
    const showPanels = $('[data-testid="toolbar-right-panel"][aria-pressed="false"]');
    if (await showPanels.isExisting()) await showPanels.click();
    await $('.right-panels').waitForDisplayed({ timeout: 5_000 });
    const links = byTestId('right-tab-links');
    if ((await links.getAttribute('aria-selected')) !== 'true') await links.click();
    // The index of the new vault is built in the background first.
    await browser.waitUntil(
      () => browser.execute(() => !(document.querySelector('[data-testid="backlinks-section"]')?.textContent ?? '').includes('Loading')),
      { timeout: 60_000, timeoutMsg: 'the backlinks never loaded' },
    );
  });

  it('lists the view among the backlinks and shows it on click, keeping the page', async () => {
    await openRow(PAGE);
    const entry = $(viewEntry);
    await entry.waitForDisplayed({ timeout: 15_000 });
    expect(await entry.getProperty('textContent')).toBe(VIEW);
    expect(await entry.getAttribute('data-view')).toBe(viewUuid);
    expect(await entry.$('svg').isExisting()).toBe(true);

    // A page the view does not list has no such entry.
    await openRow(OTHER);
    await browser.waitUntil(async () => !(await $(viewEntry).isExisting()), { timeout: 10_000, timeoutMsg: 'the view showed on an unlisted page' });

    await openRow(PAGE);
    await $(viewEntry).waitForDisplayed({ timeout: 15_000 });
    await $(viewEntry).click();
    await browser.waitUntil(async () => (await savedViews()).includes(viewUuid), { timeout: 10_000, timeoutMsg: 'the view was not shown' });
    expect(await openedTitle()).toBe(PAGE);
    await showAllNotes();
  });

  /**
   * A tap as WebKitGTK on a Linux phone sends it: a touch pointer down and up
   * and no click after. WebDriver cannot touch (its taps arrive as a mouse),
   * so the events are dispatched by hand.
   */
  async function tapWithoutClick(selector: string): Promise<void> {
    await $(selector).waitForDisplayed({ timeout: 5_000 });
    await browser.execute((sel) => {
      const el = document.querySelector(sel)!;
      const b = el.getBoundingClientRect();
      const at = { clientX: b.x + b.width / 2, clientY: b.y + b.height / 2, pointerType: 'touch', pointerId: 7, isPrimary: true, bubbles: true, cancelable: true };
      el.dispatchEvent(new PointerEvent('pointerdown', at));
      el.dispatchEvent(new PointerEvent('pointerup', at));
    }, selector);
  }

  it('on a phone, a tap on a view in the drawer\'s switcher shows it', async () => {
    await showAllNotes();
    await asPhone();
    try {
      await $('[data-testid="toolbar-left-panel"]').click();
      await waitForSettled('[data-testid="tree-drawer"]');
      await $('[data-testid="tree-drawer"] [data-testid="view-switcher-select"]').click();
      const option = `[data-testid="view-switcher-select-option"][data-value="${viewUuid}"]`;
      await $(option).waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen(option);
      await tapWithoutClick(option);
      await browser.waitUntil(async () => (await savedViews()).includes(viewUuid), { timeout: 10_000, timeoutMsg: 'a tap did not show the view' });
      await $(option).waitForExist({ reverse: true, timeout: 5_000 });
    } finally {
      if (await $('[data-testid="view-switcher-select-option"]').isExisting()) await browser.keys('Escape');
      if (await $('[data-testid="tree-drawer"]').isExisting()) await browser.keys('Escape');
      // The drawer slides out: until it is gone the window holds two switchers.
      await $('[data-testid="tree-drawer"]').waitForExist({ reverse: true, timeout: 5_000 });
      await asDesktop();
      await showAllNotes();
    }
  });

  it('on a phone, the view entry is on screen and shows the view', async () => {
    await asPhone();
    try {
      await $('[data-testid="toolbar-more"]').click();
      const menuEntry = $('.row-menu .menu-item[data-action="panel.right"]');
      await menuEntry.waitForDisplayed({ timeout: 5_000 });
      await menuEntry.click();
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await waitForSettled('[data-testid="right-panel-sheet"]');
      const links = sheet.$('[data-testid="right-tab-links"]');
      if ((await links.getAttribute('aria-selected')) !== 'true') await links.click();
      const entry = `[data-testid="right-panel-sheet"] ${viewEntry}`;
      await $(entry).waitForDisplayed({ timeout: 15_000 });
      await expectOnScreen(entry);
      await $(entry).click();
      await browser.waitUntil(async () => (await savedViews()).includes(viewUuid), { timeout: 10_000, timeoutMsg: 'the view was not shown on a phone' });
      expect(await openedTitle()).toBe(PAGE);
    } finally {
      const sheet = byTestId('right-panel-sheet');
      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
  });
});
