import { $, browser, expect } from '@wdio/globals';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { createPage } from './new-page-helpers.ts';
import { editorInput, editorText, preview, selectAllInEditor, typeInEditor } from '../editor-helpers.ts';

// Preview rendering of the fixture "Index" page: HackMD annotations
// (`[Berlin]{schema:Place}`) as mentions with the type in their tooltip, an
// unknown prefix marked unresolved, escaped brackets left as text; and task
// list checkboxes that toggle from the preview and save the page.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const pageFile = () => join(sessionVaultDir(), 'vault', INDEX_UUID, 'page.md');

const PAGE = [
  '# Index',
  '',
  'Visited [Berlin]{schema:Place} with [Ada]{schema:Person}.',
  '',
  'A [Thing]{nope:Widget} of an unknown prefix, and \\[Not]{schema:Place} a mention.',
  '',
  '- [ ] Write the spec',
  '- [x] Build the app',
  '- [ ] Run it',
  '',
  'Back to [[Phone Target]] or the [index](cerbo:///' + INDEX_UUID + ').',
  '',
].join('\n');

const modeToggle = () => $('[data-testid="floating-mode"]');

async function toMode(target: 'write' | 'preview') {
  if ((await modeToggle().getAttribute('data-mode')) !== target) await modeToggle().click();
  await browser.waitUntil(async () => (await modeToggle().getAttribute('data-mode')) === target, { timeout: 10_000 });
  if (target === 'write') await editorInput().waitForDisplayed({ timeout: 10_000 });
  else await preview().waitForExist({ timeout: 10_000 });
}

interface Mention {
  text: string;
  type: string | null;
  iri: string | null;
  title: string | null;
  unresolved: boolean;
}

function mentions(): Promise<Mention[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="page-preview"] span.mention'), (el) => ({
      text: el.textContent ?? '',
      type: el.getAttribute('data-mention-type'),
      iri: el.getAttribute('data-mention-iri'),
      title: el.getAttribute('title'),
      unresolved: el.classList.contains('unresolved'),
    })),
  );
}

function checkboxes(): Promise<boolean[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll<HTMLInputElement>('[data-testid="page-preview"] input[type="checkbox"]'), (c) => c.checked),
  );
}

function readPage(): string {
  return readFileSync(pageFile(), 'utf8');
}

/**
 * Where a real click lands on the `n`th task item (0-based): the middle of its
 * text, or the empty part of its line right of the text.
 */
async function taskPoint(n: number, where: 'text' | 'line'): Promise<{ x: number; y: number }> {
  const point = (await browser.execute(
    (i, w) => {
      const li = document.querySelectorAll<HTMLElement>('[data-testid="page-preview"] li.task-list-item')[i];
      li?.scrollIntoView({ block: 'center' });
      const text = Array.from(li?.childNodes ?? []).find((c) => c.nodeType === Node.TEXT_NODE && c.textContent!.trim());
      if (!li || !text) return null;
      const r = document.createRange();
      r.selectNodeContents(text);
      const t = r.getBoundingClientRect();
      const y = Math.round((t.top + t.bottom) / 2);
      if (w === 'text') return { x: Math.round((t.left + t.right) / 2), y };
      const right = li.getBoundingClientRect().right;
      return right - t.right > 12 ? { x: Math.round((t.right + right) / 2), y } : null;
    },
    n,
    where,
  )) as { x: number; y: number } | null;
  if (!point) throw new Error(`no ${where} point on task ${n}`);
  return point;
}

async function clickAt(p: { x: number; y: number }) {
  await browser.action('pointer').move({ origin: 'viewport', ...p }).down({ button: 0 }).up({ button: 0 }).perform();
}

/** A click on the task's text and on the rest of its line leaves it alone. */
async function expectTextClicksKeep(n: number) {
  const states = await checkboxes();
  const page = readPage();
  await clickAt(await taskPoint(n, 'text'));
  // Apart in time too, so the two clicks are no double click.
  await browser.pause(800);
  await clickAt(await taskPoint(n, 'line'));
  // Give a stray toggle the time it would take to show and save.
  await browser.pause(1_500);
  expect(await checkboxes()).toEqual(states);
  expect(readPage()).toBe(page);
}

describe('preview rendering', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await browser.execute(() => document.querySelector<HTMLElement>('.page-list .page-btn')!.click());
    await toMode('write');
    // Replace the page text as typing would, then let autosave write it.
    await selectAllInEditor();
    await typeInEditor(PAGE);
    await browser.waitUntil(() => readPage().includes('- [ ] Run it'), {
      timeout: 15_000,
      timeoutMsg: 'autosave never wrote the page',
    });
    await toMode('preview');
  });

  it('renders annotations as mentions with the type and its IRI in the tooltip', async () => {
    await browser.waitUntil(async () => (await mentions()).length === 3, {
      timeout: 10_000,
      timeoutMsg: 'expected three mentions',
    });
    const [berlin, ada] = await mentions();
    expect(berlin.text).toBe('Berlin');
    expect(berlin.type).toBe('schema:Place');
    expect(berlin.iri).toMatch(/^https?:\/\/schema\.org\/Place$/);
    expect(berlin.title).toBe(`schema:Place\n${berlin.iri}`);
    expect(berlin.unresolved).toBe(false);
    expect(ada.text).toBe('Ada');
    expect(ada.iri).toMatch(/schema\.org\/Person$/);
    // Mentions are never links.
    expect(await browser.execute(() => document.querySelectorAll('[data-testid="page-preview"] a span.mention').length)).toBe(0);
  });

  it('marks a mention with an unknown prefix as unresolved', async () => {
    const thing = (await mentions()).find((m) => m.text === 'Thing');
    expect(thing).toBeDefined();
    expect(thing!.unresolved).toBe(true);
    expect(thing!.iri).toBeNull();
    expect(thing!.title).toBe('nope:Widget\nUnknown prefix "nope" in this vault');
  });

  it('leaves escaped brackets as text', async () => {
    expect((await mentions()).some((m) => m.text === 'Not')).toBe(false);
    const text = await browser.execute(() => document.querySelector('[data-testid="page-preview"]')?.textContent ?? '');
    expect(text).toContain('[Not]{schema:Place}');
  });

  it('renders the task list as checkboxes', async () => {
    await browser.waitUntil(async () => (await checkboxes()).length === 3, { timeout: 10_000 });
    expect(await checkboxes()).toEqual([false, true, false]);
  });

  it('checks a task from the preview and saves the page', async () => {
    await browser.execute(() =>
      document.querySelectorAll<HTMLInputElement>('[data-testid="page-preview"] input[type="checkbox"]')[0].click(),
    );
    await browser.waitUntil(() => readPage().includes('- [x] Write the spec'), {
      timeout: 10_000,
      timeoutMsg: 'the checked task was not saved',
    });
    await browser.waitUntil(async () => (await checkboxes()).join() === 'true,true,false', { timeout: 10_000 });
    // Only that line changed.
    expect(readPage()).toContain('- [x] Build the app');
    expect(readPage()).toContain('- [ ] Run it');
  });

  it('unchecks a task from the preview and saves the page', async () => {
    await browser.execute(() =>
      document.querySelectorAll<HTMLInputElement>('[data-testid="page-preview"] input[type="checkbox"]')[1].click(),
    );
    await browser.waitUntil(() => readPage().includes('- [ ] Build the app'), {
      timeout: 10_000,
      timeoutMsg: 'the unchecked task was not saved',
    });
    await browser.waitUntil(async () => (await checkboxes()).join() === 'true,false,false', { timeout: 10_000 });
  });

  it('does not toggle a task by a click on its text or line', async () => {
    await expectTextClicksKeep(0);
    await expectTextClicksKeep(1);
    // The checkbox itself still toggles.
    await $('[data-testid="page-preview"] li.task-list-item:nth-of-type(3) input[type="checkbox"]').click();
    await browser.waitUntil(() => readPage().includes('- [x] Run it'), { timeout: 10_000, timeoutMsg: 'the checkbox click was not saved' });
    await $('[data-testid="page-preview"] li.task-list-item:nth-of-type(3) input[type="checkbox"]').click();
    await browser.waitUntil(() => readPage().includes('- [ ] Run it'), { timeout: 10_000, timeoutMsg: 'the second checkbox click was not saved' });
  });

  it('shows the toggled tasks in the editor text', async () => {
    await toMode('write');
    const value = await editorText();
    expect(value).toContain('- [x] Write the spec');
    expect(value).toContain('- [ ] Build the app');
  });
});

// The same preview on a phone: the checkbox and the links it uses lie on
// screen, a tap on a checkbox saves the page, a tap on a link opens its page.
// The page list is closed on a phone, so the pages are made on the desktop
// layout and the taps run on the phone one.
describe('preview rendering on a phone', () => {
  const TARGET = 'Phone Target';
  const openedTitle = async () => (await browser.execute(() => document.title.split(' — ')[0]));

  before(async () => {
    await asDesktop();
    // A second page that links back to Index.
    await createPage(TARGET);
    await selectAllInEditor();
    await typeInEditor(`# ${TARGET}\n\nBack to the [index](cerbo:///${INDEX_UUID}).\n`);
    await browser.waitUntil(
      () =>
        browser.execute(
          () => !!document.querySelector('.page-list .item.page.active[data-uuid]'),
        ),
      { timeout: 10_000 },
    );
    const uuid = await browser.execute(() => document.querySelector('.page-list .item.page.active')!.getAttribute('data-uuid')!);
    await browser.waitUntil(() => readFileSync(join(sessionVaultDir(), 'vault', uuid, 'page.md'), 'utf8').includes('Back to the'), {
      timeout: 15_000,
      timeoutMsg: 'autosave never wrote the target page',
    });
    // Back on Index, in the preview, on a phone.
    await browser.execute((id) => document.querySelector<HTMLElement>(`.page-list .item.page[data-uuid="${id}"] .page-btn`)?.click(), INDEX_UUID);
    await browser.waitUntil(async () => (await openedTitle()).includes('Index'), { timeout: 10_000 });
    await toMode('preview');
    await asPhone();
  });
  after(asDesktop);

  const reveal = (sel: string) => browser.execute((s) => document.querySelector(s)?.scrollIntoView({ block: 'center' }), sel);

  it('ticks and unticks a task by a click on its checkbox', async () => {
    await browser.waitUntil(async () => (await checkboxes()).length === 3, { timeout: 10_000 });
    const sel = '[data-testid="page-preview"] li.task-list-item:nth-of-type(3) input[type="checkbox"]';
    await reveal(sel);
    await expectOnScreen(sel);
    await $(sel).click();
    await browser.waitUntil(() => readPage().includes('- [x] Run it'), { timeout: 10_000, timeoutMsg: 'the checked task was not saved' });
    await browser.waitUntil(async () => (await checkboxes())[2] === true, { timeout: 10_000 });
    await reveal(sel);
    await $(sel).click();
    await browser.waitUntil(() => readPage().includes('- [ ] Run it'), { timeout: 10_000, timeoutMsg: 'the unchecked task was not saved' });
  });

  it('does not toggle a task by a tap on its text or line', async () => {
    await expectTextClicksKeep(2);
  });

  it('opens a page from a wikilink and comes back by a cerbo link', async () => {
    const wiki = '[data-testid="page-preview"] a.wikilink-resolved';
    await $(wiki).waitForExist({ timeout: 10_000 });
    await reveal(wiki);
    await expectOnScreen(wiki);
    await $(wiki).click();
    await browser.waitUntil(async () => (await openedTitle()).includes(TARGET), {
      timeout: 10_000,
      timeoutMsg: 'the wikilink did not open its page',
    });
    await toMode('preview');
    const link = '[data-testid="page-preview"] a[data-cerbo-link]';
    await $(link).waitForExist({ timeout: 10_000 });
    await reveal(link);
    await expectOnScreen(link);
    await $(link).click();
    await browser.waitUntil(async () => (await openedTitle()).includes('Index'), {
      timeout: 10_000,
      timeoutMsg: 'the cerbo link did not open Index',
    });
  });
});
