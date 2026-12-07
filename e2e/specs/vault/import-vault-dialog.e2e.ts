import { $, browser, expect } from '@wdio/globals';

// "Import vault…" (`vault.import`, spec `vault-import-ui`): opened from command
// mode, the four steps, the source app cards, Next held back until a folder
// is chosen, Back, and Escape / the backdrop to close.
//
// Choosing a folder goes through the native folder picker, which WebDriver
// cannot drive, so the steps after "Folder" are left to the unit tests of
// `import-vault.ts` and the `vault_import_*` commands.

const dialog = () => $('[data-testid="import-vault-dialog"]');
const nextButton = () => dialog().$('.actions .primary-btn');
const backButton = () => dialog().$('.actions .secondary-btn');

function steps(): Promise<{ label: string; active: boolean; done: boolean }[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="import-vault-dialog"] .steps li'), (li) => ({
      label: (li.textContent ?? '').trim(),
      active: li.classList.contains('active'),
      done: li.classList.contains('done'),
    })),
  );
}

async function activeStep(): Promise<string | undefined> {
  return (await steps()).find((s) => s.active)?.label;
}

async function openFromCommandMode() {
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys(['Control', 'Shift', 'p']);
  await $('.search-modal .search-input').waitForDisplayed({ timeout: 10_000 });
  await browser.keys('obsidian'.split(''));
  await browser.waitUntil(
    () =>
      browser.execute(() => document.querySelector('.search-modal .command-item.selected')?.getAttribute('data-action') ?? null),
    { timeout: 10_000, timeoutMsg: 'no command selected' },
  ).then((id) => expect(id).toBe('vault.import'));
  await browser.keys('Enter');
  await $('.search-modal').waitForExist({ reverse: true, timeout: 10_000 });
  await dialog().waitForDisplayed({ timeout: 10_000 });
}

describe('import vault dialog', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  });

  it('opens from command mode on the Source step with Obsidian chosen', async () => {
    await openFromCommandMode();
    expect((await steps()).map((s) => s.label)).toEqual(['1 Source', '2 Folder', '3 Target', '4 Preview']);
    expect(await activeStep()).toBe('1 Source');
    await expect($('[data-testid="import-source-obsidian"]')).toHaveElementClass('selected');
    await expect($('[data-testid="import-source-tolaria"]')).not.toHaveElementClass('selected');
    // No Back on the first step; Next is enabled.
    await expect(backButton()).not.toExist();
    await expect(nextButton()).toBeEnabled();
  });

  it('switches the source app with its card', async () => {
    await $('[data-testid="import-source-tolaria"]').click();
    await expect($('[data-testid="import-source-tolaria"]')).toHaveElementClass('selected');
    await expect($('[data-testid="import-source-obsidian"]')).not.toHaveElementClass('selected');
  });

  it('goes to the Folder step, named after the chosen app, with Next held back until a folder is chosen', async () => {
    await nextButton().click();
    await browser.waitUntil(async () => (await activeStep()) === '2 Folder', { timeout: 5_000 });
    expect((await steps())[0].done).toBe(true);
    expect(await browser.execute(() => document.querySelector('[data-testid="import-vault-dialog"] .field-label')?.textContent)).toBe(
      'Tolaria folder',
    );
    await expect($('[data-testid="import-source-path"]')).toHaveValue('');
    await expect(nextButton()).toBeDisabled();
    // Enter does not get past the step either.
    await browser.execute(() => (document.querySelector('[data-testid="import-vault-dialog"]') as HTMLElement).focus());
    await browser.keys('Enter');
    await browser.pause(200);
    expect(await activeStep()).toBe('2 Folder');
  });

  it('goes back to the Source step with the choice kept', async () => {
    await backButton().click();
    await browser.waitUntil(async () => (await activeStep()) === '1 Source', { timeout: 5_000 });
    await expect($('[data-testid="import-source-tolaria"]')).toHaveElementClass('selected');
  });

  it('closes with Escape', async () => {
    await browser.keys('Escape');
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
  });

  it('closes on a backdrop click and starts over on the next open', async () => {
    await openFromCommandMode();
    expect(await activeStep()).toBe('1 Source');
    await expect($('[data-testid="import-source-obsidian"]')).toHaveElementClass('selected');
    await browser.execute(() =>
      (document.querySelector('[data-testid="import-vault-dialog"]')!.parentElement as HTMLElement).click(),
    );
    await dialog().waitForExist({ reverse: true, timeout: 10_000 });
  });
});
