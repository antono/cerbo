import { $, $$, browser, expect } from '@wdio/globals';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionSandboxed, sessionVaultDir, writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// Spec `desktop-agent-panel` and `agent-sessions` (change `add-agent-panel`,
// task 5.1): the Agent tab against the real daemon, which the harness
// (e2e/session.ts) starts per session with a scripted fake ACP agent standing
// in for OpenCode. The daemon runs the agent in the real bubblewrap sandbox
// where this machine can (`CERBO_BWRAP`), else without one.
//
// The fake agent reads its script once, when a session starts, so every test
// writes its script first and then starts a new session.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const PAGE = 'Index';

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

/** Texts of all elements of `selector`, read from the DOM. */
function texts(selector: string): Promise<string[]> {
  return browser.execute(
    (sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()),
    selector,
  );
}

const agentMessages = () => texts('[data-testid="agent-message"][data-role="agent"]');
// The user's message also lists the context pages (the open page); only `.text` is what was typed.
const userMessages = () => texts('[data-testid="agent-message"][data-role="user"] .text');

async function waitForAgentText(fragment: string, timeout = 20_000) {
  await browser.waitUntil(async () => (await agentMessages()).some((t) => t.includes(fragment)), {
    timeout,
    timeoutMsg: `the agent never said "${fragment}"; it said ${JSON.stringify(await agentMessages())}`,
  });
}

async function openAgentTab() {
  await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
  await byTestId('right-tab-agent').click();
  const panel = byTestId('agent-panel');
  await panel.waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(async () => (await panel.getAttribute('data-view')) === 'ready', {
    timeout: 30_000,
    timeoutMsg: `the Agent tab never became ready (view: ${await panel.getAttribute('data-view')})`,
  });
}

/** Open the panel's Settings (permission, host paths) if it is closed. */
async function openSettings() {
  if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
  await byTestId('agent-permission').waitForDisplayed({ timeout: 5_000 });
}

async function permission(): Promise<string | null> {
  await openSettings();
  return byTestId('agent-permission').getAttribute('data-value');
}

/** Set the permission through the control, confirming a widening switch. */
async function setPermission(level: 'read' | 'approve' | 'auto') {
  if ((await permission()) === level) return;
  await byTestId(`agent-permission-${level}`).click();
  const confirm = byTestId('agent-permission-confirm');
  if (await confirm.isExisting()) await confirm.$('.btn-danger').click();
  await browser.waitUntil(async () => (await permission()) === level, {
    timeout: 10_000,
    timeoutMsg: `the permission did not become ${level}`,
  });
}

/** Start a fresh session (which ends the previous one) and send `text`. */
async function startAndSend(text: string) {
  await byTestId('agent-new-session').click();
  await browser.waitUntil(async () => (await texts('[data-testid="agent-feed-empty"]')).length === 1, {
    timeout: 20_000,
    timeoutMsg: 'the new session did not open with an empty feed',
  });
  await send(text);
}

async function send(text: string) {
  const input = byTestId('agent-input');
  await input.click();
  await input.setValue(text);
  // Creating a session answers before its agent is ready; Send is off until it is.
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
}

/** Write `text` in the composer and press Send, without waiting for the agent. */
async function write(text: string) {
  const input = byTestId('agent-input');
  await input.click();
  await input.setValue(text);
  await byTestId('agent-send').click();
}

const queuedTexts = () => texts('[data-testid="agent-queued-item"]');

/** On a phone, open the right panel sheet on the Agent tab. */
async function openPhoneAgentPanel() {
  await $('[data-testid="toolbar-more"]').click();
  const entry = $('.row-menu .menu-item[data-action="panel.right"]');
  await entry.waitForDisplayed({ timeout: 5_000 });
  await entry.click();
  const sheet = byTestId('right-panel-sheet');
  await sheet.waitForDisplayed({ timeout: 5_000 });
  await sheet.$('[data-testid="right-tab-agent"]').click();
  await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });
}

/**
 * A cerbo MCP call names a page by UUID: the collapsed row shows the tool in
 * words and the page by its title; opened, it shows the tool's own name, the
 * call id and the UUID.
 */
async function titledToolFlow(uuid: string, tag: string, phone = false) {
  writeAgentScript({
    turns: [
      [
        { do: 'tool_call', id: `t-${tag}`, title: 'mcp__cerbo__read_page', kind: 'read', status: 'pending', raw_input: { page: uuid } },
        { do: 'tool_update', id: `t-${tag}`, status: 'completed', text: '# Index' },
        { do: 'text', text: `${tag} read 137` },
      ],
    ],
  });
  await startAndSend(`Read the page ${tag}`);
  await waitForAgentText(`${tag} read 137`);
  const row = byTestId('agent-tool-row');
  await row.waitForExist({ timeout: 10_000 });
  expect(((await row.$('[data-testid="agent-tool-name"]').getProperty('textContent')) as string).trim()).toBe('Read page');
  const collapsed = (await row.getProperty('textContent')) as string;
  expect(collapsed).toContain(PAGE);
  expect(collapsed).not.toContain(uuid);
  expect(collapsed).not.toContain('mcp__cerbo__read_page');
  if (phone) await expectOnScreen('[data-testid="agent-tool-toggle"]');
  await byTestId('agent-tool-toggle').click();
  await byTestId('agent-tool-meta').waitForDisplayed({ timeout: 5_000 });
  const meta = (await byTestId('agent-tool-meta').getProperty('textContent')) as string;
  expect(meta).toContain('mcp__cerbo__read_page');
  expect(meta).toContain(`t-${tag}`);
  expect(await byTestId('agent-tool-input').getText()).toContain(uuid);
  if (phone) await expectOnScreen('[data-testid="agent-tool-input"]');
}

/**
 * The first turn takes a while; three messages written meanwhile wait in the
 * queue, one is taken back, Cancel returns the rest to the field, and sent
 * again they go out one by one, each after the previous turn.
 */
async function queueFlow(tag: string, phone = false) {
  writeAgentScript({
    turns: [
      [
        { do: 'text', text: `${tag} busy 137` },
        { do: 'sleep', ms: 60_000 },
      ],
      [
        { do: 'text', text: `${tag} slow 137` },
        { do: 'sleep', ms: 3_000 },
        { do: 'text', text: `${tag} answer one 137` },
      ],
      [{ do: 'text', text: `${tag} answer two 137` }],
    ],
  });
  await startAndSend(`${tag} first`);
  await waitForAgentText(`${tag} busy 137`);
  await byTestId('agent-cancel').waitForExist({ timeout: 10_000 });

  // While the agent works, Send stays usable and what is sent waits.
  await write(`${tag} one`);
  await write(`${tag} drop me`);
  await write(`${tag} two`);
  expect(await queuedTexts()).toEqual([`${tag} one`, `${tag} drop me`, `${tag} two`]);
  if (phone) {
    await expectOnScreen('[data-testid="agent-queued"]');
    await expectOnScreen('[data-testid="agent-queued-remove"]');
    await expectOnScreen('[data-testid="agent-send"]');
    await expectOnScreen('[data-testid="agent-cancel"]');
  }
  await $$('[data-testid="agent-queued-remove"]')[1].click();
  expect(await queuedTexts()).toEqual([`${tag} one`, `${tag} two`]);

  // Cancel stops the turn and brings the waiting messages back into the field.
  await byTestId('agent-cancel').click();
  await byTestId('agent-queued').waitForExist({ reverse: true, timeout: 10_000 });
  expect(await byTestId('agent-input').getValue()).toBe(`${tag} one\n\n${tag} two`);
  await byTestId('agent-cancel').waitForExist({ reverse: true, timeout: 20_000 });
  await byTestId('agent-input').clearValue();

  // Queued again behind a slow turn, they go out in order, one per turn.
  await write(`${tag} one`);
  await waitForAgentText(`${tag} slow 137`);
  await write(`${tag} two`);
  expect(await queuedTexts()).toEqual([`${tag} two`]);
  await waitForAgentText(`${tag} answer two 137`, 30_000);
  expect(await queuedTexts()).toEqual([]);
  const mine = (await userMessages()).filter((t) => t.startsWith(tag));
  expect(mine).toEqual([`${tag} first`, `${tag} one`, `${tag} two`]);
  const said = await agentMessages();
  const one = said.findIndex((t) => t.includes(`${tag} answer one 137`));
  const two = said.findIndex((t) => t.includes(`${tag} answer two 137`));
  expect(one).toBeGreaterThanOrEqual(0);
  expect(two).toBeGreaterThan(one);
}

/** The uuid of the tree row titled `title`. */
async function pageUuid(title: string): Promise<string> {
  const uuid = await browser.execute(
    (t) =>
      Array.from(document.querySelectorAll('.page-list .item.page'))
        .find((li) => li.querySelector('.label')?.textContent === t)
        ?.getAttribute('data-uuid'),
    title,
  );
  if (!uuid) throw new Error(`no page row "${title}"`);
  return uuid;
}

async function openRow(title: string) {
  const uuid = await pageUuid(title);
  await $(`.page-list .item.page[data-uuid="${uuid}"] .page-btn`).click();
  await waitForEditorText((t) => t.startsWith(`# ${title}`), `the editor to show "${title}"`);
  return uuid;
}

function editorText(): Promise<string> {
  return browser.execute(() => (document.querySelector('.carta-input textarea') as HTMLTextAreaElement | null)?.value ?? '');
}

async function waitForEditorText(test: (text: string) => boolean, what: string, timeout = 15_000) {
  await browser.waitUntil(async () => test(await editorText()), {
    timeout,
    timeoutMsg: `timed out waiting for ${what}; the editor holds ${JSON.stringify(await editorText())}`,
  });
}

/** The page on disk: the file the vault stores under its uuid. */
function pageOnDisk(uuid: string): string {
  return readFileSync(join(sessionVaultDir(), 'vault', uuid, 'page.md'), 'utf8');
}

async function waitForApprovalCard() {
  const card = byTestId('agent-approval-card');
  await card.waitForDisplayed({ timeout: 20_000 });
  return card;
}

const sessionItems = () =>
  browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="agent-session-item"]')).map((el) => ({
      id: el.getAttribute('data-session'),
      state: el.getAttribute('data-state'),
    })),
  );

async function openSessionsList() {
  if (!(await byTestId('agent-sessions').isExisting())) await byTestId('agent-sessions-toggle').click();
  await byTestId('agent-sessions').waitForDisplayed({ timeout: 5_000 });
}

describe('the Agent tab with a scripted agent', () => {
  let uuid: string;
  let original: string;

  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    uuid = await openRow(PAGE);
    original = pageOnDisk(uuid);
    await openAgentTab();
  });

  it('is connected, shows the picked agent and starts read only', async () => {
    await expect(byTestId('agent-connection')).toHaveAttribute('data-state', 'connected');
    await openSettings();
    expect(await byTestId('agent-picker').getAttribute('data-value')).toBe('opencode');
    // The picker opens the app's own list (not a native one) with both agents.
    await byTestId('agent-picker').click();
    const opencode = $('[data-testid="agent-picker-option"][data-value="opencode"]');
    await opencode.waitForDisplayed({ timeout: 5_000 });
    expect(await $$('[data-testid="agent-picker-option"]').length).toBe(2);
    if (process.env.CERBO_E2E_SHOT_PICKER) await browser.saveScreenshot(process.env.CERBO_E2E_SHOT_PICKER);
    await browser.keys('Escape');
    await opencode.waitForDisplayed({ reverse: true, timeout: 5_000 });
    expect(await permission()).toBe('read');
    await expect(byTestId('agent-feed-empty')).toBeExisting();
  });

  it('starts a session on the first message and streams the reply with a tool row', async () => {
    writeAgentScript({
      turns: [
        [
          // As Claude Code does: the call comes with an empty input, which an
          // update fills in together with a better title.
          { do: 'tool_call', id: 't-1', title: 'Read', kind: 'read', status: 'pending', raw_input: {} },
          {
            do: 'tool_update',
            id: 't-1',
            status: 'in_progress',
            title: 'Look at the page',
            raw_input: { path: 'notes/137.md', limit: 137 },
          },
          { do: 'tool_update', id: 't-1', status: 'completed', text: 'looked' },
          { do: 'text', text: 'Hello from the scripted agent 137\n\n```ts\nconst n = 137;\n```\n', chunk_size: 6 },
        ],
      ],
    });
    await send('Say hello');
    await browser.waitUntil(async () => (await userMessages()).includes('Say hello'), {
      timeout: 20_000,
      timeoutMsg: 'the message did not show in the feed',
    });
    await waitForAgentText('Hello from the scripted agent 137');
    const row = byTestId('agent-tool-row');
    await row.waitForExist({ timeout: 10_000 });
    await expect(row).toHaveAttribute('data-status', 'done');
    expect(await row.getProperty('textContent')).toContain('Look at the page');
    // The row shows what the call works on and opens to its whole input and output.
    expect(await row.getProperty('textContent')).toContain('notes/137.md');
    await byTestId('agent-tool-toggle').click();
    await byTestId('agent-tool-input').waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('agent-tool-input').getText()).toContain('"limit": 137');
    expect(await byTestId('agent-tool-output').getText()).toBe('looked');
    // A code block in the reply has a header with its language and a Copy button.
    await byTestId('agent-code-copy').waitForExist({ timeout: 10_000 });
    expect(await $('.code-lang').getText()).toBe('ts');
    if (process.env.CERBO_E2E_SCREENSHOT) await browser.saveScreenshot(process.env.CERBO_E2E_SCREENSHOT);
    // The composer is free again once the turn ended.
    await byTestId('agent-send').waitForExist({ timeout: 10_000 });
    // The panel warns exactly when the agent runs without the sandbox; the
    // harness uses real bubblewrap whenever this machine has it.
    expect(await byTestId('agent-sandbox-warning').isExisting()).toBe(!sessionSandboxed());
    await openSessionsList();
    expect((await sessionItems()).length).toBe(1);
    await byTestId('agent-sessions-toggle').click();
  });

  it('shows a cerbo tool call by the page title, and its UUID when opened', async () => {
    await titledToolFlow(uuid, 'Desk');
  });

  it('shows a cerbo tool call by the page title on a phone', async () => {
    await asPhone();
    try {
      await openPhoneAgentPanel();
      await titledToolFlow(uuid, 'Phone', true);
    } finally {
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
  });

  it('asks before widening the permission, and not before narrowing it', async () => {
    await openSettings();
    await byTestId('agent-permission-approve').click();
    const confirm = byTestId('agent-permission-confirm');
    await confirm.waitForExist({ timeout: 5_000 });
    // Nothing changed yet; Cancel leaves it as it was.
    expect(await permission()).toBe('read');
    await confirm.$('.btn-ghost').click();
    await confirm.waitForExist({ reverse: true, timeout: 5_000 });
    expect(await permission()).toBe('read');

    await setPermission('approve');
    expect(await permission()).toBe('approve');
    await setPermission('auto');
    // Narrowing is immediate: no dialog.
    await byTestId('agent-permission-approve').click();
    await browser.waitUntil(async () => (await permission()) === 'approve', { timeout: 5_000 });
    expect(await byTestId('agent-permission-confirm').isExisting()).toBe(false);
  });

  /**
   * Change `auto-mode-skips-approvals`: under auto no tool asks, so the switch
   * says that commands and the person's own tools run without asking too.
   * On a phone the dialog's buttons stay reachable, also when it is taller
   * than the screen.
   */
  async function autoWarningFlow(phone: boolean) {
    await setPermission('approve');
    await byTestId('agent-permission-auto').click();
    const confirm = byTestId('agent-permission-confirm');
    await confirm.waitForExist({ timeout: 5_000 });
    const message = (await confirm.$('.confirm-modal').getProperty('textContent')) as string;
    expect(message).toContain('commands');
    expect(message).toContain('ssh');
    const buttons = ['.btn-ghost', '.btn-danger'].map((b) => `[data-testid="agent-permission-confirm"] ${b}`);
    for (const b of buttons) await expectOnScreen(b);
    if (phone) {
      const undo = await enlarge('[data-testid="agent-permission-confirm"] .confirm-modal');
      try {
        for (const b of buttons) await expectReachable(b);
      } finally {
        await undo();
      }
    }
    await confirm.$('.btn-ghost').click();
    await confirm.waitForExist({ reverse: true, timeout: 5_000 });
    expect(await permission()).toBe('approve');
  }

  it('warns that auto runs commands and the person\'s tools without asking', async () => {
    await autoWarningFlow(false);
  });

  it('warns that auto runs commands without asking on a phone', async () => {
    await asPhone();
    try {
      await openPhoneAgentPanel();
      await autoWarningFlow(true);
    } finally {
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
  });

  it('shows an approval card, applies the change on Approve and refreshes the open page', async () => {
    await setPermission('approve');
    const edited = '# Index\n\nEdited by the agent 137\n';
    writeAgentScript({
      turns: [
        [
          { do: 'text', text: 'Editing the page' },
          { do: 'mcp_call', tool: 'edit_page', arguments: { page: uuid, content: edited } },
          { do: 'text', text: 'The page is edited' },
        ],
      ],
    });
    await startAndSend('Edit the page');
    const card = await waitForApprovalCard();
    await expect(card).toHaveAttribute('data-outcome', 'pending');
    // Nothing is written while the card waits, on disk or in the editor.
    expect(pageOnDisk(uuid)).toBe(original);
    expect(await editorText()).toBe(original);
    expect(await card.$('[data-testid="agent-approval-diff"]').getProperty('textContent')).toContain('Edited by the agent 137');

    await card.$('[data-testid="agent-approve"]').click();
    await waitForAgentText('The page is edited');
    await browser.waitUntil(async () => (await byTestId('agent-approval-card').getAttribute('data-outcome')) === 'approved', {
      timeout: 10_000,
    });
    expect(pageOnDisk(uuid)).toBe(edited);
    // The open page shows the new text without being reopened.
    await waitForEditorText((t) => t === edited, 'the open page to refresh');
    await expect(byTestId('agent-page-link')).toBeExisting();
  });

  it('leaves the page alone on Reject and tells the agent', async () => {
    const before = pageOnDisk(uuid);
    writeAgentScript({
      turns: [
        [
          { do: 'text', text: 'Trying another edit' },
          { do: 'mcp_call', tool: 'edit_page', arguments: { page: uuid, content: '# Index\n\nrejected text 137\n' } },
          { do: 'text', text: 'Moving on after the answer' },
        ],
      ],
    });
    await startAndSend('Edit it again');
    const card = await waitForApprovalCard();
    await card.$('[data-testid="agent-reject"]').click();
    await browser.waitUntil(async () => (await byTestId('agent-approval-card').getAttribute('data-outcome')) === 'rejected', {
      timeout: 10_000,
    });
    await waitForAgentText('Moving on after the answer');
    expect(pageOnDisk(uuid)).toBe(before);
    expect(await editorText()).toBe(before);
    // The agent heard the refusal.
    expect((await agentMessages()).join('\n')).toContain('mcp_result:');
  });

  it('keeps the session across closing and reopening the app, with the messages made meanwhile', async () => {
    await setPermission('read');
    writeAgentScript({
      turns: [
        [{ do: 'text', text: 'First answer 137' }],
        [
          { do: 'text', text: 'Working on it' },
          { do: 'sleep', ms: 15_000 },
          { do: 'text', text: 'Late news while you were away 137' },
        ],
      ],
    });
    await startAndSend('First question');
    await waitForAgentText('First answer 137');
    await send('Second question');
    await waitForAgentText('Working on it');

    await openSessionsList();
    const before = await sessionItems();
    const live = before.find((s) => s.state === 'working');
    if (!live) throw new Error(`no working session in ${JSON.stringify(before)}`);

    // Close the app (the daemon runs on) and open it again on the same dirs.
    await browser.reloadSession();
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await openAgentTab();

    // The same session is shown again, with what was said before...
    await browser.waitUntil(async () => (await userMessages()).includes('Second question'), {
      timeout: 20_000,
      timeoutMsg: `the old messages did not come back: ${JSON.stringify(await userMessages())}`,
    });
    expect(await userMessages()).toContain('First question');
    expect(await agentMessages()).toContain('First answer 137');
    await openSessionsList();
    const after = await sessionItems();
    expect(after.some((s) => s.id === live.id)).toBe(true);
    // ...and with what the agent said while no window was open.
    await waitForAgentText('Late news while you were away 137', 40_000);
  });

  it('queues messages written while the agent works and sends them one by one', async () => {
    await queueFlow('Desk');
  });

  it('queues messages on a phone: the queue and its buttons fit the screen', async () => {
    await asPhone();
    try {
      await openPhoneAgentPanel();
      await queueFlow('Phone', true);
    } finally {
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
  });

  it('lists the sessions of the vault', async () => {
    await openSessionsList();
    const items = await sessionItems();
    // The first message, then one per `startAndSend`.
    expect(items.length).toBeGreaterThanOrEqual(4);
    expect(new Set(items.map((s) => s.id)).size).toBe(items.length);
  });

  it('works on a phone: the sheet, Settings and the agent picker fit the screen', async () => {
    await asPhone();
    try {
      await $('[data-testid="toolbar-more"]').click();
      const entry = $('.row-menu .menu-item[data-action="panel.right"]');
      await entry.waitForDisplayed({ timeout: 5_000 });
      await entry.click();
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await sheet.$('[data-testid="right-tab-agent"]').click();
      await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });

      for (const id of ['agent-new-session', 'agent-sessions-toggle', 'agent-settings-toggle', 'agent-send']) {
        await expectOnScreen(`[data-testid="${id}"]`);
      }
      await openSettings();
      await expectOnScreen('[data-testid="agent-permission"]');
      await expectOnScreen('[data-testid="agent-host"]');

      await byTestId('agent-picker').click();
      const option = $('[data-testid="agent-picker-option"][data-value="claude"]');
      await option.waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="agent-picker-option"][data-value="claude"]');
      await browser.keys('Escape');
      await option.waitForExist({ reverse: true, timeout: 5_000 });

      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
    } finally {
      await asDesktop();
    }
  });
});
