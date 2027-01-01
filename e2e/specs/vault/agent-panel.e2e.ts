import { $, $$, browser, expect } from '@wdio/globals';
import { readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { sessionSandboxed, sessionVaultDir, writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable, expectScrollsToEnd, waitForSettled } from '../phone.ts';
import { editorInput, editorText, preview, selectInEditor, setCaret, withEditor } from '../editor-helpers.ts';
import { typeInComposer, composerText, clearComposer } from '../agent-composer.ts';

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
/**
 * Open the newest group of tool calls (change `group-tool-calls`): calls in a
 * row are one closed line until tapped. Answers the group.
 */
async function openToolGroup() {
  await $('[data-testid="agent-tools"]').waitForExist({ timeout: 10_000 });
  const groups = await $$('[data-testid="agent-tools"]');
  const group = groups[groups.length - 1];
  if ((await group.getAttribute('data-open')) !== 'true') await group.$('[data-testid="agent-tools-toggle"]').click();
  await group.$('[data-testid="agent-tool-row"]').waitForExist({ timeout: 5_000 });
  return group;
}

/**
 * The row of the object the agent changed last. It is a step of the group of
 * its call (change `changes-in-tool-group`): open that group first.
 */
async function changedRow() {
  const changed = '[data-testid="agent-tools"]:not([data-changed="0"])';
  await browser.waitUntil(async () => (await $$(changed).length) > 0, { timeout: 10_000, timeoutMsg: 'no group with a changed object' });
  const groups = await $$(changed);
  const group = groups[groups.length - 1];
  if ((await group.getAttribute('data-open')) !== 'true') await group.$('[data-testid="agent-tools-toggle"]').click();
  const row = group.$('[data-testid="agent-page-link"]');
  await row.waitForDisplayed({ timeout: 5_000 });
  return row;
}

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
  await typeInComposer(text);
  // Creating a session answers before its agent is ready; Send is off until it is.
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
}

/** Write `text` in the composer and press Send, without waiting for the agent. */
async function write(text: string) {
  await typeInComposer(text);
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
  await waitForSettled('[data-testid="right-panel-sheet"]');
  await sheet.$('[data-testid="right-tab-agent"]').click();
  await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });
}

/**
 * An answer taller than the panel follows a group of calls: opened, the group
 * still shows every call in full, not squeezed by the scrolling feed.
 */
async function longAnswerToolFlow(tag: string, phone = false) {
  const calls = 5;
  const lines = Array.from({ length: 60 }, (_, i) => `Line ${i + 1} of the long answer about 137 pages.`).join('\n\n');
  writeAgentScript({
    turns: [
      [
        ...Array.from({ length: calls }, (_, i) => [
          { do: 'tool_call', id: `long-${tag}-${i}`, title: 'mcp__cerbo__page_read', kind: 'read', status: 'pending', raw_input: { page: `p${i}` } },
          { do: 'tool_update', id: `long-${tag}-${i}`, status: 'completed', text: '# Page' },
        ]).flat(),
        { do: 'text', text: `${tag} long answer\n\n${lines}` },
        { do: 'usage', used: 13_700, size: 200_000 },
      ],
    ],
  });
  await startAndSend(`Long ${tag}`);
  await waitForAgentText(`${tag} long answer`);
  const feed = byTestId('agent-feed');
  expect(await feed.getProperty('scrollHeight')).toBeGreaterThan((await feed.getProperty('clientHeight')) as number);
  const groups = await $$('[data-testid="agent-tools"]');
  const group = groups[groups.length - 1];
  await browser.waitUntil(async () => (await group.getAttribute('data-running')) === 'false', { timeout: 10_000, timeoutMsg: 'the calls did not finish' });
  await group.scrollIntoView({ block: 'start' });
  await group.$('[data-testid="agent-tools-toggle"]').click();
  await group.$('[data-testid="agent-tools-list"]').waitForDisplayed({ timeout: 5_000 });
  // Nothing of the group is cut off: it is as tall as what it holds.
  const clipped = await browser.execute((el) => el.scrollHeight - el.clientHeight, group as unknown as HTMLElement);
  expect(clipped).toBeLessThanOrEqual(1);
  const rows = await group.$$('[data-testid="agent-tool-row"]');
  expect(rows.length).toBe(calls);
  const last = rows[calls - 1];
  const toggle = await last.$('[data-testid="agent-tool-toggle"]');
  await toggle.scrollIntoView({ block: 'center' });
  if (phone) {
    // The last call can be reached on the phone's screen.
    const onScreen = await browser.execute((el) => {
      const r = el.getBoundingClientRect();
      return r.height > 0 && r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight + 0.5 && r.right <= innerWidth + 0.5;
    }, toggle as unknown as HTMLElement);
    expect(onScreen).toBe(true);
  }
  await toggle.click();
  await expect(last).toHaveAttribute('data-open', 'true');
}

/**
 * Thoughts between tool calls stay in the calls' group (change
 * `thinking-in-tool-group`): one line, and a row each once opened.
 */
async function thinkingInGroupFlow(tag: string, phone = false) {
  writeAgentScript({
    turns: [
      [
        { do: 'thought', text: `**First ${tag}**\n\nLook at 137 pages.` },
        { do: 'tool_call', id: `${tag}-1`, title: 'mcp__cerbo__page_list', kind: 'read', status: 'completed', raw_input: { limit: 137 } },
        { do: 'thought', text: `Second ${tag}` },
        { do: 'sleep', ms: 2_500 },
        { do: 'tool_call', id: `${tag}-2`, title: 'mcp__cerbo__page_read', kind: 'read', status: 'completed', raw_input: { page: 'x' } },
        { do: 'text', text: `${tag} done` },
      ],
    ],
  });
  await startAndSend(`Think ${tag}`);
  const group = $('[data-testid="agent-tools"]');
  const summary = async () => ((await group.$('[data-testid="agent-tools-summary"]').getProperty('textContent')) as string).trim();
  await group.waitForExist({ timeout: 10_000 });
  // While the agent thinks after the first call, the line says so.
  await browser.waitUntil(async () => (await summary()) === 'Thinking · 1 call', { timeout: 10_000, timeoutMsg: 'the line never said the agent thinks' });
  await expect(group).toHaveAttribute('data-running', 'true');

  await waitForAgentText(`${tag} done`);
  expect(await $$('[data-testid="agent-tools"]').length).toBe(1);
  await expect(group).toHaveAttribute('data-running', 'false');
  expect(await summary()).toBe('2 tool calls');
  expect(await $('[data-testid="agent-thought"]').isExisting()).toBe(false);

  await group.$('[data-testid="agent-tools-toggle"]').click();
  await group.$('[data-testid="agent-tools-list"]').waitForDisplayed({ timeout: 5_000 });
  expect(await texts('[data-testid="agent-tools-list"] [data-testid$="-name"]')).toEqual(['Thinking', 'Page list', 'Thinking', 'Page read']);

  // A call and a thought share the accordion.
  const call = (await group.$$('[data-testid="agent-tool-row"]'))[0];
  const thought = (await group.$$('[data-testid="agent-thought"]'))[0];
  await call.$('[data-testid="agent-tool-toggle"]').click();
  await expect(call).toHaveAttribute('data-open', 'true');
  if (phone) await expectOnScreen('[data-testid="agent-thought-toggle"]');
  await thought.$('[data-testid="agent-thought-toggle"]').click();
  await expect(thought).toHaveAttribute('data-open', 'true');
  await expect(call).toHaveAttribute('data-open', 'false');
  expect(await texts('[data-testid="agent-thought-text"]')).toEqual([`**First ${tag}**\n\nLook at 137 pages.`]);
  if (phone) await expectReachable('[data-testid="agent-thought-text"]');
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
        { do: 'tool_call', id: `t-${tag}`, title: 'mcp__cerbo__page_read', kind: 'read', status: 'pending', raw_input: { page: uuid } },
        { do: 'tool_update', id: `t-${tag}`, status: 'completed', text: '# Index' },
        { do: 'text', text: `${tag} read 137` },
      ],
    ],
  });
  await startAndSend(`Read the page ${tag}`);
  await waitForAgentText(`${tag} read 137`);
  // One call: the closed line says it is done; it opens to the call's row.
  await browser.waitUntil(async () => (await $$('[data-testid="agent-tools"]').length) > 0, { timeout: 10_000, timeoutMsg: 'no tool-call group' });
  const groups = await $$('[data-testid="agent-tools"]');
  const last = groups[groups.length - 1];
  await browser.waitUntil(async () => (await last.getAttribute('data-running')) === 'false', { timeout: 10_000, timeoutMsg: 'the call did not finish' });
  expect(((await last.$('[data-testid="agent-tools-summary"]').getProperty('textContent')) as string).trim()).toBe('1 tool call');
  if (phone) await expectOnScreen('[data-testid="agent-tools-toggle"]');
  const group = await openToolGroup();
  const row = group.$('[data-testid="agent-tool-row"]');
  expect(((await row.$('[data-testid="agent-tool-name"]').getProperty('textContent')) as string).trim()).toBe('Page read');
  const collapsed = (await row.getProperty('textContent')) as string;
  expect(collapsed).toContain(PAGE);
  expect(collapsed).not.toContain(uuid);
  expect(collapsed).not.toContain('mcp__cerbo__page_read');
  if (phone) await expectOnScreen('[data-testid="agent-tool-toggle"]');
  await row.$('[data-testid="agent-tool-toggle"]').click();
  await row.$('[data-testid="agent-tool-meta"]').waitForDisplayed({ timeout: 5_000 });
  const meta = (await row.$('[data-testid="agent-tool-meta"]').getProperty('textContent')) as string;
  expect(meta).toContain('mcp__cerbo__page_read');
  expect(meta).toContain(`t-${tag}`);
  expect(await row.$('[data-testid="agent-tool-input"]').getText()).toContain(uuid);
  // The opened row grows downwards, so its input may start under the feed's
  // lower edge (it does with the fonts of the CI runner): the person scrolls
  // to it.
  if (phone) await expectReachable('[data-testid="agent-tool-input"]');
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
  expect(await composerText()).toBe(`${tag} one\n\n${tag} two`);
  await byTestId('agent-cancel').waitForExist({ reverse: true, timeout: 20_000 });
  await clearComposer();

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
  // Preview has no editor in the DOM: the opened page shows as its heading there.
  await browser.waitUntil(
    async () =>
      (await editorText()).startsWith(`# ${title}`) ||
      (await browser.execute(
        (t) => document.querySelector('[data-testid="page-preview"] h1')?.textContent === t,
        title,
      )),
    { timeout: 15_000, timeoutMsg: `timed out waiting for the page "${title}" to open` },
  );
  return uuid;
}

/** Write mode shows the editor; preview has none in the DOM. */
async function showEditor() {
  const toggle = byTestId('floating-mode');
  if ((await toggle.getAttribute('data-mode')) !== 'write') await toggle.click();
  await browser.waitUntil(async () => (await toggle.getAttribute('data-mode')) === 'write', { timeout: 10_000 });
  await editorInput().waitForExist({ timeout: 10_000 });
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

/**
 * Change `agent-change-diff`: the agent writes the page twice in one turn; its
 * "Changed" row opens one word diff from before the first write to after the
 * last, in place of the editor, and "Close diff" brings the editor back. A
 * second turn puts the page back as it was.
 */
async function changeDiffFlow(uuid: string, tag: string, phone = false) {
  const before = pageOnDisk(uuid);
  const draft = `${before}\nDraft ${tag} 137\n`;
  const final = `${before.replace(/^# Index/, '# Home')}\nFinal ${tag} 137\n`;
  writeAgentScript({
    turns: [
      [
        { do: 'mcp_call', tool: 'page_update', arguments: { page: uuid, content: draft } },
        { do: 'mcp_call', tool: 'page_update', arguments: { page: uuid, content: final } },
        { do: 'text', text: `Edited twice ${tag}` },
      ],
      [
        { do: 'mcp_call', tool: 'page_update', arguments: { page: uuid, content: before } },
        { do: 'text', text: `Put back ${tag}` },
      ],
    ],
  });
  if (phone) await openPhoneAgentPanel();
  await startAndSend(`Edit the page ${tag}`);
  await waitForAgentText(`Edited twice ${tag}`);
  const link = await changedRow();
  await expect(link).toHaveAttribute('data-diff', 'true');
  await link.click();

  const diff = byTestId('object-diff');
  await diff.waitForDisplayed({ timeout: 10_000 });
  const removed = await texts('[data-testid="diff-removed"]');
  const added = await texts('[data-testid="diff-added"]');
  expect(removed).toEqual(['Index']);
  expect(added.join(' ')).toContain('Home');
  expect(added.join(' ')).toContain(`Final ${tag} 137`);
  // Only the turn's start and end count: the draft in between is not shown.
  expect([...removed, ...added].join(' ')).not.toContain('Draft');
  // Struck through in red, added in green.
  const styles = await browser.execute(() => {
    const look = (sel: string) => {
      const el = document.querySelector(sel) as HTMLElement;
      const st = getComputedStyle(el);
      return { line: st.textDecorationLine, color: st.color };
    };
    return { removed: look('[data-testid="diff-removed"]'), added: look('[data-testid="diff-added"]') };
  });
  expect(styles.removed.line).toContain('line-through');
  const rgb = (c: string) => c.match(/\d+/g)!.map(Number);
  const [rr, rg] = rgb(styles.removed.color);
  const [ar, ag] = rgb(styles.added.color);
  expect(rr).toBeGreaterThan(rg);
  expect(ag).toBeGreaterThan(ar);

  if (phone) {
    await expectOnScreen('[data-testid="object-diff-close"]');
    await expectScrollsToEnd('[data-testid="object-diff-text"]');
  }
  await byTestId('object-diff-close').click();
  await diff.waitForExist({ reverse: true, timeout: 5_000 });
  await showEditor();
  await waitForEditorText((t) => t === final, 'the editor to show the page as the agent left it');

  if (phone) await openPhoneAgentPanel();
  await send('Put it back');
  await waitForAgentText(`Put back ${tag}`);
  await browser.waitUntil(() => pageOnDisk(uuid) === before, { timeout: 10_000, timeoutMsg: 'the page was not put back' });
}

/**
 * An object the agent changed stays in the group of the calls around it
 * (change `changes-in-tool-group`): the line counts it and its row opens the
 * diff. The fake agent writes a message after each `mcp_call`, which ends the
 * group; a change between two calls is a unit test of `groupFeed`.
 */
async function changeInGroupFlow(uuid: string, tag: string, phone = false) {
  const before = pageOnDisk(uuid);
  writeAgentScript({
    turns: [
      [
        { do: 'thought', text: `Look ${tag}` },
        { do: 'tool_call', id: `${tag}-1`, title: 'mcp__cerbo__page_list', kind: 'read', status: 'completed', raw_input: { limit: 137 } },
        { do: 'mcp_call', tool: 'page_update', arguments: { page: uuid, content: `${before}\nGrouped ${tag} 137\n` } },
        { do: 'text', text: `${tag} grouped` },
      ],
      [
        { do: 'mcp_call', tool: 'page_update', arguments: { page: uuid, content: before } },
        { do: 'text', text: `${tag} restored` },
      ],
    ],
  });
  if (phone) await openPhoneAgentPanel();
  await startAndSend(`Change ${tag}`);
  await waitForAgentText(`${tag} grouped`);
  expect(await $$('[data-testid="agent-tools"]').length).toBe(1);
  const group = $('[data-testid="agent-tools"]');
  expect(((await group.$('[data-testid="agent-tools-summary"]').getProperty('textContent')) as string).trim()).toBe('2 tool calls · 1 changed');
  expect(await byTestId('agent-page-link').isExisting()).toBe(false);

  await group.$('[data-testid="agent-tools-toggle"]').click();
  await group.$('[data-testid="agent-tools-list"]').waitForDisplayed({ timeout: 5_000 });
  expect(await texts('[data-testid="agent-tools-list"] [data-testid$="-name"]')).toEqual(['Thinking', 'Page list', 'cerbo/page_update', 'Changed']);
  if (phone) await expectOnScreen('[data-testid="agent-change-toggle"]');
  await byTestId('agent-change-toggle').click();
  await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
  expect((await texts('[data-testid="diff-added"]')).join(' ')).toContain(`Grouped ${tag} 137`);
  if (phone) await expectOnScreen('[data-testid="object-diff-close"]');
  await byTestId('object-diff-close').click();
  await byTestId('object-diff').waitForExist({ reverse: true, timeout: 5_000 });

  if (phone) await openPhoneAgentPanel();
  await send('Put it back');
  await waitForAgentText(`${tag} restored`);
  await browser.waitUntil(() => pageOnDisk(uuid) === before, { timeout: 10_000, timeoutMsg: 'the page was not put back' });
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
    // The picker opens the app's own list (not a native one) with every agent,
    // Agilo, Codex and Antigravity (not found here) included.
    await byTestId('agent-picker').click();
    const opencode = $('[data-testid="agent-picker-option"][data-value="opencode"]');
    await opencode.waitForDisplayed({ timeout: 5_000 });
    expect(await $$('[data-testid="agent-picker-option"]').length).toBe(5);
    expect(await $('[data-testid="agent-picker-option"][data-value="claude"]').getProperty('textContent')).toContain('Claude Agent');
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
    const group = await openToolGroup();
    const row = group.$('[data-testid="agent-tool-row"]');
    await expect(row).toHaveAttribute('data-status', 'done');
    expect(await row.getProperty('textContent')).toContain('Look at the page');
    // The row shows what the call works on and opens to its whole input and output.
    expect(await row.getProperty('textContent')).toContain('notes/137.md');
    await row.$('[data-testid="agent-tool-toggle"]').click();
    await row.$('[data-testid="agent-tool-input"]').waitForDisplayed({ timeout: 5_000 });
    expect(await row.$('[data-testid="agent-tool-input"]').getText()).toContain('"limit": 137');
    expect(await row.$('[data-testid="agent-tool-output"]').getText()).toBe('looked');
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
          { do: 'mcp_call', tool: 'page_update', arguments: { page: uuid, content: edited } },
          { do: 'text', text: 'The page is edited' },
        ],
      ],
    });
    await startAndSend('Edit the page');
    const card = await waitForApprovalCard();
    await expect(card).toHaveAttribute('data-outcome', 'pending');
    // Nothing is written while the card waits, on disk or in the editor.
    await showEditor();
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
    // The card ended the group: the change is a row of its own, one tap from
    // what the agent changed (change `changes-in-tool-group`), also on a phone.
    const lone = '[data-testid="agent-change"] [data-testid="agent-change-toggle"]';
    expect((await $(lone).getProperty('textContent')) as string).toContain(PAGE);
    await asPhone();
    try {
      await openPhoneAgentPanel();
      await expectOnScreen(lone);
      await $(lone).click();
      await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
      expect((await texts('[data-testid="diff-added"]')).join(' ')).toContain('Edited by the agent 137');
      await byTestId('object-diff-close').click();
      await byTestId('object-diff').waitForExist({ reverse: true, timeout: 5_000 });
    } finally {
      // The next test finds the panel by its buttons: leave no sheet beside it.
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
  });

  it('leaves the page alone on Reject and tells the agent', async () => {
    const before = pageOnDisk(uuid);
    writeAgentScript({
      turns: [
        [
          { do: 'text', text: 'Trying another edit' },
          { do: 'mcp_call', tool: 'page_update', arguments: { page: uuid, content: '# Index\n\nrejected text 137\n' } },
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
    await showEditor();
    expect(pageOnDisk(uuid)).toBe(before);
    expect(await editorText()).toBe(before);
    // The agent heard the refusal.
    expect((await agentMessages()).join('\n')).toContain('mcp_result:');
  });

  it('opens what the agent changed in a turn as a word diff', async () => {
    const was = await permission();
    await setPermission('auto');
    try {
      await changeDiffFlow(uuid, 'Desk');
    } finally {
      await setPermission(was as 'read' | 'approve' | 'auto');
    }
  });

  it('opens what the agent changed as a word diff on a phone', async () => {
    const was = await permission();
    await setPermission('auto');
    await asPhone();
    try {
      await changeDiffFlow(uuid, 'Phone', true);
    } finally {
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
      await setPermission(was as 'read' | 'approve' | 'auto');
    }
  });

  it('keeps a changed object in the group of the calls around it', async () => {
    const was = await permission();
    await setPermission('auto');
    try {
      await changeInGroupFlow(uuid, 'GroupDesk');
    } finally {
      await setPermission(was as 'read' | 'approve' | 'auto');
    }
  });

  it('keeps a changed object in the group of the calls around it on a phone', async () => {
    const was = await permission();
    await setPermission('auto');
    await asPhone();
    try {
      await changeInGroupFlow(uuid, 'GroupPhone', true);
    } finally {
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
      await setPermission(was as 'read' | 'approve' | 'auto');
    }
  });

  it('opens what the agent changed in a database as a diff of its files', async () => {
    // Spec `object-types`: a database is diffable, so its "Changed" row opens
    // a diff with one section per file (its schema and its table).
    const was = await permission();
    await setPermission('auto');
    let made = '';
    try {
      writeAgentScript({
        turns: [
          [
            { do: 'mcp_call', tool: 'database_create', arguments: { title: 'Reading list 137' } },
            { do: 'text', text: 'Made a database' },
          ],
        ],
      });
      await startAndSend('Make a database');
      await waitForAgentText('Made a database');
      const link = await changedRow();
      expect(((await link.getProperty('textContent')) ?? '').toString()).toContain('Reading list 137');
      await expect(link).toHaveAttribute('data-diff', 'true');
      await link.click();
      await byTestId('object-diff').waitForDisplayed({ timeout: 10_000 });
      const paths = await browser.execute(() =>
        Array.from(document.querySelectorAll('[data-testid="object-diff-file"]')).map((el) => el.getAttribute('data-path')),
      );
      expect(paths[0]).toBe('schema.toml');
      expect(paths.slice(1).every((p) => p!.startsWith('tables/') && p!.endsWith('.csv'))).toBe(true);
      expect(paths.length).toBeGreaterThan(1);
      // Each file has a heading: a table by its name.
      expect(await texts('[data-testid="object-diff-file-heading"]')).toHaveLength(paths.length);
      await byTestId('object-diff-close').click();
      await byTestId('database-viewer').waitForExist({ timeout: 10_000 });
      made = (await link.getAttribute('data-page')) ?? '';
    } finally {
      await setPermission(was as 'read' | 'approve' | 'auto');
      // The later tests expect the vault's one page in the tree.
      if (made) {
        rmSync(join(sessionVaultDir(), 'vault', made), { recursive: true, force: true });
        await browser.waitUntil(async () => (await $$('.page-list .page-btn').length) === 1, {
          timeout: 15_000,
          timeoutMsg: 'the database made by the agent stays in the tree',
        });
      }
      await openRow(PAGE);
    }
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

  it('folds tool calls in a row into one line that opens to an accordion', async () => {
    const tag = 'group137';
    writeAgentScript({
      turns: [
        [
          { do: 'tool_call', id: `${tag}-1`, title: 'mcp__cerbo__list_pages', kind: 'read', status: 'completed', raw_input: { limit: 137 } },
          { do: 'tool_call', id: `${tag}-2`, title: 'mcp__cerbo__search_text', kind: 'search', status: 'failed', raw_input: { query: '137' } },
          { do: 'tool_call', id: `${tag}-3`, title: 'mcp__cerbo__read_page', kind: 'read', status: 'pending', raw_input: { page: 'x' } },
          { do: 'sleep', ms: 2_500 },
          { do: 'tool_update', id: `${tag}-3`, status: 'completed', text: 'read' },
          { do: 'text', text: `${tag} done` },
        ],
      ],
    });
    await startAndSend(`Group ${tag}`);
    // While the third call runs: one line, the brain spinner and its name.
    const group = $('[data-testid="agent-tools"]');
    await group.waitForExist({ timeout: 10_000 });
    await browser.waitUntil(async () => (await group.getAttribute('data-count')) === '3', { timeout: 10_000, timeoutMsg: 'the three calls were not one group' });
    await expect(group).toHaveAttribute('data-running', 'true');
    await expect(group.$('[data-testid="brain-spinner"]')).toBeExisting();
    expect(((await group.$('[data-testid="agent-tools-summary"]').getProperty('textContent')) as string).trim()).toBe('Read page · 3 calls');
    expect(await group.$('[data-testid="agent-tool-row"]').isExisting()).toBe(false);

    await waitForAgentText(`${tag} done`);
    await expect(group).toHaveAttribute('data-running', 'false');
    expect(((await group.$('[data-testid="agent-tools-summary"]').getProperty('textContent')) as string).trim()).toBe('3 tool calls · 1 failed');

    // Open: a dense list of the three calls, in order.
    await group.$('[data-testid="agent-tools-toggle"]').click();
    await group.$('[data-testid="agent-tools-list"]').waitForDisplayed({ timeout: 5_000 });
    const names = await texts('[data-testid="agent-tools"] [data-testid="agent-tool-name"]');
    expect(names).toEqual(['List pages', 'Search text', 'Read page']);

    // Accordion: opening the second closes the first.
    const rows = await group.$$('[data-testid="agent-tool-row"]');
    await rows[0].$('[data-testid="agent-tool-toggle"]').click();
    await expect(rows[0]).toHaveAttribute('data-open', 'true');
    await rows[1].$('[data-testid="agent-tool-toggle"]').click();
    await expect(rows[1]).toHaveAttribute('data-open', 'true');
    await expect(rows[0]).toHaveAttribute('data-open', 'false');
    expect(await group.$$('[data-testid="agent-tool-body"]').length).toBe(1);

    // A second tap on the line closes the list.
    await group.$('[data-testid="agent-tools-toggle"]').click();
    await group.$('[data-testid="agent-tools-list"]').waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('keeps thoughts in the group of the tool calls around them', async () => {
    await thinkingInGroupFlow('deskthink');
  });

  it('keeps thoughts in the group of the tool calls on a phone', async () => {
    await asPhone();
    try {
      await openPhoneAgentPanel();
      await thinkingInGroupFlow('phonethink', true);
    } finally {
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
  });

  it('shows every tool call of a group after a long answer', async () => {
    await longAnswerToolFlow('Desk');
  });

  it('shows every tool call of a group after a long answer on a phone', async () => {
    await asPhone();
    try {
      await openPhoneAgentPanel();
      await longAnswerToolFlow('Phone', true);
    } finally {
      if (await byTestId('right-panel-sheet').isExisting()) {
        await browser.keys('Escape');
        await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
      }
      await asDesktop();
    }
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
      await waitForSettled('[data-testid="right-panel-sheet"]');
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
      expect(await option.getProperty('textContent')).toContain('Claude Agent');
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

// Change `add-agent-chat-context`: no context unless the person adds it; a
// page from the tree's row menu; a selection of the note or of the chat from
// the right-click menu, sent to the agent as a quote with its source. The
// scripted agent echoes the text blocks of each prompt, so a quote shows in
// its answer; an object is a resource link, so it shows in the sent message's
// context list.
describe('adding context to the agent chat', () => {
  let uuid: string;
  const ECHO = { turns: [[{ do: 'echo' }]] };
  const chips = () =>
    browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="agent-context-chip"]')).map((el) => ({
        kind: el.getAttribute('data-kind'),
        page: el.getAttribute('data-page'),
      })),
    );
  /** The context lists of the sent user messages, newest last. */
  const sentContext = () =>
    browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="agent-message"][data-role="user"]')).map((m) =>
        Array.from(m.querySelectorAll('.context li')).map((li) => (li.textContent ?? '').trim()),
      ),
    );
  const textarea = () => editorInput();
  const modeToggle = () => $('[data-testid="floating-mode"]');

  async function toMode(target: 'write' | 'preview') {
    if ((await modeToggle().getAttribute('data-mode')) !== target) await modeToggle().click();
    await browser.waitUntil(async () => (await modeToggle().getAttribute('data-mode')) === target, { timeout: 10_000 });
    if (target === 'write') await textarea().waitForDisplayed({ timeout: 10_000 });
    else await preview().waitForExist({ timeout: 10_000 });
  }

  /** Choose an entry of the open menu, pressed in the page (WebDriver's pointer lands off on a phone). */
  async function choose(action: string) {
    const item = $(`.row-menu .menu-item[data-action="${action}"]`);
    await item.waitForDisplayed({ timeout: 5_000 });
    await browser.execute((a) => (document.querySelector(`.row-menu .menu-item[data-action="${a}"]`) as HTMLButtonElement).click(), action);
    await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
  }

  /** Select `word` in the editor's textarea and right-click it (a cancelable `contextmenu` at its middle). */
  async function rightClickInTextarea(word: string) {
    await selectInEditor(word);
    await withEditor((ta) => {
      const r = ta.getBoundingClientRect();
      ta.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: r.left + 40, clientY: r.top + 20 }));
    });
    await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
  }

  /** Select the text of the first `selector` element and right-click it. */
  async function rightClickSelected(selector: string) {
    await browser.execute((s) => {
      const el = document.querySelector(s)!;
      el.scrollIntoView({ block: 'center' });
      const range = document.createRange();
      range.selectNodeContents(el);
      const sel = window.getSelection()!;
      sel.removeAllRanges();
      sel.addRange(range);
      const r = el.getBoundingClientRect();
      el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 }));
    }, selector);
    await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
  }

  /** The vault's id from its `cerbo.toml`: the authority of its `cerbo://` IRIs. */
  const vaultId = () => /^id\s*=\s*"([^"]+)"/m.exec(readFileSync(join(sessionVaultDir(), 'cerbo.toml'), 'utf8'))![1];

  /** Select the text of the first `selector` element (a DOM selection, as a drag would make). */
  async function selectText(selector: string) {
    await browser.execute((s) => {
      const el = document.querySelector(s)!;
      el.scrollIntoView({ block: 'center' });
      const range = document.createRange();
      range.selectNodeContents(el);
      const sel = window.getSelection()!;
      sel.removeAllRanges();
      sel.addRange(range);
    }, selector);
  }

  const bubble = () => byTestId('selection-comment');
  const dialog = () => byTestId('comment-dialog');

  /** Type `comment` into the open comment dialog and add it. */
  async function addComment(comment: string) {
    await dialog().waitForDisplayed({ timeout: 5_000 });
    await byTestId('comment-input').setValue(comment);
    await browser.execute(() => (document.querySelector('[data-testid="comment-add"]') as HTMLButtonElement).click());
    await dialog().waitForExist({ reverse: true, timeout: 5_000 });
  }

  /** The comment field's size: whether it scrolls sideways or down, and its height in lines. */
  const commentField = () =>
    browser.execute(() => {
      const el = document.querySelector('[data-testid="comment-input"]') as HTMLTextAreaElement;
      const cs = getComputedStyle(el);
      const line = parseFloat(cs.lineHeight);
      const pad = parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom);
      return {
        sideways: el.scrollWidth > el.clientWidth,
        scrolls: cs.overflowY === 'auto' && el.scrollHeight > el.clientHeight,
        lines: Math.round((el.clientHeight - pad) / line),
      };
    });

  /**
   * Type into the comment field and check it: a long line wraps instead of
   * scrolling sideways, the field grows line by line up to four lines and
   * only past them scrolls down.
   */
  async function expectCommentFieldGrows() {
    // Typed as the person's input event would set it: WebDriver drops the line breaks.
    const type = (text: string) =>
      browser.execute((t) => {
        const el = document.querySelector('[data-testid="comment-input"]') as HTMLTextAreaElement;
        el.value = t;
        el.dispatchEvent(new Event('input', { bubbles: true }));
      }, text);
    await type('137 '.repeat(60));
    const wrapped = await commentField();
    expect(wrapped.sideways).toBe(false);
    expect(wrapped.lines).toBeGreaterThan(2);
    await type('a\nb\nc');
    expect(await commentField()).toEqual({ sideways: false, scrolls: false, lines: 3 });
    await type('1\n2\n3\n4\n5\n6\n7');
    expect(await commentField()).toEqual({ sideways: false, scrolls: true, lines: 4 });
    await type('');
  }

  /** Remove every chip, pressed in the page: on a phone the panel may be closed. */
  async function clearChips() {
    await browser.execute(() =>
      document.querySelectorAll<HTMLButtonElement>('[data-testid="agent-context-remove"]').forEach((b) => b.click()),
    );
    await browser.waitUntil(async () => (await chips()).length === 0, { timeout: 5_000, timeoutMsg: 'chips stayed' });
  }

  before(async () => {
    await asDesktop();
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    uuid = await openRow(PAGE);
    await openAgentTab();
  });

  beforeEach(async () => {
    writeAgentScript(ECHO);
    await clearChips();
  });

  it('sends no context unless the person adds some', async () => {
    expect(await chips()).toEqual([]);
    await startAndSend('Ctx none 137');
    await waitForAgentText('Ctx none 137');
    expect((await sentContext()).at(-1)).toEqual([]);
  });

  it('adds a page from the tree and sends it as context', async () => {
    await byTestId('right-tab-links').click();
    await rowMenu(uuid, 'row.add-to-chat');
    // The Agent tab comes forward with the chip.
    await byTestId('agent-panel').waitForDisplayed({ timeout: 5_000 });
    expect(await chips()).toEqual([{ kind: 'object', page: uuid }]);
    await rowMenu(uuid, 'row.add-to-chat');
    expect((await chips()).length).toBe(1);
    await startAndSend('Ctx tree 137');
    await waitForAgentText('Ctx tree 137');
    expect((await sentContext()).at(-1)).toEqual([PAGE]);
    expect(await chips()).toEqual([]);
  });

  it('quotes a selection of the note, in the editor and in the preview', async () => {
    await toMode('write');
    await rightClickInTextarea(PAGE);
    await choose('selection.add-to-chat');
    expect(await chips()).toEqual([{ kind: 'quote', page: uuid }]);
    await startAndSend('Ctx quote 137');
    await waitForAgentText(`Quoted from "${PAGE}" (cerbo://`);
    // The agent's answer is Markdown: the quote is a block quote of the passage.
    expect((await texts('[data-testid="agent-message"][data-role="agent"] blockquote')).at(-1)).toBe(PAGE);

    await toMode('preview');
    await rightClickSelected('[data-testid="page-preview"] h1');
    await choose('selection.add-to-chat');
    expect(await chips()).toEqual([{ kind: 'quote', page: uuid }]);
    await clearChips();
    await toMode('write');
  });

  it('comments on a selection through its bubble; the agent gets the passage, the page IRI and the comment', async () => {
    await toMode('preview');
    await selectText('[data-testid="page-preview"] h1');
    await bubble().waitForDisplayed({ timeout: 5_000 });
    await bubble().click();
    await dialog().waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('comment-quote').getText()).toBe(PAGE);
    // WebKitWebDriver reports no rendered text for the clipped source line: read the DOM.
    expect(await browser.execute(() => document.querySelector('[data-testid="comment-source"]')?.textContent)).toContain(PAGE);
    // The bubble gives way to the dialog.
    expect(await bubble().isExisting()).toBe(false);
    await addComment('Too long 137');
    expect(await chips()).toEqual([{ kind: 'quote', page: uuid }]);
    expect(await byTestId('agent-context-comment').getProperty('textContent')).toBe('Too long 137');

    await startAndSend('Ctx comment 137');
    await waitForAgentText(`Quoted from "${PAGE}" (cerbo://${vaultId()}/${uuid}):`);
    await waitForAgentText('Comment: Too long 137');
    const sent = (await sentContext()).at(-1)!;
    expect(sent.length).toBe(1);
    // The quote is a card: the passage, its page and the comment, each on a line of its own.
    const card = await browser.execute(() => {
      const li = Array.from(document.querySelectorAll('[data-testid="agent-message-quote"]')).at(-1)!;
      const part = (id: string) => li.querySelector(`[data-testid="${id}"], .${id}`)!;
      const top = (el: Element) => el.getBoundingClientRect().top;
      const [text, source, comment] = [part('quote-text'), part('agent-message-quote-source'), part('agent-message-comment')];
      return {
        texts: [text, source, comment].map((el) => (el.textContent ?? '').trim()),
        stacked: top(text) < top(source) && top(source) < top(comment),
        fullWidth: Math.abs(li.getBoundingClientRect().width - li.parentElement!.getBoundingClientRect().width) < 2,
      };
    });
    expect(card).toEqual({ texts: [PAGE, PAGE, 'Too long 137'], stacked: true, fullWidth: true });
    await toMode('write');
  });

  it("comments from the editor's menu; cancelling adds nothing, an empty comment cannot be added", async () => {
    await toMode('write');
    await rightClickInTextarea(PAGE);
    await choose('selection.comment');
    await dialog().waitForDisplayed({ timeout: 5_000 });
    expect(await byTestId('comment-quote').getText()).toBe(PAGE);
    expect(await byTestId('comment-add').isEnabled()).toBe(false);
    await expectCommentFieldGrows();
    await byTestId('comment-cancel').click();
    await dialog().waitForExist({ reverse: true, timeout: 5_000 });
    expect(await chips()).toEqual([]);

    // Commenting on a passage already in the context updates its chip.
    await rightClickInTextarea(PAGE);
    await choose('selection.add-to-chat');
    await rightClickInTextarea(PAGE);
    await choose('selection.comment');
    await addComment('Why 137?');
    expect(await chips()).toEqual([{ kind: 'quote', page: uuid }]);
    expect(await byTestId('agent-context-comment').getProperty('textContent')).toBe('Why 137?');
  });

  it('sends the comment with Enter and breaks the line with Shift+Enter', async () => {
    await toMode('write');
    await rightClickInTextarea(PAGE);
    await choose('selection.comment');
    await dialog().waitForDisplayed({ timeout: 5_000 });
    const input = byTestId('comment-input');

    // Shift+Enter is a line break: the dialog stays and nothing is added.
    await input.setValue('First line');
    await browser.keys(['Shift', 'Enter']);
    await browser.keys('second line'.split(''));
    expect(await input.getValue()).toBe('First line\nsecond line');
    expect(await dialog().isExisting()).toBe(true);
    expect(await chips()).toEqual([]);

    // Enter sends the quote with the whole comment and closes the dialog.
    await browser.keys('Enter');
    await dialog().waitForExist({ reverse: true, timeout: 5_000 });
    expect(await chips()).toEqual([{ kind: 'quote', page: uuid }]);
    expect(await byTestId('agent-context-comment').getAttribute('title')).toBe('First line\nsecond line');
  });

  it('sends a comment chip alone, with nothing typed', async () => {
    await toMode('write');
    await rightClickInTextarea(PAGE);
    await choose('selection.comment');
    await addComment('Why 137?');
    expect(await chips()).toEqual([{ kind: 'quote', page: uuid }]);
    await startAndSend('');
    await waitForAgentText('Comment: Why 137?');
    expect(await chips()).toEqual([]);
    expect((await sentContext()).at(-1)!.length).toBe(1);
    // The sent message is its quote card alone: no empty text line.
    const last = await browser.execute(() => {
      const msg = Array.from(document.querySelectorAll('[data-testid="agent-message"][data-role="user"]')).at(-1)!;
      return { text: msg.querySelector('.text') !== null, quote: msg.querySelector('[data-testid="agent-message-quote"]') !== null };
    });
    expect(last).toEqual({ text: false, quote: true });
    // An empty field without a chip still sends nothing.
    await clearComposer();
    expect(await byTestId('agent-send').isEnabled()).toBe(false);
  });

  it('quotes the agent chat', async () => {
    await startAndSend('Ctx chat 137');
    await waitForAgentText('Ctx chat 137');
    await rightClickSelected('[data-testid="agent-message"][data-role="agent"] p');
    await choose('selection.add-to-chat');
    expect(await chips()).toEqual([{ kind: 'quote', page: '' }]);
    await send('Ctx again 137');
    await waitForAgentText('Quoted from the agent chat:');
  });

  it('adds the open page from a right-click in its text, with nothing selected', async () => {
    await browser.execute(() => window.getSelection()?.removeAllRanges());
    await setCaret(0);
    await withEditor((ta) => {
      const r = ta.getBoundingClientRect();
      ta.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: r.left + 40, clientY: r.top + 20 }));
    });
    await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
    expect(await $('.row-menu .menu-item[data-action="selection.add-to-chat"]').isExisting()).toBe(false);
    await choose('page.add-to-chat');
    expect(await chips()).toEqual([{ kind: 'object', page: uuid }]);
    await startAndSend('Ctx page menu 137');
    await waitForAgentText('Ctx page menu 137');
    expect((await sentContext()).at(-1)).toEqual([PAGE]);

    // The preview offers it too.
    await toMode('preview');
    await browser.execute(() => {
      window.getSelection()?.removeAllRanges();
      const el = document.querySelector('[data-testid="page-preview"] h1')!;
      const r = el.getBoundingClientRect();
      el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: r.left + 5, clientY: r.top + 5 }));
    });
    await choose('page.add-to-chat');
    expect(await chips()).toEqual([{ kind: 'object', page: uuid }]);
    await toMode('write');
  });

  it('leaves the native menu alone in the chat without a selection', async () => {
    await browser.execute(() => window.getSelection()?.removeAllRanges());
    const prevented = await browser.execute(() => {
      const el = document.querySelector('[data-testid="agent-message"][data-role="agent"] p')!;
      const e = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 });
      el.dispatchEvent(e);
      return e.defaultPrevented;
    });
    expect(prevented).toBe(false);
    expect(await $('.row-menu').isExisting()).toBe(false);
  });

  it('adds a quote on a phone: the menu, the chip and Send fit the screen', async () => {
    await asPhone();
    try {
      await toMode('write');
      await rightClickInTextarea(PAGE);
      await expectOnScreen('.row-menu .menu-item[data-action="selection.add-to-chat"]');
      await choose('selection.add-to-chat');
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });
      await waitForSettled('[data-testid="right-panel-sheet"]');
      await expectOnScreen('[data-testid="agent-context-chip"]');
      await expectOnScreen('[data-testid="agent-send"]');
      // The chip alone is the message: Send works with nothing typed.
      await send('');
      await waitForAgentText(`Quoted from "${PAGE}"`);
      // The quote card of the sent message fits the phone's width.
      await expectReachable('[data-testid="agent-message-quote"]');
      expect(
        await browser.execute(() => {
          const card = Array.from(document.querySelectorAll('[data-testid="agent-message-quote"]')).at(-1)!;
          const msg = card.closest('[data-testid="agent-message"]')!;
          return card.getBoundingClientRect().right <= msg.getBoundingClientRect().right + 1 && msg.getBoundingClientRect().right <= window.innerWidth;
        }),
      ).toBe(true);
      await browser.keys('Escape');
      await sheet.waitForExist({ reverse: true, timeout: 5_000 });

      // The tree's row menu offers it too.
      await byTestId('toolbar-left-panel').click();
      await byTestId('tree-drawer').waitForDisplayed({ timeout: 5_000 });
      await openRowMenuOf(uuid);
      await expectOnScreen('.row-menu .menu-item[data-action="row.add-to-chat"]');
      await choose('row.add-to-chat');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="agent-context-chip"][data-kind="object"]');
      await browser.keys('Escape');
      await sheet.waitForExist({ reverse: true, timeout: 5_000 });

      // The Comment bubble and its dialog, also when the dialog is taller than the screen.
      await toMode('preview');
      await selectText('[data-testid="page-preview"] h1');
      await bubble().waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="selection-comment"]');
      await browser.execute(() => (document.querySelector('[data-testid="selection-comment"]') as HTMLButtonElement).click());
      await dialog().waitForDisplayed({ timeout: 5_000 });
      await expectCommentFieldGrows();
      await byTestId('comment-input').setValue('Phone 137');
      await expectOnScreen('[data-testid="comment-add"]');
      const undo = await enlarge('[data-testid="comment-body"]');
      try {
        await expectReachable('[data-testid="comment-add"]');
      } finally {
        await undo();
      }
      await addComment('Phone 137');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await waitForSettled('[data-testid="right-panel-sheet"]');
      await expectReachable('[data-testid="agent-context-comment"]');
      await browser.keys('Escape');
      await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      await toMode('write');
    } finally {
      for (const id of ['right-panel-sheet', 'tree-drawer']) {
        if (await byTestId(id).isExisting()) await browser.keys('Escape');
      }
      await clearChips();
      await asDesktop();
    }
  });
});

/** Open the context menu of the tree row `uuid`, sending the event to the row itself. */
async function openRowMenuOf(uuid: string) {
  await browser.execute((u) => {
    const el = document.querySelector(`.page-list .item.page[data-uuid="${u}"] .row-btn`)!;
    el.scrollIntoView({ block: 'center' });
    const r = el.getBoundingClientRect();
    el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: r.left + 20, clientY: r.top + r.height / 2 }));
  }, uuid);
  await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
}

/** Open a tree row's menu and choose `action`. */
async function rowMenu(uuid: string, action: string) {
  await openRowMenuOf(uuid);
  await browser.execute((a) => (document.querySelector(`.row-menu .menu-item[data-action="${a}"]`) as HTMLButtonElement).click(), action);
  await $('.row-menu').waitForExist({ reverse: true, timeout: 5_000 });
}
