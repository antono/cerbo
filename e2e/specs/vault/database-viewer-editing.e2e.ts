import { $, $$, browser, expect } from '@wdio/globals';
import { DATABASE_PAGE_UUID, DATABASE_UUID } from '../../fixtures/database.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable, expectScrollsToEnd, waitForSettled } from '../phone.ts';

// Spec `database-editing` (change `add-database-crud`, tasks 5.6 and 6.2):
// cells edited in the grid with strict types, rows added and deleted, tables
// and columns made, renamed, retyped and deleted from their menus, a new
// database from the New menu; on a phone, rows edited in the row form. The
// name holds `database-viewer` so the session writes the "Library" fixture
// (`e2e/fixtures/database.ts`).
//
// WebKitWebDriver reports no rendered text and its pointer clicks land off on
// a phone-sized window, so the steps click and read through the DOM.

type Db = { title: string; tables: { name: string; columns: { name: string; type: string; ref?: string }[]; ids: string[]; rows: string[][] }[] };

const tb = (id: string) => $(`[data-testid="${id}"]`);

/** The database as core reads it from its files. */
function readDb(uuid = DATABASE_UUID): Promise<Db> {
  return browser.execute(async (u) => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    return (await t.invoke('database_read', { uuid: u })) as Db;
  }, uuid);
}

/** Text of every cell of the shown table, by row (column names first). */
function cells(): Promise<string[][]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[data-testid="database-table"] tr')].map((tr) =>
      [...tr.querySelectorAll('th .col-name, td[role="gridcell"]')].map((c) => (c.textContent ?? '').trim()),
    ),
  );
}

async function waitForCells(check: (c: string[][]) => boolean, what: string) {
  await browser.waitUntil(async () => check(await cells()), { timeout: 10_000, timeoutMsg: `${what}: ${JSON.stringify(await cells())}` });
}

/** Click through the DOM (see above). */
async function click(selector: string) {
  await $(selector).waitForExist({ timeout: 10_000 });
  await browser.execute((s) => document.querySelector<HTMLElement>(s)!.click(), selector);
}

const cell = (row: number, column: string) =>
  `[data-testid="database-table"] tbody tr:nth-child(${row + 1}) td[data-column="${column}"]`;

/** Start editing a cell as a double click does. */
async function editCell(row: number, column: string) {
  await $(cell(row, column)).waitForExist({ timeout: 10_000 });
  await browser.execute((s) => document.querySelector(s)!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), cell(row, column));
}

/** Put `text` in the cell editor and press `key`. */
async function typeInCell(text: string, key = 'Enter') {
  const input = tb('database-cell-input');
  await input.waitForExist({ timeout: 5_000 });
  await browser.execute((t) => {
    const el = document.querySelector<HTMLInputElement>('[data-testid="database-cell-input"]')!;
    el.focus();
    el.value = t;
  }, text);
  await browser.keys(key);
}

async function chooseMenu(action: string) {
  await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
  await click(`.row-menu .menu-item[data-action="${action}"]`);
}

async function confirm() {
  const button = $('.confirm-modal .btn-danger');
  await button.waitForDisplayed({ timeout: 10_000 });
  await browser.execute(() => document.querySelector<HTMLElement>('.confirm-modal .btn-danger')!.click());
  await button.waitForExist({ reverse: true, timeout: 10_000 });
}

/** Choose `value` in the OptionSelect with test id `testid`. */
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

function tabs(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[data-testid="database-table-tab"]')].map((t) => t.firstChild?.textContent?.trim() ?? ''),
  );
}

async function openLibrary() {
  const page = $(`.page-list .item.page[data-uuid="${DATABASE_PAGE_UUID}"] .page-btn`);
  await page.waitForExist({ timeout: 30_000 });
  await browser.waitUntil(
    async () => {
      if (await $('[data-cerbo-link]').isExisting()) return true;
      await browser.execute((u) => document.querySelector<HTMLElement>(`.page-list .item.page[data-uuid="${u}"] .page-btn`)?.click(), DATABASE_PAGE_UUID);
      await browser.pause(500);
      return $('[data-cerbo-link]').isExisting();
    },
    { timeout: 20_000, interval: 250, timeoutMsg: 'the page "Reading" never showed its link' },
  );
  await browser.execute(() => document.querySelector<HTMLElement>('[data-cerbo-link]')!.click());
  await $('[data-testid="database-table"]').waitForExist({ timeout: 10_000 });
}

describe('database editing', () => {
  before(async () => {
    await asDesktop();
    await openLibrary();
  });

  it('saves an edited cell to the table file', async () => {
    await editCell(1, 'title');
    await typeInCell('The Cyberiad (1965)');
    await waitForCells((c) => c[2]?.[0] === 'The Cyberiad (1965)', 'the cell never showed the new title');
    const db = await readDb();
    expect(db.tables[0].rows[1][0]).toBe('The Cyberiad (1965)');
    // The fixture had ids: they are kept.
    expect(db.tables[0].ids).toEqual(['b1', 'b2']);
  });

  it('refuses a value that does not fit the column type and saves nothing', async () => {
    await editCell(0, 'pages');
    await typeInCell('many');
    await tb('database-message').waitForExist({ timeout: 5_000 });
    const message = await browser.execute(() => document.querySelector('[data-testid="database-message"]')?.textContent ?? '');
    expect(message).toContain('expected a number');
    // Still editing, the value kept so it can be fixed.
    expect(await tb('database-cell-input').isExisting()).toBe(true);
    await browser.keys('Escape');
    await tb('database-cell-input').waitForExist({ reverse: true, timeout: 5_000 });
    expect((await readDb()).tables[0].rows[0][2]).toBe('137');
  });

  it('moves with the keyboard and starts editing by typing', async () => {
    await browser.execute((s) => document.querySelector<HTMLElement>(s)!.click(), cell(0, 'title'));
    // One key per call: WebDriver drops a key repeated in one call.
    for (const key of ['ArrowDown', 'ArrowRight', 'ArrowRight']) await browser.keys(key);
    await browser.waitUntil(
      () => browser.execute(() => document.querySelector('td.selected')?.getAttribute('data-column')),
      { timeout: 5_000 },
    ).then((c) => expect(c).toBe('pages'));
    await browser.keys('3');
    await typeInCell('300', 'Tab');
    await waitForCells((c) => c[2]?.[2] === '300', 'pages never became 300');
    expect((await readDb()).tables[0].rows[1][2]).toBe('300');
  });

  it('points a ref cell at another row, or at none', async () => {
    await editCell(0, 'author');
    await tb('ref-picker').waitForExist({ timeout: 5_000 });
    await click('[data-testid="ref-picker-option"][data-value=""]');
    await waitForCells((c) => c[1]?.[1] === '', 'the author never cleared');
    expect((await readDb()).tables[0].rows[0][1]).toBe('');
    await editCell(0, 'author');
    await click('[data-testid="ref-picker-option"][data-value="a1"]');
    await waitForCells((c) => c[1]?.[1] === 'Stanisław Lem', 'the author never came back');
  });

  it('adds a row, edits it at once, and deletes it after asking', async () => {
    await click('[data-testid="database-add-row"]');
    await typeInCell('Fiasco');
    await waitForCells((c) => c.length === 4 && c.some((r) => r[0] === 'Fiasco'), 'the new row never showed');
    let db = await readDb();
    expect(db.tables[0].rows).toHaveLength(3);
    // A new id, a UUIDv7; rows are kept in id order, so it sorts before b1.
    const id = db.tables[0].ids[db.tables[0].rows.findIndex((r) => r[0] === 'Fiasco')];
    expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-/);

    await click(`[data-testid="database-table"] tr[data-row-id="${id}"] [data-testid="database-row-menu"]`);
    await chooseMenu('row.delete');
    await confirm();
    await waitForCells((c) => c.length === 3, 'the row was not deleted');
    db = await readDb();
    expect(db.tables[0].rows.map((r) => r[0])).toEqual(['Solaris, a novel', 'The Cyberiad (1965)']);
  });

  it('adds a column of each type', async () => {
    const add = async (name: string, type: string, ref?: string) => {
      await click('[data-testid="database-add-column"]');
      await tb('add-column-dialog').waitForDisplayed({ timeout: 5_000 });
      await browser.execute((n) => {
        document.querySelector<HTMLInputElement>('[data-testid="add-column-name"]')!.focus();
        document.execCommand('insertText', false, n);
      }, name);
      await choose('add-column-type', type);
      if (ref) await choose('add-column-ref', ref);
      await click('[data-testid="add-column-confirm"]');
      await tb('add-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    };
    await browser.execute(() => (document.querySelectorAll<HTMLElement>('[data-testid="database-table-tab"]')[1]).click());
    await waitForCells((c) => c[0]?.[0] === 'name', 'the authors table is not shown');
    await add('bio', 'string');
    await add('born', 'date');
    await add('alive', 'bool');
    await add('mentor', 'ref', 'authors');
    await add('profile', 'page');
    const authors = (await readDb()).tables[1];
    expect(authors.columns.map((c) => [c.name, c.type, c.ref ?? ''])).toEqual([
      ['name', 'string', ''],
      ['bio', 'string', ''],
      ['born', 'date', ''],
      ['alive', 'bool', ''],
      ['mentor', 'ref', 'authors'],
      ['profile', 'page', ''],
    ]);
    // A date that is not one is refused; a bool toggles on Space.
    await editCell(0, 'born');
    await typeInCell('12 Sept 1921');
    await tb('database-message').waitForExist({ timeout: 5_000 });
    await browser.keys('Escape');
    await editCell(0, 'born');
    await typeInCell('1921-09-12');
    await waitForCells((c) => c[1]?.[2] === '1921-09-12', 'the date never saved');
    await browser.execute((s) => document.querySelector<HTMLElement>(s)!.click(), cell(0, 'alive'));
    await browser.waitUntil(async () => (await readDb()).tables[1].rows[0][3] === 'true', {
      timeout: 5_000,
      timeoutMsg: 'the bool did not toggle',
    });
    await browser.execute(() => (document.querySelectorAll<HTMLElement>('[data-testid="database-table-tab"]')[0]).click());
    await waitForCells((c) => c[0]?.[0] === 'title', 'the books table is not shown');
  });

  it('adds, renames, retypes and deletes a column', async () => {
    await click('[data-testid="database-add-column"]');
    await tb('add-column-dialog').waitForDisplayed({ timeout: 5_000 });
    await browser.execute(() => {
      const el = document.querySelector<HTMLInputElement>('[data-testid="add-column-name"]')!;
      el.focus();
      document.execCommand('insertText', false, 'year');
    });
    await choose('add-column-type', 'number');
    await click('[data-testid="add-column-confirm"]');
    await tb('add-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    await waitForCells((c) => c[0].includes('year'), 'the column never showed');
    expect((await readDb()).tables[0].columns.map((c) => [c.name, c.type])).toContainEqual(['year', 'number']);

    // A type the values do not fit is refused, and the dialog says why.
    await click('th[data-column="title"] [data-testid="database-column-menu"]');
    await chooseMenu('column.type');
    await choose('retype-column-type', 'number');
    await click('[data-testid="retype-column-confirm"]');
    await browser.waitUntil(
      () => browser.execute(() => document.querySelector('[data-testid="retype-column-dialog"] [role="alert"]')?.textContent ?? ''),
      { timeout: 5_000, timeoutMsg: 'no refusal shown' },
    ).then((t) => expect(t).toContain('keeps its type'));
    await click('[data-testid="retype-column-cancel"]');
    expect((await readDb()).tables[0].columns[0].type).toBe('string');

    await click('th[data-column="year"] [data-testid="database-column-menu"]');
    await chooseMenu('column.rename');
    await tb('rename-column-input').waitForDisplayed({ timeout: 5_000 });
    await browser.execute(() => document.execCommand('insertText', false, 'published'));
    await click('[data-testid="rename-column-confirm"]');
    await waitForCells((c) => c[0].includes('published') && !c[0].includes('year'), 'the column was not renamed');

    await click('th[data-column="published"] [data-testid="database-column-menu"]');
    await chooseMenu('column.delete');
    await confirm();
    await waitForCells((c) => !c[0].includes('published'), 'the column was not deleted');
    expect((await readDb()).tables[0].columns.map((c) => c.name)).toEqual(['title', 'author', 'pages', 'notes']);
  });

  it('adds, renames and deletes a table', async () => {
    await click('[data-testid="database-add-table"]');
    await browser.waitUntil(async () => (await tabs()).includes('Table'), { timeout: 5_000, timeoutMsg: 'no new table' });
    await waitForCells((c) => c[0]?.[0] === 'Name', 'the new table is not shown');

    await click('[data-testid="database-table-menu"]');
    await chooseMenu('table.rename');
    await tb('rename-table-input').waitForDisplayed({ timeout: 5_000 });
    await browser.execute(() => document.execCommand('insertText', false, 'genres'));
    await click('[data-testid="rename-table-confirm"]');
    await browser.waitUntil(async () => (await tabs()).join() === 'books,authors,genres', {
      timeout: 5_000,
      timeoutMsg: 'the table was not renamed',
    });

    // A table another table points to cannot be deleted.
    await browser.execute(() => (document.querySelectorAll<HTMLElement>('[data-testid="database-table-tab"]')[1]).click());
    await click('[data-testid="database-table-menu"]');
    await chooseMenu('table.delete');
    await confirm();
    await tb('database-message').waitForExist({ timeout: 5_000 });
    expect((await readDb()).tables.map((t) => t.name)).toContain('authors');

    await browser.execute(() => (document.querySelectorAll<HTMLElement>('[data-testid="database-table-tab"]')[2]).click());
    await click('[data-testid="database-table-menu"]');
    await chooseMenu('table.delete');
    await confirm();
    await browser.waitUntil(async () => (await tabs()).join() === 'books,authors', { timeout: 5_000, timeoutMsg: 'not deleted' });
    expect((await readDb()).tables.map((t) => t.name)).toEqual(['books', 'authors']);
  });

  it('makes a new database from the New menu, its title ready to type', async () => {
    await tb('toolbar-new').click();
    await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
    await $('.row-menu .menu-item[data-action="new:database"]').click();
    await tb('viewer-title-input').waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(
      () =>
        browser.execute(() => {
          const el = document.activeElement as HTMLInputElement | null;
          return el?.dataset.testid === 'viewer-title-input' && el.value.slice(el.selectionStart ?? 0, el.selectionEnd ?? 0) === 'Untitled database';
        }),
      { timeout: 10_000, timeoutMsg: '"Untitled database" is not selected' },
    );
    await browser.execute(() => document.execCommand('insertText', false, 'Recipes'));
    await browser.keys('Enter');
    const shownTitle = () => browser.execute(() => document.querySelector('[data-testid="viewer-title"]')?.textContent?.trim());
    await browser.waitUntil(async () => (await shownTitle()) === 'Recipes', {
      timeout: 10_000,
      timeoutMsg: 'the title shows something else than Recipes',
    });
    expect(await tabs()).toEqual(['Table']);
    expect((await cells())[0]).toEqual(['Name']);
    // It shows in the tree.
    await browser.waitUntil(
      () =>
        browser.execute(() =>
          [...document.querySelectorAll('.page-list .label')].some((l) => l.textContent?.trim() === 'Recipes'),
        ),
      { timeout: 10_000, timeoutMsg: 'the database is not in the tree' },
    );
  });

  describe('on a phone', () => {
    before(async () => {
      // Open it at desktop size, where the tree shows the page with the link.
      await openLibrary();
      await asPhone();
    });
    after(async () => {
      await asDesktop();
    });

    it('scrolls the grid and reaches Add row', async () => {
      await expectScrollsToEnd('[data-testid="database-grid-wrap"]');
      await expectReachable('[data-testid="database-add-row"]');
    });

    it('adds a row through the row form', async () => {
      await click('[data-testid="database-add-row"]');
      await tb('row-form-dialog').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="row-form-save"]');
      await browser.execute(() => {
        const el = document.querySelector<HTMLInputElement>('[data-testid="row-field"][data-column="title"]')!;
        el.focus();
        document.execCommand('insertText', false, 'Eden');
      });
      // A wrong number marks its field and saves nothing.
      await browser.execute(() => {
        const el = document.querySelector<HTMLInputElement>('[data-testid="row-field"][data-column="pages"]')!;
        el.focus();
        document.execCommand('insertText', false, 'lots');
      });
      await click('[data-testid="row-form-save"]');
      await tb('row-form-error').waitForExist({ timeout: 5_000 });
      expect((await readDb()).tables[0].rows).toHaveLength(2);
      await browser.execute(() => {
        const el = document.querySelector<HTMLInputElement>('[data-testid="row-field"][data-column="pages"]')!;
        el.focus();
        el.select();
        document.execCommand('insertText', false, '137');
      });
      await click('[data-testid="row-form-save"]');
      await tb('row-form-dialog').waitForExist({ reverse: true, timeout: 5_000 });
      await waitForCells((c) => c.some((r) => r[0] === 'Eden' && r[2] === '137'), 'the row from the form never showed');
    });

    it('opens a row in the form on a tap, reaches its buttons and deletes it', async () => {
      const row = await browser.execute(() =>
        [...document.querySelectorAll('[data-testid="database-table"] tbody tr')].findIndex(
          (tr) => tr.querySelector('td[data-column="title"]')?.textContent?.trim() === 'Eden',
        ),
      );
      await click(cell(row, 'title'));
      await tb('row-form-dialog').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="row-form-delete"]');
      const undo = await enlarge('[data-testid="row-form-dialog"]');
      try {
        await expectReachable('[data-testid="row-form-save"]');
        await expectReachable('[data-testid="row-form-delete"]');
      } finally {
        await undo();
      }
      await click('[data-testid="row-form-delete"]');
      await confirm();
      await waitForCells((c) => !c.some((r) => r[0] === 'Eden'), 'the row was not deleted');
      expect((await readDb()).tables[0].rows).toHaveLength(2);
    });

    it('reaches Database in the drawer New menu', async () => {
      await tb('toolbar-left-panel').click();
      await waitForSettled('[data-testid="tree-drawer"]');
      await tb('drawer-new').click();
      await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('.row-menu .menu-item[data-action="new:database"]');
      await browser.keys('Escape');
      await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
      if (await tb('tree-drawer').isExisting()) await browser.keys('Escape');
    });

    it('reaches the table and column menus', async () => {
      await click('[data-testid="database-table-menu"]');
      await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('.row-menu .menu-item[data-action="table.delete"]');
      await browser.keys('Escape');
      await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
      await click('th[data-column="notes"] [data-testid="database-column-menu"]');
      await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('.row-menu .menu-item[data-action="column.delete"]');
      await browser.keys('Escape');
      await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('reaches the column dialog buttons, also when it is taller than the screen', async () => {
      await click('[data-testid="database-add-column"]');
      await tb('add-column-dialog').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="add-column-confirm"]');
      const undo = await enlarge('[data-testid="add-column-dialog"]');
      try {
        await expectReachable('[data-testid="add-column-confirm"]');
      } finally {
        await undo();
      }
      await click('[data-testid="add-column-cancel"]');
      await tb('add-column-dialog').waitForExist({ reverse: true, timeout: 5_000 });
      expect(await $$('[data-testid="database-table-tab"]').length).toBe(2);
    });
  });
});
