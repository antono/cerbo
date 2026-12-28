import { $, $$, browser, expect } from '@wdio/globals';
import { existsSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot, sessionVaultDir, writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable, expectScrollsToEnd, waitForSettled } from '../phone.ts';
import { typeInComposer } from '../agent-composer.ts';

// Specs `temporary-objects` and `application-lifecycle` ("Quit lists unsaved
// temporary objects"), change `temporary-objects`: the scripted fake agent
// makes temporary objects through the vault's MCP tools (`temporary: true`);
// each opens in the main area with its bar, is listed in the sidebar's
// "Temporary" section and not in the tree, and is saved to the vault or
// discarded. The quit prompt lists the ones left, with a "Save to Vault"
// button each; what is not saved is gone once the app has quit.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

function texts(selector: string): Promise<string[]> {
  return browser.execute(
    (sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()),
    selector,
  );
}

const agentMessages = () => texts('[data-testid="agent-message"][data-role="agent"]');
const sectionTitles = () => texts('[data-testid="temporary-section"] [data-testid="temporary-row"] .label');
const treeTitles = () => texts('.page-list .items .item .label');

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
    timeoutMsg: 'the Agent tab never became ready',
  });
}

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

async function startAndSend(text: string) {
  await byTestId('agent-new-session').click();
  await browser.waitUntil(async () => (await texts('[data-testid="agent-feed-empty"]')).length === 1, {
    timeout: 20_000,
    timeoutMsg: 'the new session did not open with an empty feed',
  });
  await typeInComposer(text);
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
}

const LONG = Array.from({ length: 80 }, (_, i) => `Line ${i + 1} of the report about 137 pages.`).join('\n\n');

/** Have the agent make the temporary note `note` and the temporary database `database`. */
async function agentMakes(note: string, database: string, phone: boolean) {
  writeAgentScript({
    turns: [
      [
        { do: 'mcp_call', tool: 'page_create', arguments: { title: note, content: `# ${note}\n\n${LONG}\n`, temporary: true } },
        { do: 'mcp_call', tool: 'database_create', arguments: { title: database, temporary: true } },
        { do: 'text', text: `Made ${note}` },
      ],
    ],
  });
  if (phone) await openPhoneAgentPanel();
  else await openAgentTab();
  await startAndSend(`Report ${note}`);
  await waitForAgentText(`Made ${note}`);
  if (phone) {
    // The sheet is over the main area: close it to see the object.
    await browser.keys('Escape');
    await byTestId('right-panel-sheet').waitForExist({ reverse: true, timeout: 5_000 });
  }
}

/** Open the tree drawer on a phone unless it is open. */
async function drawer() {
  if (!(await byTestId('tree-drawer').isExisting())) {
    await byTestId('toolbar-left-panel').click();
    await waitForSettled('[data-testid="tree-drawer"]');
  }
  await byTestId('temporary-section').waitForDisplayed({ timeout: 10_000 });
}

async function closeDrawer() {
  if (await byTestId('tree-drawer').isExisting()) {
    await browser.keys('Escape');
    await byTestId('tree-drawer').waitForExist({ reverse: true, timeout: 5_000 });
  }
}

function rowUuid(title: string): Promise<string | null> {
  return browser.execute(
    (t) =>
      Array.from(document.querySelectorAll('[data-testid="temporary-section"] .row'))
        .find((row) => row.querySelector('.label')?.textContent === t)
        ?.getAttribute('data-uuid') ?? null,
    title,
  );
}

async function clickRow(title: string) {
  const uuid = await rowUuid(title);
  expect(uuid).not.toBeNull();
  await $(`[data-testid="temporary-section"] .row[data-uuid="${uuid}"] [data-testid="temporary-row"]`).click();
}

async function barTitle(): Promise<string> {
  return (await texts('[data-testid="temporary-bar"] .title'))[0] ?? '';
}

async function waitForBar(title: string) {
  await browser.waitUntil(async () => (await barTitle()) === title, {
    timeout: 15_000,
    timeoutMsg: `the bar never read "${title}" (it reads "${await barTitle()}")`,
  });
}

/** Every `temporary/<vault>/vault/<uuid>` folder left under the session's cache. */
function storedTemporary(): string[] {
  const found: string[] = [];
  const walk = (dir: string, depth: number) => {
    if (depth > 4 || !existsSync(dir)) return;
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      const path = join(dir, entry.name);
      if (entry.name === 'temporary') {
        for (const vault of readdirSync(path)) {
          const objects = join(path, vault, 'vault');
          if (existsSync(objects)) found.push(...readdirSync(objects));
        }
      } else walk(path, depth + 1);
    }
  };
  walk(join(sessionRoot(), 'cache'), 0);
  return found;
}

const inVault = (uuid: string) => existsSync(join(sessionVaultDir(), 'vault', uuid));

/** Wait in Node, with no WebDriver call: the app may be gone. */
async function waitFor(test: () => boolean, what: string, timeout = 30_000): Promise<void> {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (test()) return;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`timed out waiting for ${what}`);
}

describe('temporary objects', () => {
  before(async () => {
    await asDesktop();
    await $('.page-list .item.page').waitForExist({ timeout: 30_000 });
  });

  for (const size of ['desktop', 'phone'] as const) {
    const phone = size === 'phone';
    const note = `Q4 report ${size}`;
    const database = `Costs ${size}`;

    describe(`on a ${size}`, () => {
      before(async () => {
        await (phone ? asPhone() : asDesktop());
      });
      after(async () => {
        await closeDrawer();
        await asDesktop();
      });

      it('opens what the agent made, with the bar and another background', async () => {
        await agentMakes(note, database, phone);
        // The database was made last: it is the open object.
        await waitForBar('Temporary database');
        await byTestId('database-viewer').waitForDisplayed({ timeout: 10_000 });
        await expectOnScreen('[data-testid="temporary-save"]');
        await expectOnScreen('[data-testid="temporary-discard"]');
        const colours = await browser.execute(() => ({
          area: getComputedStyle(document.querySelector('.editor-wrap.temporary')!).backgroundColor,
          page: getComputedStyle(document.body).backgroundColor,
        }));
        expect(colours.area).not.toBe(colours.page);
        // Outside the vault: no folder there, one in the cache.
        expect(storedTemporary().length).toBeGreaterThanOrEqual(2);
      });

      it('lists them in the Temporary section and not in the tree', async () => {
        if (phone) await drawer();
        await browser.waitUntil(async () => (await sectionTitles()).includes(note) && (await sectionTitles()).includes(database), {
          timeout: 10_000,
          timeoutMsg: `the section lists ${JSON.stringify(await sectionTitles())}`,
        });
        const tree = await treeTitles();
        expect(tree).not.toContain(note);
        expect(tree).not.toContain(database);
        await expectOnScreen('[data-testid="temporary-section"] [data-testid="temporary-row"]');
      });

      it('comes back to the note from its row; a long note scrolls', async () => {
        if (phone) await drawer();
        await clickRow(note);
        await waitForBar('Temporary note');
        await closeDrawer();
        await byTestId('page-preview').waitForDisplayed({ timeout: 10_000 });
        await expectOnScreen('[data-testid="temporary-save"]');
        await expectOnScreen('[data-testid="temporary-discard"]');
        await expectScrollsToEnd('[data-testid="page-preview"]');
      });

      it('Save to Vault makes it an object of the vault with the same uuid', async () => {
        if (phone) await drawer();
        const uuid = (await rowUuid(note))!;
        await closeDrawer();
        expect(inVault(uuid)).toBe(false);
        await byTestId('temporary-save').click();
        await byTestId('temporary-bar').waitForExist({ reverse: true, timeout: 15_000 });
        expect(inVault(uuid)).toBe(true);
        expect(storedTemporary()).not.toContain(uuid);
        if (phone) await drawer();
        await browser.waitUntil(async () => (await treeTitles()).includes(note), {
          timeout: 10_000,
          timeoutMsg: 'the saved note is not in the tree',
        });
        expect(await sectionTitles()).toEqual([database]);
      });

      it('Discard asks, then deletes it and shows what was open before', async () => {
        if (phone) await drawer();
        const uuid = (await rowUuid(database))!;
        await clickRow(database);
        await closeDrawer();
        await waitForBar('Temporary database');

        await byTestId('temporary-discard').click();
        const modal = $('.confirm-modal');
        await modal.waitForDisplayed({ timeout: 5_000 });
        await expectOnScreen('[data-testid="temporary-discard-confirm"]');
        await expectOnScreen('[data-testid="temporary-discard-cancel"]');
        const undo = await enlarge('.confirm-modal');
        await expectReachable('[data-testid="temporary-discard-cancel"]');
        await expectReachable('[data-testid="temporary-discard-confirm"]');
        await undo();
        await byTestId('temporary-discard-confirm').click();

        await byTestId('temporary-bar').waitForExist({ reverse: true, timeout: 15_000 });
        await byTestId('temporary-section').waitForExist({ reverse: true, timeout: 10_000 });
        expect(storedTemporary()).not.toContain(uuid);
        expect(inVault(uuid)).toBe(false);
        // The saved note was open before it.
        await byTestId('page-preview').waitForDisplayed({ timeout: 10_000 });
        await browser.waitUntil(async () => (await browser.execute(() => document.title)).includes(note), {
          timeout: 10_000,
          timeoutMsg: 'the note that was open before is not shown',
        });
      });
    });
  }

  describe('quitting', () => {
    const note = 'Kept at quit';
    const database = 'Lost at quit';
    const rows = () => $$('[data-testid="quit-temporary-row"]');

    async function openQuitPrompt() {
      await byTestId('toolbar-close').click();
      await $('.confirm-modal').waitForDisplayed({ timeout: 5_000 });
      await browser.waitUntil(async () => (await rows().length) === 2, {
        timeout: 10_000,
        timeoutMsg: 'the quit prompt does not list the two temporary objects',
      });
    }

    it('lists the unsaved objects on a phone, with Cancel and Quit in reach', async () => {
      await asDesktop();
      await agentMakes(note, database, false);
      await waitForBar('Temporary database');
      await asPhone();
      await openQuitPrompt();
      expect(await texts('[data-testid="quit-temporary-row"] .title')).toEqual([note, database]);
      expect((await texts('[data-testid="quit-temporary-note"]'))[0]).toContain('2 temporary objects');
      await expectOnScreen('[data-testid="quit-temporary-save"]');
      await expectOnScreen('[data-testid="quit-cancel"]');
      await expectOnScreen('[data-testid="quit-confirm"]');
      const undo = await enlarge('.confirm-modal');
      await expectReachable('[data-testid="quit-cancel"]');
      await expectReachable('[data-testid="quit-confirm"]');
      await undo();
      // Cancel keeps them.
      await byTestId('quit-cancel').click();
      await $('.confirm-modal').waitForExist({ reverse: true, timeout: 5_000 });
      await byTestId('temporary-bar').waitForDisplayed({ timeout: 5_000 });
      await asDesktop();
    });

    it('Tab reaches every button of the prompt, Esc dismisses it', async () => {
      await openQuitPrompt();
      const focused = () => browser.execute(() => document.activeElement?.getAttribute('data-testid') ?? '');
      const seen: string[] = [];
      for (let i = 0; i < 4; i++) {
        await browser.keys('Tab');
        seen.push(await focused());
      }
      expect(seen).toEqual(['quit-temporary-save', 'quit-temporary-save', 'quit-cancel', 'quit-confirm']);
      await browser.keys('Escape');
      await $('.confirm-modal').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('saves one from the prompt, quits, and only the saved one is left', async () => {
      await openQuitPrompt();
      const uuids = await browser.execute(() =>
        Array.from(document.querySelectorAll('[data-testid="quit-temporary-row"]')).map((r) => r.getAttribute('data-uuid') ?? ''),
      );
      const [kept, lost] = uuids;
      await $(`[data-testid="quit-temporary-row"][data-uuid="${kept}"] [data-testid="quit-temporary-save"]`).click();
      const savedRow = $(`[data-testid="quit-temporary-row"][data-uuid="${kept}"]`);
      await browser.waitUntil(async () => (await savedRow.getAttribute('data-saved')) === 'true', {
        timeout: 15_000,
        timeoutMsg: 'the row was not marked as saved',
      });
      // The prompt stays, the saved row has no button, one object is left to delete.
      expect(await savedRow.$('[data-testid="quit-temporary-save"]').isExisting()).toBe(false);
      expect((await texts('[data-testid="quit-temporary-note"]'))[0]).toContain('One temporary object');
      expect(inVault(kept)).toBe(true);

      await byTestId('quit-confirm').click();
      // From here on the app ends: only the files are looked at.
      await waitFor(() => storedTemporary().length === 0, 'the temporary objects to be deleted');
      expect(inVault(kept)).toBe(true);
      expect(inVault(lost)).toBe(false);
    });
  });
});
