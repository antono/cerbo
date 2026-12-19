import { $, browser, expect } from '@wdio/globals';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// Change `host-paths-list`: the allowed paths of host access are a list, each
// row with a Write switch (raising asks, lowering does not) and a trash
// button. Runs with the fake agent (`agent-*` specs, e2e/session.ts), since
// the settings show once an agent is ready.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

const root = mkdtempSync(join(tmpdir(), 'cerbo-host-137-'));
const inbox = join(root, 'inbox');
const long = join(root, 'a-rather-long-folder-name-that-does-not-fit-on-a-phone-137', 'and-one-more-level');
mkdirSync(inbox, { recursive: true });
mkdirSync(long, { recursive: true });

const row = (path: string) => $(`[data-testid="agent-host-path"][data-path="${path}"]`);

async function writeOf(path: string): Promise<string | null> {
  return row(path).getAttribute('data-write');
}

async function waitForWrite(path: string, write: boolean) {
  await browser.waitUntil(async () => (await writeOf(path)) === String(write), {
    timeout: 10_000,
    timeoutMsg: `${path} did not become write=${write} (it is ${await writeOf(path)})`,
  });
}

/** The visible text of an element (WebKit's getText misses some). */
function textOf(selector: string): Promise<string | null> {
  return browser.execute((sel) => (document.querySelector(sel) as HTMLElement | null)?.innerText ?? null, selector);
}

/** The buttons of the open confirmation dialog: Cancel first, then the confirm label. */
async function answerDialog(confirm: boolean) {
  const dialog = byTestId('agent-host-confirm');
  await dialog.waitForDisplayed({ timeout: 5_000 });
  const buttons = await dialog.$$('.modal-actions button');
  await buttons[confirm ? 1 : 0].click();
  await dialog.waitForExist({ reverse: true, timeout: 5_000 });
}

async function addPath(path: string) {
  await byTestId('agent-host-input').setValue(path);
  await byTestId('agent-host-add').click();
  await row(path).waitForExist({ timeout: 10_000 });
}

describe('allowed paths of host access', () => {
  before(async () => {
    await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
    await byTestId('right-tab-agent').click();
    await browser.waitUntil(async () => (await byTestId('agent-panel').getAttribute('data-view')) === 'ready', {
      timeout: 30_000,
      timeoutMsg: 'the agent panel did not become ready',
    });
    if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
    await byTestId('agent-host').waitForDisplayed({ timeout: 5_000 });
    await byTestId('agent-host-switch').click();
    await answerDialog(true);
    await expect(byTestId('agent-host-switch')).toHaveAttribute('aria-checked', 'true');
  });

  it('lists a read path with its mode, a Write switch and a trash button', async () => {
    await addPath(inbox);
    expect(await writeOf(inbox)).toBe('false');
    expect(await textOf(`[data-path="${inbox}"] [data-testid="agent-host-path-mode"]`)).toBe('read only');
    await expect(row(inbox).$('[data-testid="agent-host-path-write"]')).toHaveAttribute('aria-checked', 'false');
    await expect(row(inbox).$('[data-testid="agent-host-remove"]')).toBeExisting();
  });

  it('asks before raising a path to write, and a cancel keeps it read only', async () => {
    await row(inbox).$('[data-testid="agent-host-path-write"]').click();
    await answerDialog(false);
    expect(await writeOf(inbox)).toBe('false');
    await expect(row(inbox).$('[data-testid="agent-host-path-write"]')).toHaveAttribute('aria-checked', 'false');

    await row(inbox).$('[data-testid="agent-host-path-write"]').click();
    await answerDialog(true);
    await waitForWrite(inbox, true);
    expect(await textOf(`[data-path="${inbox}"] [data-testid="agent-host-path-mode"]`)).toBe('read and write');
    await expect(row(inbox).$('[data-testid="agent-host-path-write"]')).toHaveAttribute('aria-checked', 'true');
  });

  it('lowers a path to read only at once, without a question', async () => {
    await row(inbox).$('[data-testid="agent-host-path-write"]').click();
    await waitForWrite(inbox, false);
    expect(await byTestId('agent-host-confirm').isExisting()).toBe(false);
  });

  it('removes a path with its trash button', async () => {
    await row(inbox).$('[data-testid="agent-host-remove"]').click();
    await row(inbox).waitForExist({ reverse: true, timeout: 10_000 });
    await byTestId('agent-host-empty').waitForDisplayed({ timeout: 5_000 });
  });

  it('keeps the switch and trash of a long path on a phone screen', async () => {
    await addPath(long);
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
      const inSheet = `[data-testid="right-panel-sheet"] [data-path="${long}"]`;
      await $(inSheet).waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen(`${inSheet} [data-testid="agent-host-path-write"]`);
      await expectOnScreen(`${inSheet} [data-testid="agent-host-path-mode"]`);
      await expectOnScreen(`${inSheet} [data-testid="agent-host-remove"]`);
      // The path is cut with an ellipsis, not wrapped over the controls.
      const oneLine = await browser.execute((sel) => {
        const path = document.querySelector(`${sel} .path`) as HTMLElement;
        return path.scrollWidth > path.clientWidth && path.getClientRects().length === 1;
      }, inSheet);
      expect(oneLine).toBe(true);
      // The switch works on the phone too: raising asks there as well.
      await $(`${inSheet} [data-testid="agent-host-path-write"]`).click();
      await answerDialog(true);
      await browser.waitUntil(async () => (await $(inSheet).getAttribute('data-write')) === 'true', {
        timeout: 10_000,
        timeoutMsg: 'the long path was not raised on the phone',
      });
      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
    } finally {
      await asDesktop();
    }
  });
});
