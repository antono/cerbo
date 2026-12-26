import { $, browser, expect } from '@wdio/globals';
import { MEMORY_UUID, TRIP_UUID } from '../../fixtures/object-tree.ts';
import { asDesktop, asPhone, expectOnScreen, waitForSettled } from '../phone.ts';

// Change `open-agent-memory-links`: internal links to an agent memory open it
// in the page editor, and memory entries are marked with their own icon in the
// links panel and search results. Uses the `object-tree` fixture.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const tb = (id: string) => $(`[data-testid="${id}"]`);
const row = (uuid: string) => $(`.page-list .item.page[data-uuid="${uuid}"]`);
const preview = () => $('[data-testid="page-preview"]');

type Invoke = (cmd: string, args?: unknown) => Promise<unknown>;

/** Call a Tauri command from the page. */
function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return browser.execute(
    (c, a) => (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } }).__TAURI_INTERNALS__.invoke(c, a ?? {}),
    cmd,
    args ?? null,
  ) as Promise<T>;
}

/** Click a tree row with the pointer, as a mouse does. */
async function clickRow(uuid: string) {
  const p = await browser.execute((u) => {
    const el = document.querySelector(`.page-list .item.page[data-uuid="${u}"] .row-btn`)!;
    el.scrollIntoView({ block: 'center' });
    const r = el.getBoundingClientRect();
    return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
  }, uuid);
  await browser.action('pointer').move({ origin: 'viewport', ...p }).down({ button: 0 }).up({ button: 0 }).perform();
}

/** Reveal a link on screen and click it. */
async function clickLink(selector: string) {
  await browser.execute((s) => document.querySelector<HTMLElement>(s)!.scrollIntoView({ block: 'center' }), selector);
  await expectOnScreen(selector);
  await $(selector).click();
}

async function waitForPreview(text: string, what: string) {
  await browser.waitUntil(
    () => browser.execute((t) => (document.querySelector('[data-testid="page-preview"]')?.textContent ?? '').includes(t), text),
    { timeout: 10_000, timeoutMsg: what },
  );
}

describe('links to agent memories', () => {
  before(async () => {
    await row(TRIP_UUID).waitForExist({ timeout: 30_000 });
    await asDesktop();
    await clickRow(TRIP_UUID);
    await waitForPreview('A trip with a map.', 'Trip did not open');
  });

  it('opens a memory from a cerbo link and from a wikilink in the preview', async () => {
    await invoke('page_write', {
      uuid: TRIP_UUID,
      content: `# Trip\n\nSee [Trip rule](cerbo:///${MEMORY_UUID}) and [[Trip rule]].\n`,
    });
    const cerboLink = `[data-testid="page-preview"] a[data-cerbo-uuid="${MEMORY_UUID}"]`;
    const wikiLink = '[data-testid="page-preview"] a.wikilink-resolved[data-wikilink-title="Trip rule"]';
    await $(cerboLink).waitForExist({ timeout: 10_000 });
    await $(wikiLink).waitForExist({ timeout: 10_000 });
    expect(await $(cerboLink).getAttribute('data-cerbo-link')).toBe('true');
    expect(await $(wikiLink).getAttribute('data-wikilink-resolved')).toBe('true');

    await clickLink(cerboLink);
    await waitForPreview('Trips go to img.', 'the memory body did not show');

    await clickRow(TRIP_UUID);
    await $(wikiLink).waitForExist({ timeout: 10_000 });
    await clickLink(wikiLink);
    await waitForPreview('Trips go to img.', 'the wikilink did not open the memory');
  });

  it('shows the memory icon in backlinks and opens it from there', async () => {
    await invoke('page_write', {
      uuid: MEMORY_UUID,
      content: `# Trip rule\n\nTrips go to img, see [Trip](cerbo:///${TRIP_UUID}).\n`,
    });
    await clickRow(TRIP_UUID);
    await waitForPreview('See Trip rule', 'Trip did not reload');
    await tb('right-tab-links').click();
    const entry = '[data-testid="backlinks-section"] .link-item.typed';
    await $(entry).waitForExist({ timeout: 15_000 });
    expect(await browser.execute((s) => document.querySelector<HTMLElement>(s)?.getAttribute('title'), entry)).toBe('Trip rule');
    expect(await $(`${entry} svg`).getAttribute('class')).toContain('lucide-brain');
    await expectOnScreen(entry);
    await $(entry).click();
    await waitForPreview('Trips go to img, see Trip.', 'the backlink did not open the memory');
  });

  it('marks the memory with its icon in search and opens it', async () => {
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
    await browser.keys(['Control', 'p']);
    await $('.search-modal .search-input').waitForDisplayed({ timeout: 10_000 });
    await browser.execute(() => {
      const input = document.querySelector('.search-modal .search-input') as HTMLInputElement;
      input.value = 'Trip rule';
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    const hit = `.search-modal .result-item[data-uuid="${MEMORY_UUID}"]`;
    await $(hit).waitForDisplayed({ timeout: 10_000 });
    expect(await $(`${hit} .result-type`).getText()).toBe('Agent memory');
    expect(await $(`${hit} svg`).getAttribute('class')).toContain('lucide-brain');
    await expectOnScreen(hit);
    await $(hit).click();
    await waitForPreview('Trips go to img, see Trip.', 'search did not open the memory');
  });

  describe('on a phone', () => {
    before(async () => {
      await asPhone();
      if (!(await tb('tree-drawer').isExisting())) {
        await tb('toolbar-left-panel').click();
        await waitForSettled('[data-testid="tree-drawer"]');
      }
    });
    after(async () => {
      if (await tb('tree-drawer').isExisting()) await browser.keys('Escape');
      await asDesktop();
    });

    it('reaches a memory link and opens it', async () => {
      await clickRow(TRIP_UUID);
      const cerboLink = `[data-testid="page-preview"] a[data-cerbo-uuid="${MEMORY_UUID}"]`;
      await $(cerboLink).waitForExist({ timeout: 10_000 });
      await expectOnScreen(cerboLink);
      await $(cerboLink).click();
      await waitForPreview('Trips go to img, see Trip.', 'the phone link did not open the memory');
    });
  });
});
