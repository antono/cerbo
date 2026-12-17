import { $, browser, expect } from '@wdio/globals';
import { IMAGE_UUID, MEMORY_UUID, ONTOLOGY_UUID, TRIP_UUID } from '../../fixtures/object-tree.ts';
import { asDesktop, asPhone, expectOnScreen, expectScrollsToEnd, waitForSettled } from '../phone.ts';

// Spec `object-tree` (change `add-object-creation`, task 4.4): every object
// but views in the "All notes" tree, rows that open the object, the type
// filter (attachments hidden until turned on, kept after a reload), moving
// and renaming objects, on desktop and phone. The fixture
// (`e2e/fixtures/object-tree.ts`) holds the ontology "Vocab" at the root and
// the image "map.png" beside the page "Trip" in folder `img`.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const tb = (id: string) => $(`[data-testid="${id}"]`);
const row = (uuid: string) => $(`.page-list .item.page[data-uuid="${uuid}"]`);
const filterItem = (type: string) => $(`.row-menu .menu-item[data-action="filter:${type}"]`);

type Invoke = (cmd: string, args?: unknown) => Promise<unknown>;

/** Call a Tauri command from the page. */
function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return browser.execute(
    (c, a) => (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } }).__TAURI_INTERNALS__.invoke(c, a ?? {}),
    cmd,
    args ?? null,
  ) as Promise<T>;
}

/** `path|title|type` per tree row; folders as `path/`. */
function rows(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('.page-list .item'), (li) => {
      const path = li.getAttribute('data-path') ?? '';
      if (li.getAttribute('data-kind') === 'folder') return `${path}/`;
      return `${path}|${li.querySelector('.label')?.textContent ?? ''}|${li.getAttribute('data-object-type')}`;
    }),
  );
}

async function waitForRows(check: (r: string[]) => boolean, what: string) {
  await browser.waitUntil(async () => check(await rows()), {
    timeout: 10_000,
    timeoutMsg: `${what}: rows were ${JSON.stringify(await rows())}`,
  });
}

/**
 * Open a row's context menu. The event is sent to the row itself: on the
 * phone-sized window WebDriver's pointer lands a row off.
 */
async function openRowMenu(uuid: string) {
  await browser.execute((u) => {
    const el = document.querySelector(`.page-list .item.page[data-uuid="${u}"] .row-btn`)!;
    el.scrollIntoView({ block: 'center' });
    const r = el.getBoundingClientRect();
    el.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: r.left + 20, clientY: r.top + r.height / 2 }),
    );
  }, uuid);
  await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
}

/** Open a row's context menu and choose `action` in it. */
async function rowMenu(uuid: string, action: string) {
  await openRowMenu(uuid);
  const item = $(`.row-menu .menu-item[data-action="${action}"]`);
  await item.waitForDisplayed({ timeout: 5_000 });
  // The entry is pressed in the page: WebDriver's pointer lands off on a phone-sized window.
  await browser.execute((a) => (document.querySelector(`.row-menu .menu-item[data-action="${a}"]`) as HTMLButtonElement).click(), action);
  await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
}

/** Click a row with the pointer, as a mouse does (a scripted click is taken for a stray one). */
async function clickRow(uuid: string) {
  const p = await browser.execute((u) => {
    const el = document.querySelector(`.page-list .item.page[data-uuid="${u}"] .row-btn`)!;
    el.scrollIntoView({ block: 'center' });
    const r = el.getBoundingClientRect();
    return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
  }, uuid);
  await browser.action('pointer').move({ origin: 'viewport', ...p }).down({ button: 0 }).up({ button: 0 }).perform();
}

async function reload() {
  await browser.refresh();
  await row(TRIP_UUID).waitForExist({ timeout: 30_000 });
}

async function openFilter() {
  await tb('tree-filter').click();
  await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
}

async function closeMenu() {
  await browser.keys('Escape');
  await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
}

/** Type `text` over the selection, as typing does (`browser.keys` drops repeated letters). */
async function typeOver(text: string) {
  await browser.execute((t) => document.execCommand('insertText', false, t), text);
}

describe('objects in the tree', () => {
  before(async () => {
    await row(TRIP_UUID).waitForExist({ timeout: 30_000 });
    await asDesktop();
  });

  it('shows the ontology at the root and hides attachments by default', async () => {
    await waitForRows((r) => r.includes('|Vocab|Ontology') && r.includes('img|Trip|Product'), 'ontology and Trip');
    expect(await row(IMAGE_UUID).isExisting()).toBe(false);
    expect(await row(MEMORY_UUID).isExisting()).toBe(false);
    await expect(tb('tree-filter')).toHaveElementClass('active');
  });

  it('does not list views as rows', async () => {
    await invoke('object_create', { objectType: 'View', title: 'Reading', virtualPath: null });
    // Any reload of the tree; the view must still not show.
    await invoke('page_move', { uuid: TRIP_UUID, virtualPath: 'img' });
    await browser.refresh();
    await row(TRIP_UUID).waitForExist({ timeout: 30_000 });
    expect((await rows()).some((r) => r.includes('|Reading|'))).toBe(false);
    expect((await rows()).some((r) => r.includes('|All notes|'))).toBe(false);
  });

  it('shows attachments once turned on, also after a reload', async () => {
    await openFilter();
    const shown = await browser.execute(() =>
      Array.from(document.querySelectorAll('.row-menu .menu-item'), (b) => `${b.getAttribute('data-action')}=${b.getAttribute('aria-checked')}`),
    );
    expect(shown).toEqual(['filter:Product=true', 'filter:Ontology=true', 'filter:Memory=false', 'filter:Attachment=false']);
    await filterItem('Attachment').click();
    await expect(filterItem('Attachment')).toHaveAttribute('aria-checked', 'true');
    await closeMenu();
    await waitForRows((r) => r.includes('img|map.png|Attachment'), 'map.png shown');

    await browser.refresh();
    await row(TRIP_UUID).waitForExist({ timeout: 30_000 });
    await waitForRows((r) => r.includes('img|map.png|Attachment'), 'map.png still shown after the reload');
  });

  it('names the type of an object row to assistive technology', async () => {
    const spoken = await browser.execute(
      (u) => document.querySelector(`.page-list .item.page[data-uuid="${u}"] .sr-only`)?.textContent,
      IMAGE_UUID,
    );
    expect(spoken).toBe(', Image');
  });

  it('opens the image in its viewer from its row', async () => {
    await clickRow(IMAGE_UUID);
    await tb('image-viewer').waitForExist({ timeout: 10_000 });
    await expect(row(IMAGE_UUID)).toHaveElementClass('active');
  });

  it('moves the ontology into a folder', async () => {
    await rowMenu(ONTOLOGY_UUID, 'row.move');
    const input = $('#move-path');
    await input.waitForDisplayed({ timeout: 10_000 });
    await typeOver('meta');
    await browser.keys('Enter');
    await input.waitForExist({ reverse: true, timeout: 10_000 });
    await waitForRows((r) => r.includes('meta/') && r.includes('meta|Vocab|Ontology'), 'Vocab in meta');
  });

  it('renames the attachment and keeps its file', async () => {
    await rowMenu(IMAGE_UUID, 'row.rename');
    const input = $('[data-testid="rename-object-input"]');
    await input.waitForDisplayed({ timeout: 10_000 });
    await expect(input).toHaveValue('map.png');
    await typeOver('Berlin map');
    await browser.keys('Enter');
    await input.waitForExist({ reverse: true, timeout: 10_000 });
    await waitForRows((r) => r.includes('img|Berlin map|Attachment'), 'renamed attachment');
    const objects = await invoke<{ uuid: string; file: string | null }[]>('object_list');
    expect(objects.find((o) => o.uuid === IMAGE_UUID)?.file).toMatch(/map\.png$/);
  });

  // Change `add-agent-memory-object`: memories are hidden until turned on,
  // then show in their folder and open in the page editor.
  it('shows agent memories once turned on and opens one as a page', async () => {
    await openFilter();
    await filterItem('Memory').click();
    await expect(filterItem('Memory')).toHaveAttribute('aria-checked', 'true');
    await closeMenu();
    await waitForRows((r) => r.includes('Agent memory|Trip rule|Memory'), 'memory shown');
    const spoken = await browser.execute(
      (u) => document.querySelector(`.page-list .item.page[data-uuid="${u}"] .sr-only`)?.textContent,
      MEMORY_UUID,
    );
    expect(spoken).toBe(', Agent memory');
    await clickRow(MEMORY_UUID);
    await expect(row(MEMORY_UUID)).toHaveElementClass('active');
    await browser.waitUntil(async () => (await browser.execute(() => document.body.textContent ?? '')).includes('Trips go to img'), {
      timeout: 10_000,
      timeoutMsg: 'the memory body never showed',
    });
    await openFilter();
    await filterItem('Memory').click();
    await closeMenu();
    await waitForRows((r) => !r.some((x) => x.includes('|Trip rule|')), 'memory hidden again');
  });

  it('hides attachments again, and the folder holding only them', async () => {
    // Move the page out, so `img` holds only the attachment.
    await invoke('page_move', { uuid: TRIP_UUID, virtualPath: null });
    await reload();
    await openFilter();
    await filterItem('Attachment').click();
    await closeMenu();
    await waitForRows((r) => !r.includes('img/') && r.includes('|Trip|Product'), 'img hidden with its attachment');
  });

  describe('on a phone', () => {
    /** Open the tree drawer unless it is open; its list mounts after the slide-in. */
    async function drawer() {
      if (!(await tb('tree-drawer').isExisting())) {
        await tb('toolbar-left-panel').click();
        await waitForSettled('[data-testid="tree-drawer"]');
      }
      await tb('tree-filter').waitForDisplayed({ timeout: 5_000 });
    }

    before(async () => {
      await asPhone();
    });
    after(async () => {
      if (await tb('tree-drawer').isExisting()) {
        await browser.keys('Escape');
      }
      await asDesktop();
    });

    it('reaches the filter and every type in it', async () => {
      await drawer();
      await expectOnScreen('[data-testid="tree-filter"]');
      await openFilter();
      for (const type of ['Product', 'Ontology', 'Memory', 'Attachment']) {
        await expectOnScreen(`.row-menu .menu-item[data-action="filter:${type}"]`);
      }
      await filterItem('Attachment').click();
      await expect(filterItem('Attachment')).toHaveAttribute('aria-checked', 'true');
      await closeMenu();
    });

    it('scrolls the mixed tree to its end and reaches a row menu', async () => {
      await drawer();
      await waitForRows((r) => r.includes('img|Berlin map|Attachment'), 'attachment on the phone');
      await expectScrollsToEnd('.items-wrap');
      await rowMenu(IMAGE_UUID, 'row.open');
      await tb('image-viewer').waitForExist({ timeout: 10_000 });
    });

    it('keeps every entry of an object row menu on screen', async () => {
      await drawer();
      await openRowMenu(IMAGE_UUID);
      for (const action of ['row.open', 'row.move', 'row.rename', 'row.delete']) {
        await expectOnScreen(`.row-menu .menu-item[data-action="${action}"]`);
      }
      await closeMenu();
    });
  });
});
