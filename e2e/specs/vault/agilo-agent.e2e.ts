import { $, $$, browser, expect } from '@wdio/globals';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable, waitForSettled } from '../phone.ts';
import { editorInput, preview, selectInEditor } from '../editor-helpers.ts';
import { createPage } from './new-page-helpers.ts';
import { composerText, typeInComposer } from '../agent-composer.ts';

// Spec `agilo-agent` (change `add-agilo-agent`): Agilo, the built-in agent,
// against the real daemon and the real `cerbo mcp`, talking to a mock
// OpenAI-compatible API served by this test on 127.0.0.1. The harness
// (e2e/session.ts) makes Agilo the only agent of spec files named `*agilo*`, so
// the panel picks it and, as it is not set up, shows its form.
//
// The mock answers a question about pages with a call of `cerbo__page_list`,
// and the tool's result with a text; anything else with a greeting.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
/** The masked key as shown (innerText: WebKit's getText reads it as empty). */
const keyHint = () => browser.execute(() => (document.querySelector('[data-testid="agilo-key-hint"]') as HTMLElement | null)?.innerText ?? null);
const KEY = 'sk-e2e-0137137137';
/** How the form shows KEY once stored (change `improve-agilo-setup`, D1). */
const KEY_HINT = 'sk-…7137';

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

const MODELS = {
  data: [
    { id: 'm137', name: 'M 137' },
    { id: 'm138', name: 'M 138' },
    { id: 'think-137', name: 'Think 137', reasoning: { supported_efforts: ['none', 'low', 'high'] } },
  ],
};

/** Key checks the app made (`GET /models` with a key, before saving it). */
const checked: string[] = [];

/**
 * `GET /models`: the API's model list (Agilo asks it for its model choice,
 * the app to check a new key). Any key but KEY is refused.
 */
function models(req: IncomingMessage, res: ServerResponse): boolean {
  if (req.method !== 'GET') return false;
  checked.push(req.headers.authorization ?? '');
  if (req.headers.authorization !== `Bearer ${KEY}`) {
    res.writeHead(401, { 'Content-Type': 'application/json' });
    res.end('{"error":{"message":"invalid key"}}');
    return true;
  }
  res.writeHead(req.url?.endsWith('/models') ? 200 : 404, { 'Content-Type': 'application/json' });
  res.end(JSON.stringify(MODELS));
  return true;
}

function answer(req: IncomingMessage, res: ServerResponse) {
  if (models(req, res)) return;
  let raw = '';
  req.on('data', (c) => (raw += c));
  req.on('end', () => {
    const body = JSON.parse(raw) as Seen['body'];
    seen.push({ authorization: req.headers.authorization, body });
    const last = body.messages[body.messages.length - 1];
    if (last.role === 'tool') {
      sse(res, [{ choices: [{ delta: { content: 'Agilo found ' } }] }, { choices: [{ delta: { content: '137 pages.' }, finish_reason: 'stop' }] }]);
    } else if ((last.content ?? '').includes('pages')) {
      sse(res, [
        { choices: [{ delta: { tool_calls: [{ index: 0, id: 'call_1', type: 'function', function: { name: 'cerbo__page_list', arguments: '{}' } }] } }] },
        { choices: [{ delta: {}, finish_reason: 'tool_calls' }] },
      ]);
    } else {
      sse(res, [{ choices: [{ delta: { content: 'Hello from Agilo' }, finish_reason: 'stop' }] }]);
    }
  });
}

/** Texts of all elements of `selector`, read from the DOM. */
function texts(selector: string): Promise<string[]> {
  return browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()), selector);
}

/** The UUID of Index, as the first mention test sent it. */
let mentionedIndex = '';

/** The open page's title: the window title starts with it (the toolbar shows none). */
const pageTitle = () => browser.execute(() => document.title.split(' — ')[0].trim());

const agentMessages = () => texts('[data-testid="agent-message"][data-role="agent"]');

async function waitForAgentText(fragment: string) {
  await browser.waitUntil(async () => (await agentMessages()).some((t) => t.includes(fragment)), {
    timeout: 30_000,
    timeoutMsg: `Agilo never said "${fragment}"; it said ${JSON.stringify(await agentMessages())}`,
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

describe('Agilo, the built-in agent', () => {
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
      // The sheet slides in: tap only once it stands still.
      await waitForSettled('[data-testid="right-panel-sheet"]');
      await sheet.$('[data-testid="right-tab-agent"]').click();
      await byTestId('agilo-settings').waitForDisplayed({ timeout: 30_000 });
      for (const id of ['agilo-provider-openrouter', 'agilo-provider-other', 'agilo-openrouter-keys', 'agilo-api-key', 'agilo-save']) {
        await expectReachable(`[data-testid="${id}"]`);
      }
      await byTestId('agilo-provider-other').click();
      for (const id of ['agilo-base-url', 'agilo-model', 'agilo-api-key', 'agilo-save']) {
        await expectReachable(`[data-testid="${id}"]`);
      }
      // Taller than the screen (large system text): Save is still reached.
      const undo = await enlarge('[data-testid="agilo-settings"]');
      try {
        await expectReachable('[data-testid="agilo-save"]');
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

  it('asks to be set up, OpenRouter first with only its key', async () => {
    await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
    await byTestId('right-tab-agent').click();
    await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(async () => (await view()) === 'not_logged_in', {
      timeout: 30_000,
      timeoutMsg: `the panel did not ask to set Agilo up (view: ${await view()})`,
    });
    await expect(byTestId('agent-empty-agilo')).toBeExisting();
    // Picking Agilo before it is set up starts no session: no "not signed in".
    expect(await byTestId('agent-error').isExisting()).toBe(false);
    expect(await byTestId('agilo-provider-openrouter').getAttribute('aria-checked')).toBe('true');
    expect(await byTestId('agilo-provider-other').getAttribute('aria-checked')).toBe('false');
    expect(await byTestId('agilo-base-url').isExisting()).toBe(false);
    expect(await byTestId('agilo-model').isExisting()).toBe(false);
    expect(await byTestId('agent-composer').isExisting()).toBe(false);
    // An OpenRouter set-up without a key is refused.
    await byTestId('agilo-save').click();
    await expect(byTestId('agilo-error')).toHaveText(expect.stringContaining('OpenRouter API key'));
    // Another API: the OpenAI base URL is offered, and the choice shows.
    await byTestId('agilo-provider-other').click();
    expect(await byTestId('agilo-provider-other').getAttribute('aria-checked')).toBe('true');
    expect(await byTestId('agilo-provider-openrouter').getAttribute('aria-checked')).toBe('false');
    expect(await byTestId('agilo-base-url').getProperty('value')).toBe('https://api.openai.com/v1');
  });

  it('refuses a form without a model', async () => {
    await byTestId('agilo-save').click();
    await expect(byTestId('agilo-error')).toHaveText(expect.stringContaining('model'));
    expect(await view()).toBe('not_logged_in');
  });

  it('checks a new key with the API and does not save a refused one', async () => {
    await fill('agilo-base-url', baseUrl);
    await fill('agilo-model', 'm137');
    await fill('agilo-api-key', 'sk-wrong-0137137137');
    const before = checked.length;
    await byTestId('agilo-save').click();
    await expect(byTestId('agilo-error')).toHaveText(expect.stringContaining('refused'));
    expect(checked.slice(before)).toEqual(['Bearer sk-wrong-0137137137']);
    expect(seen.length).toBe(0); // no chat request: no tokens spent
    expect(await view()).toBe('not_logged_in');
  });

  it('becomes ready once saved, without a restart', async () => {
    await fill('agilo-api-key', KEY);
    await byTestId('agilo-save').click();
    await browser.waitUntil(async () => (await view()) === 'ready', {
      timeout: 30_000,
      timeoutMsg: `the panel did not become ready (view: ${await view()})`,
    });
    await expect(byTestId('agent-composer')).toBeExisting();
  });

  it('answers through the API and the vault tools', async () => {
    await typeInComposer('Which pages are there?');
    await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
    await byTestId('agent-send').click();
    await waitForAgentText('Agilo found 137 pages.');
    // The tool call is shown, in words, in its group's list.
    await byTestId('agent-tools-toggle').click();
    await byTestId('agent-tools-list').waitForDisplayed({ timeout: 5_000 });
    const tools = await texts('[data-testid="agent-tool-name"]');
    expect(tools).toContain('Page list');
    // What the API got: the key, the model, the vault's tools, the tool's result.
    const first = seen[0];
    expect(first.authorization).toBe(`Bearer ${KEY}`);
    expect(first.body.model).toBe('m137');
    expect(first.body.messages[0].role).toBe('system');
    expect((first.body.tools ?? []).map((t) => t.function.name)).toContain('cerbo__page_list');
    const second = seen[1].body.messages;
    expect(second[second.length - 1].role).toBe('tool');
    expect(second[second.length - 1].content).toContain('Index');
  });

  it('gets a commented selection: the passage, its page and the comment', async () => {
    // A page passage selected in the opened page, commented through its bubble.
    await browser.execute(() =>
      Array.from(document.querySelectorAll<HTMLButtonElement>('.page-list .page-btn'))
        .find((b) => b.textContent?.trim() === 'Index')!
        .click(),
    );
    await preview().waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(
      () =>
        browser.execute(() => {
          const h1 = document.querySelector('[data-testid="page-preview"] h1');
          if (h1?.textContent !== 'Index') return false;
          const range = document.createRange();
          range.selectNodeContents(h1);
          const sel = window.getSelection()!;
          sel.removeAllRanges();
          sel.addRange(range);
          return true;
        }),
      { timeout: 10_000, timeoutMsg: 'the Index page did not open' },
    );
    await byTestId('selection-comment').waitForDisplayed({ timeout: 5_000 });
    await byTestId('selection-comment').click();
    await byTestId('comment-dialog').waitForDisplayed({ timeout: 5_000 });
    await byTestId('comment-input').setValue('Why 137?');
    await byTestId('comment-add').click();
    await byTestId('comment-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    expect(await byTestId('agent-context-comment').getProperty('textContent')).toBe('Why 137?');

    const before = seen.length;
    await typeInComposer('What do you think?');
    await byTestId('agent-send').click();
    await browser.waitUntil(async () => seen.length > before, { timeout: 30_000, timeoutMsg: 'the API got no request' });
    const messages = seen[before].body.messages;
    const user = messages[messages.length - 1];
    expect(user.role).toBe('user');
    expect(user.content).toContain('What do you think?');
    expect(user.content).toMatch(/Quoted from "Index" \(cerbo:\/\/[^/]+\/[0-9a-f-]{36}\):\n> Index/);
    expect(user.content).toContain('Comment: Why 137?');
  });

  it('gets a comment on a selection made in Write mode', async () => {
    const toggle = $('[data-testid="floating-mode"]');
    if ((await toggle.getAttribute('data-mode')) !== 'write') await toggle.click();
    await editorInput().waitForDisplayed({ timeout: 10_000 });
    // Entering write mode puts the saved caret back a few frames after the text
    // shows, which would drop a selection made before it.
    await $('.page-editor[data-caret-restored]:not([data-caret-restored=""])').waitForExist({ timeout: 10_000 });
    await browser.waitUntil(async () => (await selectInEditor('Index')) >= 0, { timeout: 10_000 });
    await byTestId('selection-comment').waitForDisplayed({ timeout: 5_000 });
    await byTestId('selection-comment').click();
    await byTestId('comment-dialog').waitForDisplayed({ timeout: 5_000 });
    const quoted = await byTestId('comment-quote').getText();
    await byTestId('comment-input').setValue('Write 137');
    await byTestId('comment-add').click();
    await byTestId('comment-dialog').waitForExist({ reverse: true, timeout: 5_000 });

    const before = seen.length;
    await typeInComposer('And this?');
    await byTestId('agent-send').click();
    await browser.waitUntil(async () => seen.length > before, { timeout: 30_000, timeoutMsg: 'the API got no request' });
    const messages = seen[before].body.messages;
    const user = messages[messages.length - 1];
    expect(quoted).toBe('Index');
    expect(user.content).toContain('> Index');
    expect(user.content).toContain('Comment: Write 137');
  });

  it('gets a page named with @ as a link in its text, shown as a pill', async () => {
    // A second page, so opening the mentioned one is seen.
    await createPage('Vendor');
    expect(await pageTitle()).toBe('Vendor');

    await typeInComposer('Compare @Ind');
    await byTestId('agent-mentions').waitForDisplayed({ timeout: 5_000 });
    expect(await texts('[data-testid="agent-mention-option"] .m-title')).toContain('Index');
    await browser.keys('Enter');
    await byTestId('agent-mentions').waitForExist({ reverse: true, timeout: 5_000 });
    // The page stays in the text as a pill; no context chip is added.
    expect(await texts('[data-testid="agent-input-pill"]')).toEqual(['Index']);
    expect(await byTestId('agent-context-chip').isExisting()).toBe(false);
    expect(await composerText()).toBe('Compare Index ');

    // A second pill goes whole with Backspace (the first one takes its space).
    await typeInComposer('@Ind', true);
    await byTestId('agent-mentions').waitForDisplayed({ timeout: 5_000 });
    await browser.keys('Enter');
    await browser.waitUntil(async () => (await texts('[data-testid="agent-input-pill"]')).length === 2, { timeout: 5_000 });
    await browser.keys('Backspace');
    await browser.keys('Backspace');
    await browser.waitUntil(async () => (await texts('[data-testid="agent-input-pill"]')).length === 1, {
      timeout: 5_000,
      timeoutMsg: `Backspace left ${JSON.stringify(await composerText())}`,
    });
    await typeInComposer('with 137', true);

    const before = seen.length;
    await byTestId('agent-send').click();
    await browser.waitUntil(async () => seen.length > before, { timeout: 30_000, timeoutMsg: 'the API got no request' });
    const messages = seen[before].body.messages;
    const user = messages[messages.length - 1];
    expect(user.content).toMatch(/Compare \[Index\]\(cerbo:\/\/\/[0-9a-f-]{36}\) with 137/);
    // The link is the only trace of the page: its text is not attached.
    expect(user.content).not.toContain('Index: cerbo://');
    // The API may get the request before the window shows the message as sent.
    await browser.waitUntil(async () => (await composerText()) === '', { timeout: 5_000, timeoutMsg: 'the composer kept the sent text' });

    // The sent message shows the pill in its text; clicking it opens the page.
    const sentText = async () => (await texts('[data-testid="agent-message"][data-role="user"]')).at(-1) ?? '';
    await browser.waitUntil(async () => (await sentText()).includes('Compare Index with 137'), {
      timeout: 5_000,
      timeoutMsg: 'the feed did not show the sent message',
    });
    // Looked up only now: a list of elements is read once, and keeps the old last one.
    const sent = await $$('[data-testid="agent-message"][data-role="user"]').getElements();
    const last = sent[sent.length - 1];
    const pill = last.$('[data-testid="agent-message-mention"]');
    expect(await pill.getText()).toBe('Index');
    mentionedIndex = (await pill.getAttribute('data-page')) ?? '';
    await pill.click();
    await browser.waitUntil(async () => (await pageTitle()) === 'Index', { timeout: 10_000, timeoutMsg: 'the pill did not open Index' });
  });

  it('on a phone, names a page with @ and shows the pill', async () => {
    await asPhone();
    try {
      await $('[data-testid="toolbar-more"]').click();
      const entry = $('.row-menu .menu-item[data-action="panel.right"]');
      await entry.waitForDisplayed({ timeout: 5_000 });
      await entry.click();
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      // The sheet slides in: tap only once it stands still.
      await waitForSettled('[data-testid="right-panel-sheet"]');
      await sheet.$('[data-testid="right-tab-agent"]').click();
      await byTestId('agent-input').waitForDisplayed({ timeout: 30_000 });
      await typeInComposer('Look at @Vend');
      await byTestId('agent-mentions').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="agent-mention-option"]');
      await byTestId('agent-mention-option').click();
      await expectOnScreen('[data-testid="agent-input-pill"]');
      expect(await composerText()).toBe('Look at Vendor ');
      const before = seen.length;
      await expectOnScreen('[data-testid="agent-send"]');
      await byTestId('agent-send').click();
      await browser.waitUntil(async () => seen.length > before, { timeout: 30_000, timeoutMsg: 'the API got no request' });
      // The pill of this message: the one that is not Index, sent by the test before.
      const vendor = $(`[data-testid="agent-message-mention"]:not([data-page="${mentionedIndex}"])`);
      await vendor.waitForExist({ timeout: 5_000 });
      expect(await vendor.getProperty('textContent')).toBe('Vendor');
      await expectReachable(`[data-testid="agent-message-mention"][data-page="${await vendor.getAttribute('data-page')}"]`);
      // Index was opened since the last message: the agent is told, the feed is not.
      const phoneMessages = seen[before].body.messages;
      const phoneUser = phoneMessages[phoneMessages.length - 1];
      expect(phoneUser.content).toMatch(/the note \[Index\]\(cerbo:\/\/\/[0-9a-f-]{36}\) open/);
      const shown = $$('[data-testid="agent-message"][data-role="user"]');
      const lastShown = shown[(await shown.length) - 1];
      expect(await lastShown.getProperty('textContent')).not.toContain('(Cerbo:');
    } finally {
      const sheet = byTestId('right-panel-sheet');
      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
  });

  it('tells the agent which page and view are open, only when they change', async () => {
    const send = async (text: string): Promise<string> => {
      await typeInComposer(text);
      const before = seen.length;
      await byTestId('agent-send').click();
      await browser.waitUntil(async () => seen.length > before, { timeout: 30_000, timeoutMsg: 'the API got no request' });
      const messages = seen[before].body.messages;
      // Let the turn end before the next message.
      await byTestId('agent-cancel').waitForExist({ reverse: true, timeout: 30_000 });
      return messages[messages.length - 1].content as string;
    };
    // Open Vendor from the tree: the agent was last told Index.
    const vendorUuid = await browser.execute(() => {
      const label = Array.from(document.querySelectorAll('.page-list .item.page .label')).find((l) => l.textContent === 'Vendor');
      return label?.closest('.item.page')?.getAttribute('data-uuid') ?? '';
    });
    expect(vendorUuid).not.toBe('');
    await $(`.page-list .item.page[data-uuid="${vendorUuid}"] .row-btn`).click();
    await browser.waitUntil(async () => (await pageTitle()) === 'Vendor', { timeout: 10_000, timeoutMsg: 'Vendor did not open' });

    const first = await send('Where am I?');
    expect(first).toMatch(/the note \[Vendor\]\(cerbo:\/\/\/[0-9a-f-]{36}\) open; the sidebar shows the view \[All notes\]\(cerbo:\/\/\/[0-9a-f-]{36}\)/);
    expect(first).toContain('Where am I?');
    // Nothing changed: no note.
    const second = await send('And now?');
    expect(second).not.toContain('(Cerbo:');
    expect(second).toContain('And now?');
    // The feed shows only what the person wrote.
    const shown = await texts('[data-testid="agent-message"][data-role="user"]');
    expect(shown.slice(-2).map((t) => t.trim())).toEqual(['Where am I?', 'And now?']);
  });

  it('changes its settings from the panel settings and keeps the key', async () => {
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    const form = byTestId('agilo-settings');
    await form.waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('agilo-model').getProperty('value')).toBe('m137');
    // The stored key shows masked with a trash button, not as an empty field.
    expect(await keyHint()).toBe(KEY_HINT);
    expect(await byTestId('agilo-key-remove').isExisting()).toBe(true);
    expect(await byTestId('agilo-api-key').isExisting()).toBe(false);
    await fill('agilo-model', 'm138');
    await byTestId('agilo-save').click();
    await byTestId('agilo-saved').waitForDisplayed({ timeout: 10_000 });
    // A new session uses the new model and still the stored key.
    await byTestId('agent-new-session').click();
    await typeInComposer('Hi');
    await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
    await byTestId('agent-send').click();
    await waitForAgentText('Hello from Agilo');
    const last = seen[seen.length - 1];
    expect(last.body.model).toBe('m138');
    expect(last.authorization).toBe(`Bearer ${KEY}`);
  });

  it("offers the API's models and sends the chosen effort", async () => {
    if (await byTestId('agent-settings').isExisting()) await byTestId('agent-settings-toggle').click();
    await byTestId('session-choices').waitForDisplayed({ timeout: 10_000 });
    expect(await byTestId('session-model').getAttribute('data-value')).toBe('m138');
    await byTestId('session-model').click();
    await byTestId('session-model-filter').waitForDisplayed({ timeout: 5_000 });
    await byTestId('session-model-filter').setValue('think');
    const think = $('[data-testid="session-model-option"][data-value="think-137"]');
    await think.waitForDisplayed({ timeout: 5_000 });
    await think.click();
    await browser.waitUntil(async () => (await byTestId('session-model').getAttribute('data-value')) === 'think-137', {
      timeout: 10_000,
      timeoutMsg: 'the model did not change',
    });
    // The effort levels are the model's own.
    await byTestId('session-effort').click();
    const high = $('[data-testid="session-effort-option"][data-value="high"]');
    await high.waitForDisplayed({ timeout: 5_000 });
    expect(await $('[data-testid="session-effort-option"][data-value="medium"]').isExisting()).toBe(false);
    await high.click();
    await browser.waitUntil(async () => (await byTestId('session-effort').getAttribute('data-value')) === 'high', {
      timeout: 10_000,
      timeoutMsg: 'the effort did not change',
    });
    const before = seen.length;
    await typeInComposer('Hi again');
    await byTestId('agent-send').click();
    await browser.waitUntil(async () => seen.length > before, { timeout: 30_000, timeoutMsg: 'the API got no request' });
    const last = seen[seen.length - 1].body as Seen['body'] & { reasoning_effort?: string };
    expect(last.model).toBe('think-137');
    expect(last.reasoning_effort).toBe('high');
  });

  it('lists the API models for the defaults without a session of its own', async () => {
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agent-defaults').waitForDisplayed({ timeout: 10_000 });
    expect(await byTestId('agent-defaults-unknown').isExisting()).toBe(false);
    await byTestId('default-model').click();
    await byTestId('default-model-filter').waitForDisplayed({ timeout: 5_000 });
    const values = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="default-model-option"]')).map((el) => el.getAttribute('data-value')),
    );
    expect(values).toEqual([':agent-default', 'm137', 'm138', 'think-137']);
    await browser.keys('Escape');
  });

  it('removes the stored key with the trash, after asking once', async () => {
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agilo-key-hint').waitForDisplayed({ timeout: 5_000 });
    await byTestId('agilo-key-remove').click();
    // Keep: nothing changes.
    await byTestId('agilo-key-remove-cancel').click();
    expect(await keyHint()).toBe(KEY_HINT);
    await byTestId('agilo-key-remove').click();
    await byTestId('agilo-key-remove-confirm').click();
    await byTestId('agilo-api-key').waitForDisplayed({ timeout: 10_000 });
    expect(await byTestId('agilo-key-hint').isExisting()).toBe(false);
    // Another API keeps its settings without a key (a local server).
    expect(await byTestId('agilo-base-url').getProperty('value')).toBe(baseUrl);
  });
});
