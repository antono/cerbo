import { $, $$, browser, expect } from '@wdio/globals';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { asDesktop, asPhone, expectOnScreen, expectReachable } from '../phone.ts';

// Spec `volo-android` (change `add-volo-android`): the daemon as on Android
// (e2e/session.ts sets `CERBO_VOLO_IN_PROCESS=1` for `*volo-in-process*`
// specs): Volo is the only agent and runs in the daemon's process, with the
// vault's tools served in-process. All of it on a phone-sized window, against
// a mock OpenAI-compatible API on 127.0.0.1.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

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

/** `GET /models`: the API's model list (Volo asks it for its model choice). */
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
        { choices: [{ delta: { tool_calls: [{ index: 0, id: 'call_1', type: 'function', function: { name: 'cerbo__list_pages', arguments: '{}' } }] } }] },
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

describe('Volo inside the app, as on Android', () => {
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

  it('opens the agent on a phone and asks to set Volo up', async () => {
    await $('[data-testid="toolbar-more"]').click();
    const entry = $('.row-menu .menu-item[data-action="panel.right"]');
    await entry.waitForDisplayed({ timeout: 5_000 });
    await entry.click();
    const sheet = byTestId('right-panel-sheet');
    await sheet.waitForDisplayed({ timeout: 5_000 });
    await sheet.$('[data-testid="right-tab-agent"]').click();
    await browser.waitUntil(async () => (await view()) === 'not_logged_in', {
      timeout: 30_000,
      timeoutMsg: `the panel did not ask to set Volo up (view: ${await view()})`,
    });
    await expect(byTestId('agent-empty-volo')).toBeExisting();
    // OpenRouter first: only its key is asked.
    expect(await byTestId('volo-provider-openrouter').getAttribute('aria-pressed')).toBe('true');
    expect(await byTestId('volo-base-url').isExisting()).toBe(false);
    for (const id of ['volo-provider-openrouter', 'volo-provider-other', 'volo-api-key', 'volo-save']) {
      await expectReachable(`[data-testid="${id}"]`);
    }
    await byTestId('volo-provider-other').click();
    for (const id of ['volo-base-url', 'volo-model', 'volo-api-key', 'volo-save']) {
      await expectReachable(`[data-testid="${id}"]`);
    }
  });

  it('becomes ready once saved and answers with the vault tools', async () => {
    await fill('volo-base-url', baseUrl);
    await fill('volo-model', 'm137');
    await fill('volo-api-key', 'sk-e2e-137');
    await byTestId('volo-save').click();
    await browser.waitUntil(async () => (await view()) === 'ready', {
      timeout: 30_000,
      timeoutMsg: `the panel did not become ready (view: ${await view()})`,
    });
    const input = byTestId('agent-input');
    await input.click();
    await input.setValue('Which pages are there?');
    await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
    await expectOnScreen('[data-testid="agent-send"]');
    await byTestId('agent-send').click();
    await browser.waitUntil(async () => (await agentMessages()).some((t) => t.includes('The phone found 137 pages.')), {
      timeout: 30_000,
      timeoutMsg: `Volo did not answer; it said ${JSON.stringify(await agentMessages())}`,
    });
    // The tools are the vault's own, served in the daemon's process.
    expect((seen[0].tools ?? []).map((t) => t.function.name)).toContain('cerbo__list_pages');
    const result = seen[1].messages[seen[1].messages.length - 1];
    expect(result.role).toBe('tool');
    expect(result.content).toContain('Index');
  });

  it('offers no agent but Volo', async () => {
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agent-picker').waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('agent-picker').getAttribute('data-value')).toBe('volo');
    await byTestId('agent-picker').click();
    const volo = $('[data-testid="agent-picker-option"][data-value="volo"]');
    await volo.waitForDisplayed({ timeout: 5_000 });
    await expectOnScreen('[data-testid="agent-picker-option"][data-value="volo"]');
    expect(await $$('[data-testid="agent-picker-option"]').length).toBe(1);
    await browser.keys('Escape');
    await volo.waitForExist({ reverse: true, timeout: 5_000 });
  });
});
