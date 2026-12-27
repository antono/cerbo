import { $, browser, expect } from '@wdio/globals';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { PROVIDER_CONFIG_SPEC, sessionRoot, writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone } from '../phone.ts';
import { typeInComposer } from '../agent-composer.ts';

// Change `share-opencode-provider-config`: the user's OpenCode login can live
// in `~/.config/opencode/opencode.json` (`providers.<id>.settings.apiKey`,
// often a `{file:...}` secret), not only in `auth.json` or `opencode.db`.
// This session has no auth.json and no opencode.db: only the provider config
// signs OpenCode in. The harness writes it with a `{file:...}` reference to a
// key file outside the sandbox; the daemon must count it as a login and copy
// only the provider sections into the agent's home with the secret resolved.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const PROVIDER_NAME = 'opencode-go';
const KEY = 'oc_e2e_provider_key_137';
void PROVIDER_CONFIG_SPEC; // keeps the harness/spec relationship findable

const agentConfig = () => join(sessionRoot(), 'data', 'cerbo', 'agents', 'opencode', 'home', '.config', 'opencode', 'opencode.json');
const hostConfig = () => join(sessionRoot(), 'config', 'opencode', 'opencode.json');

function agentTexts(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="agent-message"][data-role="agent"]')).map((el) => (el.textContent ?? '').trim()),
  );
}

async function waitForAgentText(fragment: string) {
  await browser.waitUntil(async () => (await agentTexts()).some((t) => t.includes(fragment)), {
    timeout: 20_000,
    timeoutMsg: `the agent never said "${fragment}"; it said ${JSON.stringify(await agentTexts())}`,
  });
}

async function readyAgentPanel() {
  await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
  await byTestId('right-tab-agent').click();
  await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(async () => (await byTestId('agent-panel').getAttribute('data-view')) === 'ready', {
    timeout: 30_000,
    timeoutMsg: `the Agent tab never became ready (view: ${await byTestId('agent-panel').getAttribute('data-view')})`,
  });
}

async function startAndSend(text: string) {
  await byTestId('agent-new-session').click();
  await browser.waitUntil(
    async () => browser.execute(() => document.querySelectorAll('[data-testid="agent-feed-empty"]').length === 1),
    { timeout: 20_000, timeoutMsg: 'the new session did not open with an empty feed' },
  );
  await typeInComposer(text);
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
}

function expectProviderOnlyInAgentHome() {
  const file = agentConfig();
  const config = JSON.parse(readFileSync(file, 'utf8'));
  expect(config.providers[PROVIDER_NAME].settings.apiKey).toBe(KEY);
  expect(config.mcp).toBeUndefined();
  expect(config.plugin).toBeUndefined();
  expect(readFileSync(file, 'utf8')).not.toContain('{file:');
  expect(statSync(file).mode & 0o777).toBe(0o600);
  // The host's own config is left alone: it still holds the file reference.
  expect(readFileSync(hostConfig(), 'utf8')).toContain('{file:');
}

describe('OpenCode provider config as its login', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    writeAgentScript({ turns: [[{ do: 'text', text: 'Provider config reply 137' }]] });
    await readyAgentPanel();
  });

  it('signs the agent in without auth.json and reaches the sandbox home', async () => {
    await startAndSend('Use the provider key');
    await waitForAgentText('Provider config reply 137');
    expectProviderOnlyInAgentHome();
  });

  it('also works from a phone', async () => {
    writeAgentScript({ turns: [[{ do: 'text', text: 'Provider phone reply 137' }]] });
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
      await browser.waitUntil(async () => (await byTestId('agent-panel').getAttribute('data-view')) === 'ready', {
        timeout: 30_000,
        timeoutMsg: 'the phone Agent panel never became ready',
      });
      await startAndSend('Phone with provider key');
      await waitForAgentText('Provider phone reply 137');
      expectProviderOnlyInAgentHome();
      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
    } finally {
      await asDesktop();
    }
  });
});
