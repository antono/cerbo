import { $, browser, expect } from '@wdio/globals';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// Spec `volo-agent` (change `add-volo-agent`): Volo, the built-in agent,
// against the real daemon and the real `cerbo mcp`, talking to a mock
// OpenAI-compatible API served by this test on 127.0.0.1. The harness
// (e2e/session.ts) makes Volo the only agent of spec files named `*volo*`, so
// the panel picks it and, as it is not set up, shows its form.
//
// The mock answers a question about pages with a call of `cerbo__list_pages`,
// and the tool's result with a text; anything else with a greeting.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const KEY = 'sk-e2e-137';

interface Seen {
  authorization: string | undefined;
  body: { model: string; messages: { role: string; content: string | null }[]; tools?: { function: { name: string } }[] };
}

let server: Server;
let baseUrl = '';
const seen: Seen[] = [];

function sse(res: ServerResponse, pieces: unknown[]) {
  res.writeHead(200, { 'Content-Type': 'text/event-stream' });
  for (const p of pieces) res.write(`data: ${JSON.stringify(p)}\n\n`);
  res.end('data: [DONE]\n\n');
}

function answer(req: IncomingMessage, res: ServerResponse) {
  let raw = '';
  req.on('data', (c) => (raw += c));
  req.on('end', () => {
    const body = JSON.parse(raw) as Seen['body'];
    seen.push({ authorization: req.headers.authorization, body });
    const last = body.messages[body.messages.length - 1];
    if (last.role === 'tool') {
      sse(res, [{ choices: [{ delta: { content: 'Volo found ' } }] }, { choices: [{ delta: { content: '137 pages.' }, finish_reason: 'stop' }] }]);
    } else if ((last.content ?? '').includes('pages')) {
      sse(res, [
        { choices: [{ delta: { tool_calls: [{ index: 0, id: 'call_1', type: 'function', function: { name: 'cerbo__list_pages', arguments: '{}' } }] } }] },
        { choices: [{ delta: {}, finish_reason: 'tool_calls' }] },
      ]);
    } else {
      sse(res, [{ choices: [{ delta: { content: 'Hello from Volo' }, finish_reason: 'stop' }] }]);
    }
  });
}

/** Texts of all elements of `selector`, read from the DOM. */
function texts(selector: string): Promise<string[]> {
  return browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()), selector);
}

const agentMessages = () => texts('[data-testid="agent-message"][data-role="agent"]');

async function waitForAgentText(fragment: string) {
  await browser.waitUntil(async () => (await agentMessages()).some((t) => t.includes(fragment)), {
    timeout: 30_000,
    timeoutMsg: `Volo never said "${fragment}"; it said ${JSON.stringify(await agentMessages())}`,
  });
}

async function view(): Promise<string | null> {
  return byTestId('agent-panel').getAttribute('data-view');
}

/** Type into an input, replacing what it holds. */
async function fill(id: string, value: string) {
  const input = byTestId(id);
  await input.click();
  await input.clearValue();
  await input.setValue(value);
}

describe('Volo, the built-in agent', () => {
  before(async () => {
    server = createServer(answer);
    await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
    baseUrl = `http://127.0.0.1:${(server.address() as AddressInfo).port}/v1`;
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  });

  after(async () => {
    await new Promise<void>((done) => server.close(() => done()));
  });

  it('on a phone, the set-up form fits the screen', async () => {
    await asPhone();
    try {
      await $('[data-testid="toolbar-more"]').click();
      const entry = $('.row-menu .menu-item[data-action="panel.right"]');
      await entry.waitForDisplayed({ timeout: 5_000 });
      await entry.click();
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await sheet.$('[data-testid="right-tab-agent"]').click();
      await byTestId('volo-settings').waitForDisplayed({ timeout: 30_000 });
      for (const id of ['volo-base-url', 'volo-model', 'volo-api-key', 'volo-save']) {
        await expectReachable(`[data-testid="${id}"]`);
      }
      // Taller than the screen (large system text): Save is still reached.
      const undo = await enlarge('[data-testid="volo-settings"]');
      try {
        await expectReachable('[data-testid="volo-save"]');
      } finally {
        await undo();
      }
      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
    } finally {
      await asDesktop();
    }
  });

  it('asks to be set up, with the OpenAI base URL offered', async () => {
    await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
    await byTestId('right-tab-agent').click();
    await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(async () => (await view()) === 'not_logged_in', {
      timeout: 30_000,
      timeoutMsg: `the panel did not ask to set Volo up (view: ${await view()})`,
    });
    await expect(byTestId('agent-empty-volo')).toBeExisting();
    expect(await byTestId('volo-base-url').getProperty('value')).toBe('https://api.openai.com/v1');
    expect(await byTestId('agent-composer').isExisting()).toBe(false);
  });

  it('refuses a form without a model', async () => {
    await byTestId('volo-save').click();
    await expect(byTestId('volo-error')).toHaveText(expect.stringContaining('model'));
    expect(await view()).toBe('not_logged_in');
  });

  it('becomes ready once saved, without a restart', async () => {
    await fill('volo-base-url', baseUrl);
    await fill('volo-model', 'm137');
    await fill('volo-api-key', KEY);
    await byTestId('volo-save').click();
    await browser.waitUntil(async () => (await view()) === 'ready', {
      timeout: 30_000,
      timeoutMsg: `the panel did not become ready (view: ${await view()})`,
    });
    await expect(byTestId('agent-composer')).toBeExisting();
  });

  it('answers through the API and the vault tools', async () => {
    const input = byTestId('agent-input');
    await input.click();
    await input.setValue('Which pages are there?');
    await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
    await byTestId('agent-send').click();
    await waitForAgentText('Volo found 137 pages.');
    // The tool call is shown, in words.
    const tools = await texts('[data-testid="agent-tool-name"]');
    expect(tools).toContain('List pages');
    // What the API got: the key, the model, the vault's tools, the tool's result.
    const first = seen[0];
    expect(first.authorization).toBe(`Bearer ${KEY}`);
    expect(first.body.model).toBe('m137');
    expect(first.body.messages[0].role).toBe('system');
    expect((first.body.tools ?? []).map((t) => t.function.name)).toContain('cerbo__list_pages');
    const second = seen[1].body.messages;
    expect(second[second.length - 1].role).toBe('tool');
    expect(second[second.length - 1].content).toContain('Index');
  });

  it('changes its settings from the panel settings and keeps the key', async () => {
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    const form = byTestId('volo-settings');
    await form.waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('volo-model').getProperty('value')).toBe('m137');
    expect(await byTestId('volo-api-key').getProperty('value')).toBe('');
    expect(await byTestId('volo-api-key').getAttribute('placeholder')).toContain('keep');
    await fill('volo-model', 'm138');
    await byTestId('volo-save').click();
    await byTestId('volo-saved').waitForDisplayed({ timeout: 10_000 });
    // A new session uses the new model and still the stored key.
    await byTestId('agent-new-session').click();
    const input = byTestId('agent-input');
    await input.click();
    await input.setValue('Hi');
    await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
    await byTestId('agent-send').click();
    await waitForAgentText('Hello from Volo');
    const last = seen[seen.length - 1];
    expect(last.body.model).toBe('m138');
    expect(last.authorization).toBe(`Bearer ${KEY}`);
  });
});
