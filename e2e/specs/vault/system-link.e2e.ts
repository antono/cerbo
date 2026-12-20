import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { createPage } from './new-page-helpers.ts';
import { FIXTURE_VAULT_ID, sessionRoot } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// cerbo: links from other applications (spec `os-link-handler`): a second
// `cerbo-desktop <link>` hands the link to the running window, which opens
// the object, and exits without a window of its own. The session's launcher
// gives the second launch the same cache directory, so it finds the socket.

async function openedTitle(): Promise<string> {
  return browser.execute(() => document.title.split(' — ')[0]);
}

async function expectOpened(title: string) {
  await browser.waitUntil(async () => (await openedTitle()) === title, {
    timeout: 10_000,
    timeoutMsg: `"${title}" is not the open page`,
  });
}

function pageUuid(title: string): Promise<string | null> {
  return browser.execute(
    (t) =>
      Array.from(document.querySelectorAll('.page-list .item.page'))
        .find((row) => row.querySelector('.label')?.textContent === t)
        ?.getAttribute('data-uuid') ?? null,
    title,
  );
}

/** Open `link` the way the system does: run the handler with it. */
function openFromSystem(link: string): void {
  // Returns once the link is handed over: the second launch has no window.
  execFileSync(join(sessionRoot(), 'cerbo-desktop'), [link], { timeout: 30_000 });
}

describe('cerbo: links from other applications', () => {
  let index = '';
  let elsewhere = '';

  // Pages are made on the desktop size: the phone shows no sidebar tree.
  before(async () => {
    await asDesktop();
    await browser.waitUntil(async () => !!(await pageUuid('Index')), { timeout: 20_000, timeoutMsg: 'no Index row' });
    index = (await pageUuid('Index'))!;
    await createPage('Elsewhere');
    await expectOpened('Elsewhere');
    elsewhere = (await pageUuid('Elsewhere'))!;
  });

  for (const size of ['desktop', 'phone'] as const) {
    it(`a handed-over link opens its page in the running window (${size})`, async () => {
      await (size === 'phone' ? asPhone() : asDesktop());
      openFromSystem(`cerbo://${FIXTURE_VAULT_ID}/${index}`);
      await expectOpened('Index');

      // The vault-local form opens in the open vault.
      openFromSystem(`cerbo:///${elsewhere}`);
      await expectOpened('Elsewhere');
    });

    it(`a link that names no object shows an error (${size})`, async () => {
      await (size === 'phone' ? asPhone() : asDesktop());
      openFromSystem('cerbo://system/guide/usage');
      await $('.error-toast').waitForExist({ timeout: 10_000 });
      await expectOnScreen('.error-toast');
      const text = await browser.execute(() => document.querySelector('.error-toast')?.textContent ?? '');
      expect(text).toContain('cannot open the link');
      await browser.execute(() => document.querySelector<HTMLButtonElement>('.error-toast .toast-close')?.click());
    });
  }

  after(asDesktop);
});
