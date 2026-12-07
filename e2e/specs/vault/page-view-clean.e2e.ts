import { $, browser, expect } from '@wdio/globals';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';

// Viewing a page writes nothing: opening it, switching between preview and
// write mode and waiting past the autosave delay leave `page.md` and
// `meta.ttl` (its `schema:dateModified`) as they were, so a vault in git
// stays clean. An edit still saves and stamps the date.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const file = (name: string) => join(sessionVaultDir(), 'vault', INDEX_UUID, name);
const snapshot = () => ({
  meta: readFileSync(file('meta.ttl'), 'utf8'),
  page: readFileSync(file('page.md'), 'utf8'),
  pageMtime: statSync(file('page.md')).mtimeMs,
});

describe('viewing a page', () => {
  it('leaves its files unchanged', async () => {
    const row = $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`);
    await row.waitForExist({ timeout: 30_000 });
    const before = snapshot();

    await row.click();
    await $('.carta-renderer').waitForExist({ timeout: 10_000 });
    // Write mode and back, as a reader who only looks at the source would.
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
    await browser.keys('i');
    await $('.carta-input textarea').waitForDisplayed({ timeout: 10_000 });
    await browser.keys('Escape');
    // Well past the editor's 800ms autosave delay.
    await browser.pause(2_500);

    expect(snapshot()).toEqual(before);
  });

  it('still saves an edit and stamps dateModified', async () => {
    const before = snapshot();
    await browser.keys('i');
    const textarea = $('.carta-input textarea');
    await textarea.waitForDisplayed({ timeout: 10_000 });
    await browser.execute(() => {
      const ta = document.querySelector('.carta-input textarea') as HTMLTextAreaElement;
      ta.value = `${ta.value.trimEnd()}\n\n137\n`;
      ta.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await browser.waitUntil(() => readFileSync(file('page.md'), 'utf8').includes('137'), {
      timeout: 10_000,
      timeoutMsg: 'the edit was never saved',
    });
    await browser.waitUntil(() => readFileSync(file('meta.ttl'), 'utf8') !== before.meta, {
      timeout: 5_000,
      timeoutMsg: 'dateModified was not stamped',
    });
  });
});
