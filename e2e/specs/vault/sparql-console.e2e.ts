import { $, browser, expect } from '@wdio/globals';

// SPARQL console (`sparql.console`, Ctrl+Shift+E): the example query on first
// open, Run and Ctrl+Enter, a table with page links that open the page, ASK
// and CONSTRUCT results, the error for a bad or a writing query, the query
// kept for the next open, and Escape / the hotkey to close.
//
// The fixture vault holds one page, "Index". WebKitWebDriver reports no
// rendered text, so the assertions read the DOM.

const consoleModal = () => $('.console-modal');
const queryInput = () => $('.console-modal .query-input');
const runButton = () => $('.console-modal .run-btn');

async function openConsole() {
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys(['Control', 'Shift', 'e']);
  await queryInput().waitForDisplayed({ timeout: 10_000 });
}

async function closeConsole() {
  await browser.keys('Escape');
  await consoleModal().waitForExist({ reverse: true, timeout: 10_000 });
}

/** Replace the query text through the textarea, as typing would. */
async function setQuery(text: string) {
  await browser.execute((t) => {
    const ta = document.querySelector<HTMLTextAreaElement>('.console-modal .query-input')!;
    ta.focus();
    ta.select();
    document.execCommand('insertText', false, t);
  }, text);
  // `toHaveValue` trims, so a whitespace-only query would compare as empty.
  expect(await queryInput().getValue()).toBe(text);
}

function text(selector: string): Promise<string | null> {
  return browser.execute((s) => document.querySelector(s)?.textContent ?? null, selector);
}

function tableRows(): Promise<string[][]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('.console-modal tbody tr'), (tr) =>
      Array.from(tr.querySelectorAll('td'), (td) => (td.textContent ?? '').trim()),
    ),
  );
}

describe('SPARQL console', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  });

  it('opens with the example query, focused, and an empty result area', async () => {
    await openConsole();
    await expect($('#sparql-console-title')).toHaveElementProperty('textContent', 'SPARQL Console');
    const value = await queryInput().getValue();
    expect(value).toContain('SELECT ?page ?title');
    expect(value).toContain('schema:name');
    await browser.waitUntil(() => browser.execute(() => document.activeElement?.classList.contains('query-input')), {
      timeout: 10_000,
      timeoutMsg: 'the query field does not have focus',
    });
    expect(await text('.console-modal .results .empty')).toBe('Run a query to see results.');
  });

  it('runs the example with the Run button: one row, the Index page as a link', async () => {
    // The index is built in the background after the vault opens: run again
    // until the page is in it.
    await browser.waitUntil(
      async () => {
        await runButton().click();
        await browser.pause(300);
        return (await tableRows()).length === 1;
      },
      { timeout: 30_000, interval: 500, timeoutMsg: 'the example query never returned the Index page' },
    );
    expect(await text('.console-modal thead')).toContain('page');
    expect(await text('.console-modal thead')).toContain('title');
    expect(await text('.console-modal .status')).toContain('1 row');
    const link = $('.console-modal .page-link');
    await expect(link).toHaveElementProperty('textContent', 'Index');
    expect(await link.getAttribute('title')).toMatch(/^cerbo:\/\/.*\/ba079793-b2ff-4ca6-ba88-8764ce6668c3$/);
    expect((await tableRows())[0][1]).toContain('Index');
  });

  it('runs with Ctrl+Enter and shows "No results." for an empty table', async () => {
    await setQuery('SELECT ?s WHERE { ?s schema:name "No such page 137" }');
    await browser.keys(['Control', 'Enter']);
    await browser.waitUntil(async () => (await text('.console-modal .results .empty')) === 'No results.', {
      timeout: 10_000,
      timeoutMsg: 'no empty-table message',
    });
    expect(await text('.console-modal .status')).toContain('0 rows');
  });

  it('shows true for an ASK query', async () => {
    await setQuery('ASK { ?s schema:name "Index" }');
    await browser.keys(['Control', 'Enter']);
    await browser.waitUntil(async () => (await text('.console-modal .boolean')) === 'true', {
      timeout: 10_000,
      timeoutMsg: 'ASK did not answer true',
    });
  });

  it('shows Turtle for a CONSTRUCT query', async () => {
    await setQuery('CONSTRUCT { ?s schema:name ?n } WHERE { ?s schema:name ?n }');
    await browser.keys(['Control', 'Enter']);
    await browser.waitUntil(async () => ((await text('.console-modal .turtle')) ?? '').includes('Index'), {
      timeout: 10_000,
      timeoutMsg: 'CONSTRUCT showed no Turtle with the page name',
    });
  });

  it('shows an error for a query that does not parse', async () => {
    await setQuery('SELECT WHERE {');
    await browser.keys(['Control', 'Enter']);
    const error = $('.console-modal .error[role="alert"]');
    await error.waitForExist({ timeout: 10_000 });
    expect(((await error.getProperty('textContent')) ?? '').toString().length).toBeGreaterThan(0);
    // The previous result is gone.
    expect(await $('.console-modal .turtle').isExisting()).toBe(false);
  });

  it('refuses a query that would write', async () => {
    await setQuery('INSERT DATA { <cerbo:///x> schema:name "x" }');
    await browser.keys(['Control', 'Enter']);
    const error = $('.console-modal .error[role="alert"]');
    await error.waitForExist({ timeout: 10_000 });
    await browser.waitUntil(async () => ((await text('.console-modal .error')) ?? '').includes('read-only'), {
      timeout: 10_000,
      timeoutMsg: 'no read-only error',
    });
  });

  it('disables Run for an empty query', async () => {
    await setQuery('   ');
    await expect(runButton()).toBeDisabled();
  });

  it('closes with Ctrl+Shift+E and keeps the last query run for the next open', async () => {
    const last = 'SELECT ?t WHERE { ?p schema:name ?t }';
    await setQuery(last);
    await browser.keys(['Control', 'Enter']);
    await browser.waitUntil(async () => (await tableRows()).length >= 1, { timeout: 10_000 });

    await browser.keys(['Control', 'Shift', 'e']);
    await consoleModal().waitForExist({ reverse: true, timeout: 10_000 });

    await openConsole();
    await expect(queryInput()).toHaveValue(last);
  });

  it('opens the page from a result link and closes the console', async () => {
    await setQuery('SELECT ?page WHERE { ?page schema:name "Index" }');
    await browser.keys(['Control', 'Enter']);
    const link = $('.console-modal .page-link');
    await link.waitForDisplayed({ timeout: 10_000 });
    await link.click();
    await consoleModal().waitForExist({ reverse: true, timeout: 10_000 });
    await browser.waitUntil(
      async () => ((await $('[data-testid="toolbar-page-menu"]').getProperty('textContent')) ?? '').toString().trim() === 'Index',
      { timeout: 10_000, timeoutMsg: 'Index did not open' },
    );
  });

  it('closes with Escape', async () => {
    await openConsole();
    await closeConsole();
  });
});
