import { $, browser, expect } from '@wdio/globals';
import { KITCHEN_NS, PETS_NS, PIE_UUID } from '../../fixtures/ontology.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';
import { editorInput } from '../editor-helpers.ts';

// The ontology viewer (`src/lib/viewers/ontology`, change
// `add-ontology-viewer`): an Ontology object opens in a viewer with two views,
// Tree and Schema, sharing one selection and its card. The fixture
// (`e2e/fixtures/ontology.ts`) holds the vault-owned vocabulary "Kitchen"
// (`my:`), the imported "Pets" (`pet:`) in the old shape, moved to
// `ontology.ttl` when the vault opens, and the page "Pie" annotated as a
// `my:Soup`.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const viewer = () => $('[data-testid="ontology-viewer"]');
const tid = (id: string) => `[data-testid="${id}"]`;
/** The page "Pie" shows its two cerbo: links. */
const hasLinks = () => browser.execute(() => document.querySelectorAll('[data-cerbo-link]').length > 0);

/** `depth|name` of every class row of the tree. */
function treeRows(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[data-testid="ontology-class-row"]')].map(
      (r) => `${r.getAttribute('data-depth')}|${r.querySelector('.row-name')?.textContent?.trim()}`,
    ),
  );
}

async function waitForRows(want: string[]) {
  await browser.waitUntil(async () => JSON.stringify(await treeRows()) === JSON.stringify(want), {
    timeout: 10_000,
    timeoutMsg: `tree rows were ${JSON.stringify(await treeRows())}, not ${JSON.stringify(want)}`,
  });
}

/** Press the button `selector` in the page (WebDriver's pointer lands off on a phone-sized window). */
async function press(selector: string) {
  await $(selector).waitForExist({ timeout: 10_000 });
  await browser.execute((s) => document.querySelector<HTMLElement>(s)!.click(), selector);
}

/** Select a class or property of the tree by IRI. */
async function selectRow(iri: string) {
  await press(`[data-iri="${iri}"] .row-main`);
  await $(`${tid('ontology-card')}[data-iri="${iri}"]`).waitForExist({ timeout: 10_000 });
}

/** Open an object through search (it finds every object type). */
async function openBySearch(title: string) {
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys(['Control', 'p']);
  await $('.search-modal .search-input').waitForDisplayed({ timeout: 10_000 });
  for (const ch of title.toLowerCase()) await browser.keys(ch);
  await browser.waitUntil(
    () =>
      browser.execute((t) => document.querySelector('.search-modal .result-item .result-title')?.textContent === t, title),
    { timeout: 10_000, timeoutMsg: `search never listed "${title}"` },
  );
  await browser.keys('Enter');
  await browser.waitUntil(
    () => browser.execute((t) => document.querySelector('[data-testid="viewer-title"]')?.textContent?.trim() === t, title),
    { timeout: 10_000, timeoutMsg: `"${title}" never opened in a viewer` },
  );
}

/** Tap the schema node `iri` where Cytoscape drew it. */
async function tapNode(iri: string) {
  const p = await browser.execute((id) => {
    const el = document.querySelector('[data-testid="ontology-schema"]') as HTMLElement & {
      cy?: { getElementById(id: string): { renderedPosition(): { x: number; y: number } } };
    };
    const pos = el.cy!.getElementById(id).renderedPosition();
    const r = el.getBoundingClientRect();
    return { x: Math.round(r.left + pos.x), y: Math.round(r.top + pos.y) };
  }, iri);
  await browser.action('pointer').move({ origin: 'viewport', ...p }).down({ button: 0 }).up({ button: 0 }).perform();
}

describe('ontology viewer', () => {
  before(async () => {
    await asDesktop();
    const page = $(`.page-list .item.page[data-uuid="${PIE_UUID}"] .page-btn`);
    await page.waitForExist({ timeout: 30_000 });
    await browser.waitUntil(
      async () => {
        if (await hasLinks()) return true;
        await page.click();
        await browser.pause(500);
        return hasLinks();
      },
      { timeout: 20_000, interval: 250, timeoutMsg: 'the page "Pie" never showed its links' },
    );
  });

  it('opens an imported ontology of the old shape from a link, parsed', async () => {
    await browser.execute(() => document.querySelector<HTMLElement>('[data-cerbo-link][href$="0002"]')!.click());
    await viewer().waitForExist({ timeout: 10_000 });
    await expect(editorInput()).not.toExist();
    await waitForRows(['0|pet:Animal', '1|pet:Cat', '1|pet:Dog']);
    const meta = await browser.execute(() => [
      document.querySelector('[data-testid="ontology-prefix"]')?.textContent?.trim(),
      document.querySelector('[data-testid="ontology-description"]')?.textContent?.trim(),
    ]);
    expect(meta).toEqual(['pet:', 'Animals people keep']);
    await expect($(tid('ontology-warning'))).not.toExist();
    // Imported: no types can be added.
    await expect($(tid('ontology-add-type'))).not.toExist();
    await selectRow(`${PETS_NS}Cat`);
    const parents = await browser.execute(() =>
      [...document.querySelectorAll('[data-testid="ontology-card-parents"] .ref')].map((b) => b.textContent?.trim()),
    );
    expect(parents).toEqual(['pet:Animal']);
  });

  it('shows the class hierarchy of a vault vocabulary, external parents grouped', async () => {
    await openBySearch('Kitchen');
    await waitForRows(['0|my:Dish', '1|my:Soup', '0|my:Food', '0|schema:CreativeWork', '1|my:Idea']);
    // "Pie" is annotated as a Soup.
    // The count comes from the index a moment after the rows.
    const count = () =>
      browser.execute(
        (iri) => document.querySelector(`[data-testid="ontology-class-row"][data-iri="${iri}"] [data-testid="ontology-usage-count"]`)?.textContent?.trim(),
        `${KITCHEN_NS}Soup`,
      );
    await browser.waitUntil(async () => (await count()) === '1', { timeout: 10_000, timeoutMsg: 'no usage count 1 on my:Soup' });
    await expect($(`[data-testid="ontology-property-row"][data-iri="${KITCHEN_NS}ingredient"]`)).toExist();
  });

  it('searches classes and keeps their ancestors', async () => {
    await $(tid('ontology-search')).setValue('sou');
    await waitForRows(['0|my:Dish', '1|my:Soup']);
    await $(tid('ontology-search')).clearValue();
    await browser.execute(() => {
      const input = document.querySelector<HTMLInputElement>('[data-testid="ontology-search"]')!;
      input.value = '';
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await waitForRows(['0|my:Dish', '1|my:Soup', '0|my:Food', '0|schema:CreativeWork', '1|my:Idea']);
  });

  it('shows a card with properties, and the pages using a class', async () => {
    await selectRow(`${KITCHEN_NS}Dish`);
    const dish = await browser.execute(() => ({
      title: document.querySelector('[data-testid="ontology-card-title"]')?.textContent?.trim(),
      comment: document.querySelector('[data-testid="ontology-card-comment"]')?.textContent?.trim(),
      children: [...document.querySelectorAll('[data-testid="ontology-card-children"] .ref')].map((b) => b.textContent?.trim()),
      props: document.querySelector('[data-testid="ontology-card-properties"] li')?.textContent?.replace(/\s+/g, ' ').trim(),
    }));
    expect(dish).toEqual({ title: 'Dish', comment: 'Something cooked to be eaten', children: ['my:Soup'], props: 'my:ingredient → my:Food' });

    await selectRow(`${KITCHEN_NS}Soup`);
    await $(`${tid('ontology-card-pages')} [data-uuid="${PIE_UUID}"]`).waitForExist({ timeout: 15_000 });
    // A parent link on the card moves the selection.
    await press(`${tid('ontology-card-parents')} [data-iri="${KITCHEN_NS}Dish"]`);
    await $(`${tid('ontology-card')}[data-iri="${KITCHEN_NS}Dish"]`).waitForExist({ timeout: 5_000 });
    await expect($(`[data-testid="ontology-class-row"][data-iri="${KITCHEN_NS}Dish"].selected`)).toExist();
  });

  it('draws the schema, keeps the selection and selects by tapping a node', async () => {
    await press(tid('ontology-view-schema'));
    const schema = $(tid('ontology-schema'));
    await browser.waitUntil(async () => (await schema.getAttribute('data-nodes')) === '5', {
      timeout: 15_000,
      timeoutMsg: 'the schema never drew its five classes',
    });
    // Soup → Dish, Idea → schema:CreativeWork, ingredient: Dish → Food.
    expect(await schema.getAttribute('data-edges')).toBe('3');
    expect(await schema.getAttribute('data-selected')).toBe(`${KITCHEN_NS}Dish`);
    await expect($(`${tid('ontology-card')}[data-iri="${KITCHEN_NS}Dish"]`)).toExist();

    await tapNode(`${KITCHEN_NS}Food`);
    await $(`${tid('ontology-card')}[data-iri="${KITCHEN_NS}Food"]`).waitForExist({ timeout: 5_000 });
    await press(tid('ontology-view-tree'));
    await $(`[data-testid="ontology-class-row"][data-iri="${KITCHEN_NS}Food"].selected`).waitForExist({ timeout: 5_000 });
  });

  it('adds a type under the selected class', async () => {
    await selectRow(`${KITCHEN_NS}Dish`);
    await press(tid('ontology-add-type'));
    await $(tid('add-type-dialog')).waitForExist({ timeout: 5_000 });
    await $(tid('add-type-name')).setValue('Stew');
    await $(tid('add-type-comment')).setValue('Cooked slowly');
    await press(tid('add-type-confirm'));
    await $(tid('add-type-dialog')).waitForExist({ reverse: true, timeout: 10_000 });
    await waitForRows(['0|my:Dish', '1|my:Soup', '1|my:Stew', '0|my:Food', '0|schema:CreativeWork', '1|my:Idea']);
    await $(`${tid('ontology-card')}[data-iri="${KITCHEN_NS}Stew"]`).waitForExist({ timeout: 5_000 });
  });

  it("shows the right panel with an ontology's tabs", async () => {
    const docked = $('aside.right-panels [data-testid="right-sidebar-panel"]');
    if (!(await docked.isExisting())) await $('[data-testid="toolbar-right-panel"]').click();
    await docked.waitForExist({ timeout: 5_000 });
    const tabs = await browser.execute(() =>
      [...document.querySelectorAll('[data-testid="right-tabs"] [role="tab"]')].map((t) => t.id.replace('right-tab-', '')),
    );
    expect(tabs).toEqual(['links', 'agent', 'history']);
    await expect(viewer()).toExist();
  });

  it('opens a page from the card, which brings the editor back', async () => {
    await selectRow(`${KITCHEN_NS}Soup`);
    await press(`${tid('ontology-card-pages')} [data-uuid="${PIE_UUID}"]`);
    await viewer().waitForExist({ reverse: true, timeout: 10_000 });
    await browser.waitUntil(hasLinks, { timeout: 10_000, timeoutMsg: 'the page "Pie" never came back' });
  });

  describe('on a phone', () => {
    before(async () => {
      await asPhone();
      await openBySearch('Kitchen');
      await waitForRows(['0|my:Dish', '1|my:Soup', '1|my:Stew', '0|my:Food', '0|schema:CreativeWork', '1|my:Idea']);
    });

    after(async () => {
      await asDesktop();
    });

    it('reaches the view switch and Add type', async () => {
      await expectOnScreen(tid('ontology-view-tree'));
      await expectOnScreen(tid('ontology-view-schema'));
      await expectOnScreen(tid('ontology-add-type'));
    });

    it('shows a card full-screen, and Back returns to the tree', async () => {
      await selectRow(`${KITCHEN_NS}Soup`);
      await expect($(tid('ontology-tree'))).not.toBeDisplayed();
      await expectOnScreen(tid('ontology-card-back'));
      await expectOnScreen(`${tid('ontology-card')} h2`);
      await expectReachable(`${tid('ontology-card-pages')} [data-uuid="${PIE_UUID}"]`);
      await press(tid('ontology-card-back'));
      await $(tid('ontology-tree')).waitForDisplayed({ timeout: 5_000 });
      await expect($(tid('ontology-card-pane'))).not.toExist();
    });

    it('keeps the Add type dialog reachable when it is taller than the screen', async () => {
      await press(tid('ontology-add-type'));
      await $(tid('add-type-dialog')).waitForExist({ timeout: 5_000 });
      await expectOnScreen(tid('add-type-confirm'));
      const undo = await enlarge(tid('add-type-dialog'));
      try {
        await expectReachable(tid('add-type-confirm'));
        await expectReachable(tid('add-type-cancel'));
      } finally {
        await undo();
      }
      await press(tid('add-type-cancel'));
      await $(tid('add-type-dialog')).waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('shows the schema with the card in a sheet', async () => {
      await press(tid('ontology-view-schema'));
      const schema = $(tid('ontology-schema'));
      await browser.waitUntil(async () => Number(await schema.getAttribute('data-nodes')) >= 5, {
        timeout: 15_000,
        timeoutMsg: 'the schema never drew on the phone',
      });
      await tapNode(`${KITCHEN_NS}Food`);
      await $(tid('ontology-card-sheet')).waitForExist({ timeout: 5_000 });
      await expectOnScreen(tid('ontology-card-close'));
      await expectOnScreen(`${tid('ontology-card-sheet')} h2`);
      await press(tid('ontology-card-close'));
      await $(tid('ontology-card-sheet')).waitForExist({ reverse: true, timeout: 5_000 });
      await press(tid('ontology-view-tree'));
    });
  });
});
