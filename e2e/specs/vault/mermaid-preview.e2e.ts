import { $, browser } from '@wdio/globals';
import { createPage } from './new-page-helpers.ts';
import { editorInput, setEditorText } from '../editor-helpers.ts';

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
    await createPage(TITLE);
  });

  it('draws the diagram and reports a broken one', async () => {
    const textarea = editorInput();
    await textarea.waitForExist({ timeout: 10_000 });
    // setValue drops the newlines in WebKitWebDriver: set the text as an input event would.
    await setEditorText(BODY);
    await browser.keys('Escape');

    await browser.waitUntil(
      () =>
        browser.execute(
          () => document.querySelector('[data-testid="page-preview"] .mermaid-diagram svg')?.textContent?.includes('Draft') ?? false,
        ),
      { timeout: 20_000, timeoutMsg: 'the mermaid block was not drawn with its labels' },
    );
    await $('[data-testid="page-preview"] .mermaid-diagram[data-mermaid-error]').waitForExist({
      timeout: 10_000,
      timeoutMsg: 'the broken block shows no error',
    });
    const state = await browser.execute(() => {
      const r = document.querySelector('[data-testid="page-preview"]')!;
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
