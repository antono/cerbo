import { $, browser, expect } from '@wdio/globals';
import { writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// Change `agent-context-pill`: a pill in the session's header shows how full
// the context window is and opens to what takes how many tokens. The fake
// agent (standing in for OpenCode) sends ACP `usage_update`s like Agilo's:
// with Cerbo's parts in `_meta`.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

const PARTS = {
  'cerbo/spent': 137_000,
  'cerbo/estimated': true,
  'cerbo/parts': [
    { label: 'System prompt', tokens: 1_370 },
    { label: 'Tools', tokens: 60_000 },
    { label: 'Conversation', tokens: 12_630 },
  ],
};

const SCRIPT = {
  turns: [
    [{ do: 'text', text: 'no usage yet' }],
    [{ do: 'usage', used: 74_000, size: 200_000, meta: PARTS }, { do: 'text', text: 'first answer' }],
    [{ do: 'usage', used: 185_000, size: 200_000, cost: 0.137 }, { do: 'text', text: 'nearly full' }],
  ],
};

function texts(selector: string): Promise<string[]> {
  return browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()), selector);
}

async function waitForAgentText(fragment: string) {
  try {
    await browser.waitUntil(
      async () => (await texts('[data-testid="agent-message"][data-role="agent"]')).some((t) => t.includes(fragment)),
      { timeout: 20_000 },
    );
  } catch {
    const feed = await texts('[data-testid="agent-panel"]');
    throw new Error(`the agent never said "${fragment}"; the panel shows: ${feed[0]?.slice(0, 600)}`);
  }
}

/** Type into the composer, a textarea or a contenteditable alike. */
async function send(text: string) {
  await byTestId('agent-input').click();
  await browser.execute((t) => {
    const field = document.querySelector('[data-testid="agent-input"]') as HTMLElement;
    field.focus();
    if (field instanceof HTMLTextAreaElement) field.select();
    else {
      const range = document.createRange();
      range.selectNodeContents(field);
      window.getSelection()!.removeAllRanges();
      window.getSelection()!.addRange(range);
    }
    document.execCommand('insertText', false, t);
  }, text);
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
}

const pillText = async () => (await texts('[data-testid="context-pill-text"]'))[0];

describe('Context pill', () => {
  before(async () => {
    writeAgentScript(SCRIPT);
    await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
    await byTestId('right-tab-agent').click();
    await browser.waitUntil(async () => (await byTestId('agent-panel').getAttribute('data-view')) === 'ready', {
      timeout: 30_000,
      timeoutMsg: 'the agent panel did not become ready',
    });
    await byTestId('agent-new-session').click();
  });

  after(async () => {
    await asDesktop();
  });

  it('is not shown before the agent reports usage', async () => {
    await send('hello');
    await waitForAgentText('no usage yet');
    expect(await byTestId('context-pill').isExisting()).toBe(false);
  });

  it('shows the share of the window, and opens to the parts', async () => {
    await send('again');
    await waitForAgentText('first answer');
    await byTestId('context-pill').waitForDisplayed({ timeout: 10_000 });
    expect(await pillText()).toBe('37%');
    await expect(byTestId('context-pill')).toHaveAttribute('data-level', 'ok');

    await byTestId('context-pill').click();
    await byTestId('context-summary').waitForDisplayed({ timeout: 5_000 });
    const summary = await texts('[data-testid="context-summary"]');
    expect(summary[0]).toContain('74k of 200k');
    expect(summary[0]).toContain('137k');
    expect(summary[0]).toContain('estimated');
    expect(await byTestId('context-map').isExisting()).toBe(true);
    expect(await byTestId('context-gauge').getText()).toBe('37%');
    const parts = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="context-part"]')).map((el) => el.getAttribute('data-label')),
    );
    expect(parts).toEqual(['Tools', 'Conversation', 'System prompt']);
    await browser.keys('Escape');
    await byTestId('context-summary').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('turns red when nearly full and says when the agent gives no parts', async () => {
    await send('more');
    await waitForAgentText('nearly full');
    await browser.waitUntil(async () => (await pillText()) === '93%', { timeout: 10_000, timeoutMsg: 'the pill did not update' });
    await expect(byTestId('context-pill')).toHaveAttribute('data-level', 'full');
    await byTestId('context-pill').click();
    await byTestId('context-no-parts').waitForDisplayed({ timeout: 5_000 });
    expect((await texts('[data-testid="context-summary"]'))[0]).toContain('$0.14');
    await browser.keys('Escape');
    await byTestId('context-summary').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('works on a phone: the pill and its summary fit the screen', async () => {
    await asPhone();
    await $('[data-testid="toolbar-more"]').click();
    const entry = $('.row-menu .menu-item[data-action="panel.right"]');
    await entry.waitForDisplayed({ timeout: 5_000 });
    await entry.click();
    const sheet = byTestId('right-panel-sheet');
    await sheet.waitForDisplayed({ timeout: 5_000 });
    await sheet.$('[data-testid="right-tab-agent"]').click();
    await byTestId('context-pill').waitForDisplayed({ timeout: 10_000 });
    await expectOnScreen('[data-testid="context-pill"]');
    await byTestId('context-pill').click();
    await byTestId('context-summary').waitForDisplayed({ timeout: 5_000 });
    await expectOnScreen('[data-testid="context-summary"]');
    await browser.keys('Escape');
    await byTestId('context-summary').waitForExist({ reverse: true, timeout: 5_000 });
    expect(await sheet.isExisting()).toBe(true);
  });
});
