import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';
import { INDEX_UUID, editIndex, git, headMessage, indicator, setCerboIdentity, startClean, waitForChanges } from './vault-git-helpers.ts';

// Spec `vault-git` "Agent drafts the commit message", scenario "No agent"
// (change `add-vault-git`, task 9.2): this session has no agent (the
// `no-agent` name, see e2e/session.ts), so the dialog shows the subject
// with an empty body the person fills in or leaves empty. The trailers are
// committed but never shown (change `hide-commit-trailers`).

const dialog = () => $('[data-testid="commit-dialog"]');
const byTestId = (id: string) => $(`[data-testid="${id}"]`);

describe('Commit dialog without an agent', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
  });

  for (const [size, resize] of [
    ['desktop', asDesktop],
    ['phone', asPhone],
  ] as const) {
    it(`shows the subject, no trailers and an empty body, and commits what the person wrote (${size})`, async () => {
      await resize();
      editIndex(`packing list ${size}`);
      await waitForChanges(1);
      await indicator().click();
      await dialog().waitForDisplayed({ timeout: 10_000 });
      await expect(byTestId('commit-subject')).toHaveText('Edit Index');
      await expect(byTestId('commit-trailers')).not.toExist();
      expect(await dialog().getText()).not.toMatch(/Cerbo-|Co-authored-by/);
      await browser.waitUntil(async () => (await dialog().getAttribute('data-draft')) === 'noAgent', {
        timeout: 15_000,
        timeoutMsg: 'the dialog did not say that no agent is available',
      });
      await expect(byTestId('commit-body')).toHaveValue('');
      await expect(byTestId('commit-confirm')).toHaveText('Commit without description');
      await expectOnScreen('[data-testid="commit-confirm"]');
      if (size === 'phone') {
        const undo = await enlarge('[data-testid="commit-dialog"]');
        await expectReachable('[data-testid="commit-confirm"]');
        await undo();
      }

      await byTestId('commit-body').setValue('Added the packing list.');
      await expect(byTestId('commit-confirm')).toHaveText('Commit');
      await byTestId('commit-confirm').click();
      await dialog().waitForExist({ reverse: true, timeout: 15_000 });

      const message = headMessage();
      expect(message).toMatch(/^Edit Index\n\nAdded the packing list\.\n\nCerbo-Format: 1\n/);
      expect(message).toContain('Cerbo-Trigger: user\n');
      expect(message).toContain(`Cerbo-Object: page ${INDEX_UUID} edited "Index"\n`);
      await waitForChanges(0);
    });
  }

  after(async () => {
    await asDesktop();
  });

  it('shows changes made while it was open instead of committing them', async () => {
    editIndex('visa');
    await waitForChanges(1);
    await indicator().click();
    await dialog().waitForDisplayed({ timeout: 10_000 });
    await expect(byTestId('commit-subject')).toHaveText('Edit Index');
    const head = git('rev-parse', 'HEAD').trim();

    // The page changes again while the dialog is open.
    editIndex('137 rooms');
    await byTestId('commit-body').setValue('Visa.');
    await byTestId('commit-confirm').click();
    await byTestId('commit-changed').waitForDisplayed({ timeout: 15_000 });
    expect(await byTestId('commit-changed').getText()).toContain('Nothing was committed');
    expect(git('rev-parse', 'HEAD').trim()).toBe(head);
    await expect(byTestId('commit-body')).toHaveValue('Visa.');

    // Seen again, it commits.
    await byTestId('commit-confirm').click();
    await dialog().waitForExist({ reverse: true, timeout: 15_000 });
    expect(headMessage()).toMatch(/^Edit Index\n\nVisa\.\n\n/);
    expect(git('show', 'HEAD', '--', `vault/${INDEX_UUID}/page.md`)).toContain('+137 rooms');
    await waitForChanges(0);
  });

  it('offers Commit changes in command mode for a git-backed vault', async () => {
    await browser.keys(['Control', 'Shift', 'p']);
    const search = $('.search-modal .search-input');
    await search.waitForDisplayed({ timeout: 10_000 });
    // Typed keys drop a repeated letter here (`comit`): set the text at once.
    await search.setValue('>commit');
    await browser.waitUntil(
      () => browser.execute(() => document.querySelector('.search-modal .command-item.selected')?.getAttribute('data-action')),
      {
        timeout: 10_000,
        timeoutMsg: 'no command selected',
      },
    ).catch(async (e) => {
      const state = await browser.execute(() => ({
        input: (document.querySelector('.search-modal .search-input') as HTMLInputElement | null)?.value,
        items: Array.from(document.querySelectorAll('.search-modal [data-action]')).map((el) => el.getAttribute('data-action')),
        html: document.querySelector('.search-modal')?.textContent?.slice(0, 400),
      }));
      throw new Error(`${e}: ${JSON.stringify(state)}`);
    }).then((id) => expect(id).toBe('git.commit'));
    await browser.keys('Enter');
    await dialog().waitForDisplayed({ timeout: 10_000 });
    await byTestId('commit-nothing').waitForDisplayed({ timeout: 10_000 });
    await byTestId('commit-cancel').click();
    await dialog().waitForExist({ reverse: true, timeout: 5_000 });
  });
});
