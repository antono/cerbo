import { $, $$, browser, expect } from '@wdio/globals';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// Change `agent-mcp-switches`: the agent settings list the MCP servers of this
// computer's setup with a switch each, kept in the vault's `mcp.toml`; a
// server the file does not name is off. The harness (e2e/session.ts) gives
// `*mcp-switches*` specs an OpenCode setup with `browse`, a long-named server
// and `cerbo-other` (never listed); the fake agent runs as OpenCode.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const LONG = 'mcphub-with-a-rather-long-name-137';
const server = (name: string) => $(`[data-testid="agent-mcp-server"][data-name="${name}"]`);
const mcpToml = () => join(sessionVaultDir(), 'mcp.toml');

function textOf(selector: string): Promise<string | null> {
  return browser.execute((sel) => (document.querySelector(sel) as HTMLElement | null)?.innerText ?? null, selector);
}

async function waitForEnabled(name: string, enabled: boolean) {
  await browser.waitUntil(async () => (await server(name).getAttribute('data-enabled')) === String(enabled), {
    timeout: 10_000,
    timeoutMsg: `${name} did not become enabled=${enabled}`,
  });
}

describe('MCP servers in the agent settings', () => {
  before(async () => {
    await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
    await byTestId('right-tab-agent').click();
    await browser.waitUntil(async () => (await byTestId('agent-panel').getAttribute('data-view')) === 'ready', {
      timeout: 30_000,
      timeoutMsg: 'the agent panel did not become ready',
    });
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agent-mcp-list').waitForDisplayed({ timeout: 10_000 });
  });

  it("lists this computer's servers, all off while mcp.toml names none", async () => {
    const names = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="agent-mcp-server"]')).map((el) => el.getAttribute('data-name')),
    );
    expect(names).toEqual(['browse', LONG]);
    for (const name of names) await expect(server(name!)).toHaveAttribute('data-enabled', 'false');
    expect(await textOf('[data-testid="agent-mcp-summary"]')).toBe('All 2 off');
    expect(existsSync(mcpToml())).toBe(false);
  });

  it('turns a server on and keeps the switch in the vault', async () => {
    await server('browse').$('[data-testid="agent-mcp-switch"]').click();
    await waitForEnabled('browse', true);
    await expect(server('browse').$('[data-testid="agent-mcp-switch"]')).toHaveAttribute('aria-checked', 'true');
    expect(await textOf('[data-testid="agent-mcp-summary"]')).toBe('1 of 2 on');
    expect(readFileSync(mcpToml(), 'utf8')).toContain('[servers.browse]\nenabled = true');
  });

  it('turns it off again', async () => {
    await server('browse').$('[data-testid="agent-mcp-switch"]').click();
    await waitForEnabled('browse', false);
    expect(readFileSync(mcpToml(), 'utf8')).toContain('[servers.browse]\nenabled = false');
  });

  it('keeps every switch on a phone screen', async () => {
    await asPhone();
    try {
      await $('[data-testid="toolbar-more"]').click();
      const entry = $('.row-menu .menu-item[data-action="panel.right"]');
      await entry.waitForDisplayed({ timeout: 5_000 });
      await entry.click();
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await sheet.$('[data-testid="right-tab-agent"]').click();
      if (!(await sheet.$('[data-testid="agent-settings"]').isExisting())) await sheet.$('[data-testid="agent-settings-toggle"]').click();
      const inSheet = '[data-testid="right-panel-sheet"] [data-testid="agent-mcp-server"]';
      await $(`${inSheet}[data-name="browse"]`).waitForDisplayed({ timeout: 10_000 });
      const rows = await $$(inSheet);
      expect(rows.length).toBe(2);
      for (const name of ['browse', LONG]) {
        await expectOnScreen(`[data-testid="right-panel-sheet"] [data-name="${name}"] [data-testid="agent-mcp-switch"]`);
      }
      // The long name is cut with an ellipsis instead of pushing the switch off.
      const cut = await browser.execute((sel) => {
        const name = document.querySelector(`${sel} .name`) as HTMLElement;
        return name.scrollWidth > name.clientWidth;
      }, `[data-testid="right-panel-sheet"] [data-name="${LONG}"]`);
      expect(cut).toBe(true);
      await $(`[data-testid="right-panel-sheet"] [data-name="${LONG}"] [data-testid="agent-mcp-switch"]`).click();
      await browser.waitUntil(
        async () => (await $(`[data-testid="right-panel-sheet"] [data-name="${LONG}"]`).getAttribute('data-enabled')) === 'true',
        { timeout: 10_000, timeoutMsg: 'the switch did not work on the phone' },
      );
      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
    } finally {
      await asDesktop();
    }
  });
});
