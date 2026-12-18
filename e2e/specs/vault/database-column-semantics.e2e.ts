import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { $, $$, browser, expect } from '@wdio/globals';
import { BUILDS_PAGE_UUID, CPU_PAGE_UUID, GPU_PAGE_UUID, HARDWARE_DATABASE_UUID } from '../../fixtures/database-column-semantics.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// Spec `database-column-semantics` (change `add-database-column-semantics`,
// tasks 7.1 and 7.2): every new column type, several values, option rename,
// the Meaning section, a page picker narrowed by class with page creation,
// the table class; on a phone the row form and the column dialog with Meaning
// open. The name holds `database-column-semantics`, so the session writes the
// "Hardware" fixture (`e2e/fixtures/database-column-semantics.ts`).
//
// The steps are stateful and run in order. WebDriver clicks miss on a
// phone-sized window, so most steps click through the DOM, as the other
// database specs do.

type Column = {
  name: string;
  type: string;
  ref?: string;
  multiple?: boolean;
  unit?: string;
  unit_iri?: string;
  property?: string;
  class?: string;
  options?: { value: string; iri?: string }[];
};
type Db = { tables: { name: string; class?: string; columns: Column[]; ids: string[]; rows: string[][] }[] };

const tb = (id: string) => $(`[data-testid="${id}"]`);

/** The class badge of the shown table (WebDriver's getText reads a badge's text as empty). */
const tableClass = () => browser.execute(() => document.querySelector('[data-testid="table-class-tag"]')?.textContent?.trim() ?? '');

/** The database as core reads it from its files. */
function readDb(): Promise<Db> {
  return browser.execute(async (u) => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    return (await t.invoke('database_read', { uuid: u })) as Db;
  }, HARDWARE_DATABASE_UUID) as Promise<Db>;
}

/** The pages of a class as the page picker gets them. */
function pagesOfClass(cls: string): Promise<{ pages: { uuid: string; title: string }[]; filtered: boolean }> {
  return browser.execute(async (c) => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    return (await t.invoke('pages_of_class', { class: c })) as { pages: { uuid: string; title: string }[]; filtered: boolean };
  }, cls) as Promise<{ pages: { uuid: string; title: string }[]; filtered: boolean }>;
}

const cell = (row: number, column: string) =>
  `[data-testid="database-table"] tbody tr:nth-child(${row + 1}) td[data-column="${column}"]`;

/** The stored value of a cell (its `data-value`). */
function stored(row: number, column: string): Promise<string | null> {
  return browser.execute((s) => document.querySelector(s)?.getAttribute('data-value') ?? null, cell(row, column));
}

/** The text a cell shows. */
function shown(row: number, column: string): Promise<string> {
  return browser.execute((s) => document.querySelector(s)?.textContent?.trim() ?? '', cell(row, column));
}

async function waitStored(row: number, column: string, value: string, what: string) {
  await browser.waitUntil(async () => (await stored(row, column)) === value, {
    timeout: 10_000,
    timeoutMsg: `${what}: stored ${JSON.stringify(await stored(row, column))}, expected ${JSON.stringify(value)}`,
  });
}

/** Click through the DOM. */
async function click(selector: string) {
  await $(selector).waitForExist({ timeout: 10_000 });
  await browser.execute((s) => document.querySelector<HTMLElement>(s)!.click(), selector);
}

/** Replace the text of the input `selector` (the `index`-th match) by `text`, as a person typing it would. */
async function replaceText(selector: string, text: string, index = 0) {
  await browser.execute(
    (s, i, t) => {
      const el = document.querySelectorAll<HTMLInputElement>(s)[i];
      el.focus();
      el.select();
      document.execCommand('insertText', false, t);
    },
    selector,
    index,
    text,
  );
}

/** Type `text` into the open cell input and press `key`. */
async function typeInCell(text: string, key = 'Enter') {
  await tb('database-cell-input').waitForExist({ timeout: 5_000 });
  await browser.execute((t) => {
    const el = document.querySelector<HTMLInputElement>('[data-testid="database-cell-input"]')!;
    el.focus();
    el.value = t;
  }, text);
  await browser.keys(key);
}

type Stand = { __opened?: string[]; __file?: string; __wrapped?: boolean };

/**
 * Stand in for the system: a link opened in the browser is recorded instead of
 * opened, and the file dialog answers with `file`. `__TAURI_INTERNALS__.invoke`
 * is read-only, so this answers the `ipc://localhost/<command>` fetches it makes;
 * every other command goes through.
 */
async function standInForSystem(file: string) {
  await browser.execute((f) => {
    const w = window as unknown as Stand & Window;
    w.__file = f;
    if (w.__wrapped) return;
    w.__wrapped = true;
    w.__opened = [];
    const original = window.fetch.bind(window);
    const answer = (value: unknown) =>
      new Response(JSON.stringify(value), { status: 200, headers: { 'Tauri-Response': 'ok', 'Content-Type': 'application/json' } });
    window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
      const url = decodeURIComponent(String(input instanceof Request ? input.url : input));
      if (url.includes('plugin:opener|open_url')) {
        const body = init?.body;
        const text = typeof body === 'string' ? body : body ? new TextDecoder().decode(body as ArrayBuffer) : '{}';
        w.__opened!.push((JSON.parse(text) as { url: string }).url);
        return Promise.resolve(answer(null));
      }
      if (url.includes('plugin:dialog|open')) return Promise.resolve(answer(w.__file));
      return original(input, init);
    };
  }, file);
}

/** The links opened in the browser so far. */
function openedLinks(): Promise<string[]> {
  return browser.execute(() => (window as unknown as Stand).__opened ?? []);
}

/** The error shown in the open dialog `testid`. */
const dialogError = (testid: string) => $(`[data-testid="${testid}"] [role="alert"]`);

/** Open the edit dialog of column `name`. */
async function editColumn(name: string) {
  await click(`th[data-column="${name}"] [data-testid="database-column-menu"]`);
  await chooseMenu('column.type');
  await tb('retype-column-dialog').waitForDisplayed({ timeout: 5_000 });
}

/** Start editing a cell as a double click does. */
async function editCell(row: number, column: string) {
  await $(cell(row, column)).waitForExist({ timeout: 10_000 });
  await browser.execute((s) => document.querySelector(s)!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), cell(row, column));
}

async function chooseMenu(action: string) {
  await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
  await click(`.row-menu .menu-item[data-action="${action}"]`);
}

/** Choose `value` in the picker with test id `testid` (a shadcn popover or select). */
async function choose(testid: string, value: string) {
  await tb(testid).click();
  const option = $(`[data-testid="${testid}-option"][data-value="${value}"]`);
  await option.waitForDisplayed({ timeout: 5_000 });
  await option.click();
  await browser.waitUntil(async () => (await tb(testid).getAttribute('data-value')) === value, {
    timeout: 5_000,
    timeoutMsg: `${testid} did not take ${value}`,
  });
}

async function openHardware() {
  const page = $(`.page-list .item.page[data-uuid="${BUILDS_PAGE_UUID}"] .page-btn`);
  await page.waitForExist({ timeout: 30_000 });
  await browser.waitUntil(
    async () => {
      if (await $('[data-cerbo-link]').isExisting()) return true;
      await browser.execute((u) => document.querySelector<HTMLElement>(`.page-list .item.page[data-uuid="${u}"] .page-btn`)?.click(), BUILDS_PAGE_UUID);
      await browser.pause(500);
      return $('[data-cerbo-link]').isExisting();
    },
    { timeout: 20_000, interval: 250, timeoutMsg: 'the page "Builds" never showed its link' },
  );
  await browser.execute(() => document.querySelector<HTMLElement>('[data-cerbo-link]')!.click());
  await $('[data-testid="database-table"]').waitForExist({ timeout: 10_000 });
}

/** Add a column on the shown table: its name, type, and what `setup` does before Add. */
async function addColumn(name: string, type: string, setup?: () => Promise<void>) {
  await click('[data-testid="database-add-column"]');
  await tb('add-column-dialog').waitForDisplayed({ timeout: 5_000 });
  await replaceText('[data-testid="add-column-name"]', name);
  await choose('add-column-type', type);
  if (setup) await setup();
  await click('[data-testid="add-column-confirm"]');
  await tb('add-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
}

describe('database column semantics', () => {
  before(async () => {
    await asDesktop();
    await openHardware();
  });

  it('shows each new type in its cell', async () => {
    // Several values are chips; each value is also stored one per line.
    expect(await stored(0, 'tags')).toBe('gpu\nlinux');
    const chips = await browser.execute((s) => [...document.querySelectorAll(`${s} [data-testid="cell-chips"] li`)].map((li) => li.textContent?.trim()), cell(0, 'tags'));
    expect(chips).toEqual(['gpu', 'linux']);

    expect(await shown(0, 'price')).toContain('1200 EUR');
    expect(await shown(0, 'homepage')).toContain('https://example.org/ws');
    expect(await browser.execute((s) => document.querySelector(`${s} a`)?.getAttribute('href') ?? '', cell(0, 'homepage'))).toContain('example.org/ws');
    expect(await shown(0, 'contact')).toContain('ops@example.org');
    expect(await shown(0, 'assembled')).toContain('2026-03-01 09:30');
    expect(await shown(0, 'uptime')).toContain('2 h 30 min');
    expect(await stored(0, 'uptime')).toBe('PT2H30M');

    // A page of the column's class is a link; a page of another class is marked.
    expect(await shown(0, 'gpu')).toContain('RTX 4090');
    await browser.waitUntil(
      () => browser.execute((s) => document.querySelector(s)?.classList.contains('not-of-class') ?? false, cell(1, 'gpu')),
      { timeout: 20_000, timeoutMsg: 'the Ryzen 9 page was not marked as not a GPU' },
    );
  });

  it('shows the class of the table', async () => {
    expect(await tableClass()).toBe('hw:Computer');
  });

  it('opens a url in the browser', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'cerbo-e2e-file-'));
    const file = join(dir, 'case.jpg');
    writeFileSync(file, 'not really a picture');
    await standInForSystem(file);
    await browser.execute((s) => document.querySelector<HTMLElement>(`${s} a`)!.click(), cell(0, 'homepage'));
    await browser.waitUntil(async () => (await openedLinks()).includes('https://example.org/ws'), {
      timeout: 5_000,
      timeoutMsg: `the url was not handed to the browser: ${JSON.stringify(await openedLinks())}`,
    });
  });

  it('stores a number typed with its unit as the number alone', async () => {
    await editCell(1, 'price');
    await typeInCell('137 EUR');
    await waitStored(1, 'price', '137', 'the unit was stored with the number');
    expect(await shown(1, 'price')).toContain('137 EUR');
    expect((await readDb()).tables[0].rows[1][1]).toBe('137');
  });

  it('adds a column of each new type, with its options, unit and meaning', async () => {
    await addColumn('released', 'datetime');
    await addColumn('runtime', 'duration');
    await addColumn('site', 'url');
    await addColumn('support', 'email');
    await addColumn('mode', 'enum', async () => {
      // Two options, typed one after the other; "Add option" focuses the new one.
      await click('[data-testid="add-column-option-add"]');
      await replaceText('[data-testid="add-column-option-value"]', 'quiet', 0);
      await click('[data-testid="add-column-option-add"]');
      await replaceText('[data-testid="add-column-option-value"]', 'loud', 1);
      await click('[data-testid="add-column-multiple"]');
    });
    await addColumn('weight', 'number', async () => {
      await replaceText('[data-testid="add-column-unit"]', 'kg');
      await click('[data-testid="add-column-meaning"]');
      await tb('add-column-meaning-body').waitForDisplayed({ timeout: 5_000 });
      await choose('add-column-property', 'hw:weight');
      await replaceText('[data-testid="add-column-unit-iri"]', '<http://qudt.org/vocab/unit/KiloGM>');
    });
    await addColumn('archive', 'file');

    const columns = (await readDb()).tables[0].columns;
    const added = columns.slice(-7);
    expect(added.map((c) => [c.name, c.type])).toEqual([
      ['released', 'datetime'],
      ['runtime', 'duration'],
      ['site', 'url'],
      ['support', 'email'],
      ['mode', 'enum'],
      ['weight', 'number'],
      ['archive', 'file'],
    ]);
    const mode = added[4];
    expect(mode.multiple).toBe(true);
    expect(mode.options?.map((o) => o.value)).toEqual(['quiet', 'loud']);
    const weight = added[5];
    expect(weight.unit).toBe('kg');
    expect(weight.property).toBe('hw:weight');
    expect(weight.unit_iri).toContain('KiloGM');
  });

  it('adds a file to a file cell as a new attachment and shows its name', async () => {
    await editCell(0, 'archive');
    await click('[data-testid="ref-picker-extra"][data-extra="add-file"]');
    // The open picker already lists the file name before the value is saved,
    // so wait for the stored value first and read the name from the saved cell.
    await browser.waitUntil(async () => /^cerbo:\/\/\/[0-9a-f-]{36}$/.test((await stored(0, 'archive')) ?? ''), {
      timeout: 15_000,
      timeoutMsg: 'the file cell never stored the attachment',
    });
    await browser.waitUntil(async () => (await shown(0, 'archive')).includes('case.jpg'), {
      timeout: 15_000,
      timeoutMsg: 'the file cell never showed the file name',
    });
  });

  it('turns a text column into a choice with its distinct values as options', async () => {
    await addColumn('kind', 'string');
    await editCell(0, 'kind');
    await typeInCell('tower');
    await waitStored(0, 'kind', 'tower', 'the first kind never saved');
    await editCell(1, 'kind');
    await typeInCell('laptop');
    await waitStored(1, 'kind', 'laptop', 'the second kind never saved');

    await editColumn('kind');
    await choose('retype-column-type', 'enum');
    await click('[data-testid="retype-column-confirm"]');
    await tb('retype-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    await browser.waitUntil(
      async () => ((await readDb()).tables[0].columns.find((c) => c.name === 'kind')?.options ?? []).map((o) => o.value).join() === 'tower,laptop',
      { timeout: 10_000, timeoutMsg: 'the column did not take its distinct values as options' },
    );
    expect(await stored(0, 'kind')).toBe('tower');
  });

  it('sets several values of a multiple choice cell', async () => {
    await editCell(0, 'tags');
    await tb('multi-picker').waitForDisplayed({ timeout: 5_000 });
    // Remove "linux", then add "portable"; Done keeps the values.
    await click('[data-testid="multi-chip"][data-value="linux"] [data-testid="multi-chip-remove"]');
    await click('[data-testid="multi-add"]');
    await click('[data-testid="ref-picker-option"][data-value="portable"]');
    await click('[data-testid="multi-done"]');
    await waitStored(0, 'tags', 'gpu\nportable', 'the several values never saved');
    expect((await readDb()).tables[0].rows[0][3]).toBe('gpu\nportable');
  });

  it('picks a choice in a single choice cell', async () => {
    await editCell(0, 'status');
    await click('[data-testid="ref-picker-option"][data-value="built"]');
    await waitStored(0, 'status', 'built', 'the choice never saved');
  });

  it('renames an option and rewrites the cells that use it', async () => {
    await click('th[data-column="status"] [data-testid="database-column-menu"]');
    await chooseMenu('column.type');
    await tb('retype-column-dialog').waitForDisplayed({ timeout: 5_000 });
    // The second option is "built"; both rows hold it.
    await replaceText('[data-testid="retype-column-option-value"]', 'shipped', 1);
    await click('[data-testid="retype-column-confirm"]');
    await tb('retype-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    await waitStored(0, 'status', 'shipped', 'the first cell kept the old option');
    await waitStored(1, 'status', 'shipped', 'the second cell kept the old option');
    const status = (await readDb()).tables[0].columns.find((c) => c.name === 'status')!;
    expect(status.options?.map((o) => o.value)).toEqual(['planned', 'shipped']);
  });

  it('refuses to delete an option that cells use, naming how many', async () => {
    await editColumn('status');
    // The options are planned and shipped; both rows hold "shipped".
    await browser.execute(() => document.querySelectorAll<HTMLElement>('[data-testid="retype-column-option-remove"]')[1].click());
    await click('[data-testid="retype-column-confirm"]');
    await dialogError('retype-column-dialog').waitForDisplayed({ timeout: 5_000 });
    const why = await dialogError('retype-column-dialog').getText();
    expect(why).toContain('"shipped"');
    expect(why).toContain('2 cells');
    await click('[data-testid="retype-column-cancel"]');
    await tb('retype-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    const status = (await readDb()).tables[0].columns.find((c) => c.name === 'status')!;
    expect(status.options?.map((o) => o.value)).toEqual(['planned', 'shipped']);
  });

  it('refuses to turn multiple off while a cell has several values', async () => {
    await editColumn('tags');
    await click('[data-testid="retype-column-multiple"]');
    await click('[data-testid="retype-column-confirm"]');
    await dialogError('retype-column-dialog').waitForDisplayed({ timeout: 5_000 });
    expect(await dialogError('retype-column-dialog').getText()).toContain('stays multiple');
    await click('[data-testid="retype-column-cancel"]');
    await tb('retype-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    expect((await readDb()).tables[0].columns.find((c) => c.name === 'tags')!.multiple).toBe(true);
  });

  it('keeps a property with an unknown prefix and warns about it in the column dialog', async () => {
    await editColumn('released');
    await click('[data-testid="retype-column-meaning"]');
    await tb('retype-column-meaning-body').waitForDisplayed({ timeout: 5_000 });
    await tb('retype-column-property').click();
    await $('[data-testid="retype-column-property-filter"]').waitForDisplayed({ timeout: 5_000 });
    await replaceText('[data-testid="retype-column-property-filter"]', 'zz:released');
    await click('[data-testid="retype-column-property-custom"]');
    await browser.waitUntil(async () => (await tb('retype-column-property').getAttribute('data-value')) === 'zz:released', { timeout: 5_000 });
    await click('[data-testid="retype-column-confirm"]');
    await tb('retype-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    // Kept as written, and the grid reports it.
    expect((await readDb()).tables[0].columns.find((c) => c.name === 'released')!.property).toBe('zz:released');
    await browser.waitUntil(async () => (await tb('database-warnings').getText()).includes('zz'), { timeout: 5_000, timeoutMsg: 'the grid did not report the unknown prefix' });

    // The column dialog names the prefix next to the Meaning section.
    await editColumn('released');
    await tb('retype-column-warnings').waitForDisplayed({ timeout: 5_000 });
    expect(await tb('retype-column-warnings').getText()).toContain('"zz"');
    await click('[data-testid="retype-column-cancel"]');
    await tb('retype-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('shows the Meaning section with the stored property and class', async () => {
    await click('th[data-column="gpu"] [data-testid="database-column-menu"]');
    await chooseMenu('column.type');
    await tb('retype-column-dialog').waitForDisplayed({ timeout: 5_000 });
    await click('[data-testid="retype-column-meaning"]');
    await tb('retype-column-meaning-body').waitForDisplayed({ timeout: 5_000 });
    expect(await tb('retype-column-property').getAttribute('data-value')).toBe('hw:gpu');
    expect(await tb('retype-column-class').getAttribute('data-value')).toBe('hw:GPU');
    await click('[data-testid="retype-column-cancel"]');
    await tb('retype-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('picks a page of the column class and creates a new one as that class', async () => {
    await editCell(0, 'gpu');
    await tb('multi-picker').waitForDisplayed({ timeout: 5_000 });
    await click('[data-testid="multi-add"]');
    await tb('ref-picker-search').waitForDisplayed({ timeout: 5_000 });
    // Only pages of the class are offered: the list is narrowed, not the note of a fallback.
    try {
      await browser.waitUntil(() => browser.execute(() => !document.querySelector('[data-testid="ref-picker-note"]')), { timeout: 20_000 });
    } catch {
      const note = await browser.execute(() => document.querySelector('[data-testid="ref-picker-note"]')?.textContent);
      throw new Error(`the picker never narrowed to the class: ${note}`);
    }
    const offered = await browser.execute(() => [...document.querySelectorAll('[data-testid="ref-picker-option"]')].map((o) => o.textContent?.trim()));
    expect(offered).not.toContain('Ryzen 9');

    await replaceText('[data-testid="ref-picker-search"]', 'Brand new GPU');
    await browser.waitUntil(
      () => browser.execute(() => document.querySelector('[data-testid="ref-picker-extra"][data-extra="create"]')?.textContent?.trim() === 'Create «Brand new GPU» as hw:GPU'),
      { timeout: 5_000, timeoutMsg: 'no "Create" offer for the typed title' },
    );
    await click('[data-testid="ref-picker-extra"][data-extra="create"]');
    await browser.waitUntil(
      () => browser.execute(() => [...document.querySelectorAll('[data-testid="multi-chip"]')].some((c) => c.textContent?.includes('Brand new GPU'))),
      { timeout: 10_000, timeoutMsg: 'the new page was not added to the cell' },
    );
    await click('[data-testid="multi-done"]');

    await browser.waitUntil(async () => ((await stored(0, 'gpu')) ?? '').split('\n').length === 2, {
      timeout: 10_000,
      timeoutMsg: 'the new page was not saved in the cell',
    });
    const values = (await stored(0, 'gpu'))!.split('\n');
    expect(values[0]).toBe(`cerbo:///${GPU_PAGE_UUID}`);
    // The new page is a page of the class, and the other page is not.
    // The index may be busy with the edit's reindex for a moment, which lists every page unfiltered.
    await browser.waitUntil(async () => (await pagesOfClass('hw:GPU')).filtered, {
      timeout: 15_000,
      interval: 500,
      timeoutMsg: 'the index never answered for hw:GPU',
    });
    const { pages } = await pagesOfClass('hw:GPU');
    expect(pages.map((p) => p.title)).toEqual(expect.arrayContaining(['RTX 4090', 'Brand new GPU']));
    expect(pages.map((p) => p.uuid)).not.toContain(CPU_PAGE_UUID);
    expect(values[1]).toBe(`cerbo:///${pages.find((p) => p.title === 'Brand new GPU')!.uuid}`);
  });

  it('sets the class of the table', async () => {
    const setClass = async (cls: string) => {
      await click('[data-testid="database-table-menu"]');
      await chooseMenu('table.class');
      await tb('table-class-dialog').waitForDisplayed({ timeout: 5_000 });
      await tb('table-class').click();
      const option = $(`[data-testid="table-class-option"][data-value="${cls}"]`);
      await option.waitForDisplayed({ timeout: 5_000 });
      await option.click();
      await click('[data-testid="table-class-confirm"]');
      await tb('table-class-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    };
    await setClass('hw:CPU');
    await browser.waitUntil(async () => (await readDb()).tables[0].class === 'hw:CPU', {
      timeout: 5_000,
      timeoutMsg: 'the table class did not change to hw:CPU',
    });
    expect(await tableClass()).toBe('hw:CPU');
    await setClass('hw:Computer');
    await browser.waitUntil(async () => (await readDb()).tables[0].class === 'hw:Computer', {
      timeout: 5_000,
      timeoutMsg: 'the table class did not go back to hw:Computer',
    });
  });

  describe('on a phone', () => {
    before(async () => {
      await asPhone();
    });
    after(async () => {
      await asDesktop();
    });

    it('sets a choice, several values and a duration in the row form', async () => {
      await click(cell(0, 'name'));
      await tb('row-form-dialog').waitForDisplayed({ timeout: 5_000 });

      await expectReachable('[data-testid="row-field"][data-column="status"]');
      await click('[data-testid="row-field"][data-column="status"]');
      await expectOnScreen('[data-testid="ref-picker-option"][data-value="planned"]');
      await click('[data-testid="ref-picker-option"][data-value="planned"]');

      await expectReachable('[data-testid="row-field"][data-column="tags"]');
      await click('[data-testid="row-field"][data-column="tags"]');
      await tb('multi-picker').waitForDisplayed({ timeout: 5_000 });
      await click('[data-testid="multi-add"]');
      await expectOnScreen('[data-testid="ref-picker-option"][data-value="linux"]');
      await click('[data-testid="ref-picker-option"][data-value="linux"]');
      await click('[data-testid="multi-done"]');

      await expectReachable('[data-testid="row-field"][data-column="uptime"]');
      await replaceText('[data-testid="row-field"][data-column="uptime"]', 'soon');
      await click('[data-testid="row-form-save"]');
      await tb('row-form-error').waitForExist({ timeout: 5_000 });

      await replaceText('[data-testid="row-field"][data-column="uptime"]', '3:15');
      await browser.waitUntil(
        () => browser.execute(() => document.querySelector('[data-testid="row-field-words"]')?.textContent?.trim() === '3 h 15 min'),
        { timeout: 5_000, timeoutMsg: 'the duration is not shown in words' },
      );
      await expectReachable('[data-testid="row-form-save"]');
      await click('[data-testid="row-form-save"]');
      await tb('row-form-dialog').waitForExist({ reverse: true, timeout: 10_000 });

      await waitStored(0, 'uptime', 'PT3H15M', 'the duration was not saved');
      await waitStored(0, 'status', 'planned', 'the choice was not saved');
      await waitStored(0, 'tags', 'gpu\nportable\nlinux', 'the several values were not saved');
    });

    it('reaches the row form buttons when the dialog is taller than the screen', async () => {
      await click(cell(0, 'name'));
      await tb('row-form-dialog').waitForDisplayed({ timeout: 5_000 });
      const undo = await enlarge('[data-testid="row-form-dialog"]');
      try {
        await expectReachable('[data-testid="row-form-save"]');
        await expectReachable('[data-testid="row-form-cancel"]');
      } finally {
        await undo();
      }
      await click('[data-testid="row-form-cancel"]');
      await tb('row-form-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('reaches the table class dialog and its options, also when it is taller than the screen', async () => {
      await click('[data-testid="database-table-menu"]');
      await chooseMenu('table.class');
      await tb('table-class-dialog').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="table-class-cancel"]');
      await expectOnScreen('[data-testid="table-class-confirm"]');

      await tb('table-class').click();
      await $$('[data-testid="table-class-option"]')[0].waitForDisplayed({ timeout: 5_000 });
      const first = await browser.execute(() => document.querySelector('[data-testid="table-class-option"]')!.getAttribute('data-value'));
      await expectOnScreen(`[data-testid="table-class-option"][data-value="${first}"]`);
      // Choosing a class only fills the dialog: nothing is saved before Save.
      await click(`[data-testid="table-class-option"][data-value="${first}"]`);
      await browser.waitUntil(async () => (await tb('table-class').getAttribute('data-value')) === first, { timeout: 5_000 });

      const undo = await enlarge('[data-testid="table-class-dialog"]');
      try {
        await expectReachable('[data-testid="table-class-confirm"]');
        await expectReachable('[data-testid="table-class-cancel"]');
      } finally {
        await undo();
      }
      await click('[data-testid="table-class-cancel"]');
      await tb('table-class-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('reaches the buttons of the column dialog with Meaning open, when it is taller than the screen', async () => {
      await click('[data-testid="database-add-column"]');
      await tb('add-column-dialog').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="add-column-cancel"]');
      await choose('add-column-type', 'number');
      await click('[data-testid="add-column-meaning"]');
      await tb('add-column-meaning-body').waitForDisplayed({ timeout: 5_000 });

      const undo = await enlarge('[data-testid="add-column-dialog"]');
      try {
        await expectReachable('[data-testid="add-column-unit-iri"]');
        await expectReachable('[data-testid="add-column-confirm"]');
        await expectReachable('[data-testid="add-column-cancel"]');
      } finally {
        await undo();
      }
      await click('[data-testid="add-column-cancel"]');
      await tb('add-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    });
  });
});
