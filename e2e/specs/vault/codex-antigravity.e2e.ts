import { $, browser, expect } from '@wdio/globals';
import { writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen, waitForSettled } from '../phone.ts';
import { typeInComposer } from '../agent-composer.ts';

// Change `add-codex-and-antigravity-agents`: Codex (`codex-acp`) and
// Antigravity (`agy acp`) in the real desktop app and daemon. The harness
// (e2e/session.ts) points both at the scripted fake ACP agent and gives both a
// login file, so the panel offers both as ready agents.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

function texts(selector: string): Promise<string[]> {
  return browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()), selector);
}

const agentMessages = () => texts('[data-testid="agent-message"][data-role="agent"]');

async function waitForAgentText(fragment: string) {
  await browser.waitUntil(async () => (await agentMessages()).some((t) => t.includes(fragment)), {
    timeout: 30_000,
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

async function openSettings() {
  if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
  await byTestId('agent-permission').waitForDisplayed({ timeout: 5_000 });
}

async function closeSettings() {
  if (await byTestId('agent-settings').isExisting()) await byTestId('agent-settings-toggle').click();
}

async function pick(agent: 'codex' | 'antigravity') {
  await openSettings();
  await byTestId('agent-picker').click();
  const option = $(`[data-testid="agent-picker-option"][data-value="${agent}"]`);
  await option.waitForDisplayed({ timeout: 5_000 });
  await option.click();
  await browser.waitUntil(async () => (await byTestId('agent-picker').getAttribute('data-value')) === agent, {
    timeout: 10_000,
    timeoutMsg: `the agent picker did not switch to ${agent}`,
  });
  await closeSettings();
}

async function talk(agent: 'codex' | 'antigravity', said: string) {
  writeAgentScript({ turns: [[{ do: 'text', text: said }]] }, agent);
  await pick(agent);
  await browser.waitUntil(async () => (await byTestId('agent-current').getProperty('textContent'))?.trim() === (agent === 'codex' ? 'Codex' : 'Antigravity'), {
    timeout: 10_000,
    timeoutMsg: `the header did not show ${agent}`,
  });
  await typeInComposer(`hello ${agent}`);
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
  await waitForAgentText(said);
}

describe('Codex and Antigravity as agents', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await openAgentTab();
  });

  it('offers both in the picker and starts a session with each', async () => {
    await openSettings();
    await byTestId('agent-picker').click();
    for (const agent of ['codex', 'antigravity']) {
      await $(`[data-testid="agent-picker-option"][data-value="${agent}"]`).waitForDisplayed({ timeout: 5_000 });
    }
    await browser.keys('Escape');
    await closeSettings();

    await talk('codex', 'Hello from Codex 137');
    await talk('antigravity', 'Hello from Antigravity 137');
  });

  it('on a phone, the picker reaches both and starts a session', async () => {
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

      await openSettings();
      await byTestId('agent-picker').click();
      for (const agent of ['codex', 'antigravity']) {
        await expectOnScreen(`[data-testid="agent-picker-option"][data-value="${agent}"]`);
      }
      writeAgentScript({ turns: [[{ do: 'text', text: 'Hello from phone Codex 137' }]] }, 'codex');
      const option = $('[data-testid="agent-picker-option"][data-value="codex"]');
      await option.click();
      await closeSettings();

      await typeInComposer('hello on phone');
      await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
      await byTestId('agent-send').click();
      await waitForAgentText('Hello from phone Codex 137');

      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
    } finally {
      await asDesktop();
    }
  });
});
