import { $, browser } from '@wdio/globals';

// A ```mermaid block in a page is drawn as a diagram in the preview; other
// markdown (tables) still renders as before.

const TITLE = 'Mermaid Diagram';
const BODY = [
  '| n | name |',
  '|---|------|',
  '| 137 | fine |',
  '',
  '```mermaid',
  'flowchart LR',
  '  Idea --> Draft --> Done',
  '```',
  '',
  '```mermaid',
  'this is not a diagram',
  '```',
  '',
].join('\n');

describe('mermaid in the preview', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await browser.keys(['Control', 'n']);
    const title = $('#new-page-title');
    await title.waitForDisplayed({ timeout: 10_000 });
    await title.setValue(TITLE);
    await browser.keys('Enter');
    await title.waitForDisplayed({ reverse: true, timeout: 10_000 });
  });

  it('draws the diagram and reports a broken one', async () => {
    const textarea = $('.carta-input textarea');
    await textarea.waitForExist({ timeout: 10_000 });
    // setValue drops the newlines in WebKitWebDriver: set the text as an input event would.
    await browser.execute((body) => {
      const ta = document.querySelector('.carta-input textarea') as HTMLTextAreaElement;
      ta.value = body;
      ta.dispatchEvent(new Event('input', { bubbles: true }));
    }, BODY);
    await browser.keys('Escape');

    await browser.waitUntil(
      () =>
        browser.execute(
          () => document.querySelector('.carta-renderer .mermaid-diagram svg')?.textContent?.includes('Draft') ?? false,
        ),
      { timeout: 20_000, timeoutMsg: 'the mermaid block was not drawn with its labels' },
    );
    await $('.carta-renderer .mermaid-diagram[data-mermaid-error]').waitForExist({
      timeout: 10_000,
      timeoutMsg: 'the broken block shows no error',
    });
    const state = await browser.execute(() => {
      const r = document.querySelector('.carta-renderer')!;
      return {
        cell: r.querySelector('table td')?.textContent,
        labels: r.querySelector('.mermaid-diagram svg')?.textContent ?? '',
        pre: r.querySelectorAll('pre.shiki .language-mermaid').length,
      };
    });
    if (state.cell !== '137') throw new Error(`table not rendered: ${JSON.stringify(state)}`);
    if (state.pre !== 0) throw new Error(`a mermaid block was highlighted as code: ${JSON.stringify(state)}`);
  });
});
