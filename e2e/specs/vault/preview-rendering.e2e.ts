import { $, browser, expect } from '@wdio/globals';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';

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
].join('\n');

const modeToggle = () => $('[data-testid="floating-mode"]');

async function toMode(target: 'write' | 'preview') {
  if ((await modeToggle().getAttribute('data-mode')) !== target) await modeToggle().click();
  await browser.waitUntil(async () => (await modeToggle().getAttribute('data-mode')) === target, { timeout: 10_000 });
  if (target === 'write') await $('.carta-input textarea').waitForDisplayed({ timeout: 10_000 });
  else await $('.carta-renderer').waitForExist({ timeout: 10_000 });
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
    Array.from(document.querySelectorAll('.carta-renderer span.mention'), (el) => ({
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
    Array.from(document.querySelectorAll<HTMLInputElement>('.carta-renderer input[type="checkbox"]'), (c) => c.checked),
  );
}

function readPage(): string {
  return readFileSync(pageFile(), 'utf8');
}

describe('preview rendering', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await browser.execute(() => document.querySelector<HTMLElement>('.page-list .page-btn')!.click());
    await toMode('write');
    // Replace the page text as typing would, then let autosave write it.
    await browser.execute((t) => {
      const ta = document.querySelector<HTMLTextAreaElement>('.carta-input textarea')!;
      ta.focus();
      ta.select();
      document.execCommand('insertText', false, t);
    }, PAGE);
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
    expect(await browser.execute(() => document.querySelectorAll('.carta-renderer a span.mention').length)).toBe(0);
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
    const text = await browser.execute(() => document.querySelector('.carta-renderer')?.textContent ?? '');
    expect(text).toContain('[Not]{schema:Place}');
  });

  it('renders the task list as checkboxes', async () => {
    await browser.waitUntil(async () => (await checkboxes()).length === 3, { timeout: 10_000 });
    expect(await checkboxes()).toEqual([false, true, false]);
  });

  it('checks a task from the preview and saves the page', async () => {
    await browser.execute(() =>
      document.querySelectorAll<HTMLInputElement>('.carta-renderer input[type="checkbox"]')[0].click(),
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
      document.querySelectorAll<HTMLInputElement>('.carta-renderer input[type="checkbox"]')[1].click(),
    );
    await browser.waitUntil(() => readPage().includes('- [ ] Build the app'), {
      timeout: 10_000,
      timeoutMsg: 'the unchecked task was not saved',
    });
    await browser.waitUntil(async () => (await checkboxes()).join() === 'true,false,false', { timeout: 10_000 });
  });

  it('shows the toggled tasks in the editor text', async () => {
    await toMode('write');
    const value = await browser.execute(
      () => document.querySelector<HTMLTextAreaElement>('.carta-input textarea')?.value ?? '',
    );
    expect(value).toContain('- [x] Write the spec');
    expect(value).toContain('- [ ] Build the app');
  });
});
