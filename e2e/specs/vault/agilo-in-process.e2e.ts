import { $, $$, browser, expect } from '@wdio/globals';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { asDesktop, asPhone, expectOnScreen, expectReachable, waitForSettled } from '../phone.ts';
import { typeInComposer } from '../agent-composer.ts';

// Spec `agilo-android` (change `add-agilo-android`): the daemon as on Android
// (e2e/session.ts sets `CERBO_AGILO_IN_PROCESS=1` for `*agilo-in-process*`
// specs): Agilo is the only agent and runs in the daemon's process, with the
// vault's tools served in-process. All of it on a phone-sized window, against
// a mock OpenAI-compatible API on 127.0.0.1.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
/** The masked key as shown (innerText: WebKit's getText reads it as empty). */
const keyHint = () => browser.execute(() => (document.querySelector('[data-testid="agilo-key-hint"]') as HTMLElement | null)?.innerText ?? null);

interface Body {
  messages: { role: string; content: string | null }[];
  tools?: { function: { name: string } }[];
}

let server: Server;
let baseUrl = '';
const seen: Body[] = [];

function sse(res: ServerResponse, pieces: unknown[]) {
  res.writeHead(200, { 'Content-Type': 'text/event-stream' });
  for (const p of pieces) res.write(`data: ${JSON.stringify(p)}\n\n`);
  res.end('data: [DONE]\n\n');
}

const MODELS = {
  data: [
    { id: 'm137', name: 'M 137' },
    { id: 'm138', name: 'M 138' },
    { id: 'think-137', name: 'Think 137', reasoning: { supported_efforts: ['none', 'low', 'high'] } },
  ],
};

/** `GET /models`: the API's model list (Agilo asks it for its model choice). */
function models(req: IncomingMessage, res: ServerResponse): boolean {
  if (req.method !== 'GET') return false;
  res.writeHead(req.url?.endsWith('/models') ? 200 : 404, { 'Content-Type': 'application/json' });
  res.end(JSON.stringify(MODELS));
  return true;
}

function answer(req: IncomingMessage, res: ServerResponse) {
  if (models(req, res)) return;
  let raw = '';
  req.on('data', (c) => (raw += c));
  req.on('end', () => {
    const body = JSON.parse(raw) as Body;
    seen.push(body);
    const last = body.messages[body.messages.length - 1];
    if (last.role === 'tool') {
      sse(res, [{ choices: [{ delta: { content: 'The phone found 137 pages.' }, finish_reason: 'stop' }] }]);
    } else {
      sse(res, [
        { choices: [{ delta: { tool_calls: [{ index: 0, id: 'call_1', type: 'function', function: { name: 'cerbo__page_list', arguments: '{}' } }] } }] },
        { choices: [{ delta: {}, finish_reason: 'tool_calls' }] },
      ]);
    }
  });
}

const agentMessages = () =>
  browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="agent-message"][data-role="agent"]')).map((el) => (el.textContent ?? '').trim()),
  );

async function view(): Promise<string | null> {
  return byTestId('agent-panel').getAttribute('data-view');
}

async function fill(id: string, value: string) {
  const input = byTestId(id);
  await input.click();
  await input.clearValue();
  await input.setValue(value);
}

describe('Agilo inside the app, as on Android', () => {
  before(async () => {
    server = createServer(answer);
    await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
    baseUrl = `http://127.0.0.1:${(server.address() as AddressInfo).port}/v1`;
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await asPhone();
  });

  after(async () => {
    await asDesktop();
    await new Promise<void>((done) => server.close(() => done()));
  });

  it('opens the agent on a phone and asks to set Agilo up', async () => {
    await $('[data-testid="toolbar-more"]').click();
    const entry = $('.row-menu .menu-item[data-action="panel.right"]');
    await entry.waitForDisplayed({ timeout: 5_000 });
    await entry.click();
    const sheet = byTestId('right-panel-sheet');
    await sheet.waitForDisplayed({ timeout: 5_000 });
    // The sheet slides in: tap only once it stands still.
    await waitForSettled('[data-testid="right-panel-sheet"]');
    await sheet.$('[data-testid="right-tab-agent"]').click();
    await browser.waitUntil(async () => (await view()) === 'not_logged_in', {
      timeout: 30_000,
      timeoutMsg: `the panel did not ask to set Agilo up (view: ${await view()})`,
    });
    await expect(byTestId('agent-empty-agilo')).toBeExisting();
    // OpenRouter first: only its key is asked.
    expect(await byTestId('agilo-provider-openrouter').getAttribute('aria-checked')).toBe('true');
    expect(await byTestId('agilo-base-url').isExisting()).toBe(false);
    for (const id of ['agilo-provider-openrouter', 'agilo-provider-other', 'agilo-api-key', 'agilo-save']) {
      await expectReachable(`[data-testid="${id}"]`);
    }
    await byTestId('agilo-provider-other').click();
    for (const id of ['agilo-base-url', 'agilo-model', 'agilo-api-key', 'agilo-save']) {
      await expectReachable(`[data-testid="${id}"]`);
    }
  });

  it('becomes ready once saved and answers with the vault tools', async () => {
    await fill('agilo-base-url', baseUrl);
    await fill('agilo-model', 'm137');
    await fill('agilo-api-key', 'sk-e2e-137');
    await byTestId('agilo-save').click();
    await browser.waitUntil(async () => (await view()) === 'ready', {
      timeout: 30_000,
      timeoutMsg: `the panel did not become ready (view: ${await view()})`,
    });
    await typeInComposer('Which pages are there?');
    await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
    await expectOnScreen('[data-testid="agent-send"]');
    await byTestId('agent-send').click();
    await browser.waitUntil(async () => (await agentMessages()).some((t) => t.includes('The phone found 137 pages.')), {
      timeout: 30_000,
      timeoutMsg: `Agilo did not answer; it said ${JSON.stringify(await agentMessages())}`,
    });
    // The tools are the vault's own, served in the daemon's process.
    expect((seen[0].tools ?? []).map((t) => t.function.name)).toContain('cerbo__page_list');
    const result = seen[1].messages[seen[1].messages.length - 1];
    expect(result.role).toBe('tool');
    expect(result.content).toContain('Index');
  });

  it('offers no agent but Agilo', async () => {
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agent-picker').waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('agent-picker').getAttribute('data-value')).toBe('agilo');
    await byTestId('agent-picker').click();
    const agilo = $('[data-testid="agent-picker-option"][data-value="agilo"]');
    await agilo.waitForDisplayed({ timeout: 5_000 });
    await expectOnScreen('[data-testid="agent-picker-option"][data-value="agilo"]');
    expect(await $$('[data-testid="agent-picker-option"]').length).toBe(1);
    await browser.keys('Escape');
    await agilo.waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('shows the stored key masked, with a trash button on the screen', async () => {
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agilo-key-hint').waitForDisplayed({ timeout: 10_000 });
    expect(await keyHint()).toBe('••••');
    expect(await byTestId('agilo-api-key').isExisting()).toBe(false);
    await expectReachable('[data-testid="agilo-key-hint"]');
    await expectReachable('[data-testid="agilo-key-remove"]');
    await byTestId('agilo-key-remove').click();
    await expectReachable('[data-testid="agilo-key-remove-confirm"]');
    await expectReachable('[data-testid="agilo-key-remove-cancel"]');
    await byTestId('agilo-key-remove-cancel').click();
    expect(await keyHint()).toBe('••••');
  });
});
