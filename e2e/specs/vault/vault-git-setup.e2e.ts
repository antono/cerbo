import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot, sessionVaultDir } from '../../session.ts';
import { git, indicator, setCerboIdentity } from './vault-git-helpers.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';
import { forgetHosts, knownHosts, SshServer } from './ssh-server.ts';

// Change `add-git-setup-in-vault-info`, task 3.3: spec `vault-git`, "Git
// setup in Vault info". The session's vault is not in git (the session skips
// the repository for `vault-git-setup` specs). Enable git from Vault info,
// add a remote (a local bare repository; no network) and watch Sync push to
// it. The field's HTTPS / SSH switch follows a pasted URL and rewrites it
// when flipped; an SSH remote (a throwaway sshd on 127.0.0.1) asks once
// whether to trust the host and for an encrypted key's passphrase (change
// `add-ssh-remotes`, task 6.3), on the desktop and on a phone.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const kindItem = (kind: 'https' | 'ssh') => byTestId(`vault-info-remote-url-kind-${kind}`);
const text = async (id: string) => ((await byTestId(id).getProperty('textContent')) ?? '').toString().trim();
const bareDir = () => join(sessionRoot(), 'srv', 'notes.git');

async function openVaultInfo(): Promise<void> {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue('>vault info');
  const item = $('.search-modal [data-action="vault.info"]');
  await item.waitForExist({ timeout: 10_000, timeoutMsg: 'command mode does not offer vault.info' });
  await item.click();
  await byTestId('vault-info-dialog').waitForDisplayed({ timeout: 10_000 });
}

/** Type `url` into the open URL field and press Enter. */
async function enterUrl(url: string): Promise<void> {
  const field = byTestId('vault-info-remote-url');
  await field.waitForDisplayed({ timeout: 10_000 });
  await field.clearValue();
  if (url) await field.setValue(url);
  await browser.keys('Enter');
}

function remoteHead(): string {
  return execFileSync('git', ['--git-dir', bareDir(), 'rev-parse', 'refs/heads/main'], { encoding: 'utf8' }).trim();
}

describe('git setup in Vault info', () => {
  before(async () => {
    setCerboIdentity();
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    // Let the app finish what it writes after opening the vault, so the
    // first commit holds it and the sync below meets a clean vault.
    await browser.pause(3_000);
    mkdirSync(join(sessionRoot(), 'srv'), { recursive: true });
    execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch=main', bareDir()]);
  });

  it('enables git on a vault that is not in git', async () => {
    expect(existsSync(join(sessionVaultDir(), '.git'))).toBe(false);
    await expect(indicator()).not.toExist();
    await openVaultInfo();
    await byTestId('vault-info-enable-git').waitForDisplayed({ timeout: 15_000 });
    await byTestId('vault-info-enable-git').click();
    // No URL: git only, no remote and no sync.
    await enterUrl('');
    await byTestId('vault-info-commits').waitForExist({ timeout: 30_000 });
    expect(await text('vault-info-commits')).toBe('1');
    expect(git('rev-list', '--count', 'HEAD').trim()).toBe('1');
    expect(git('log', '-1', '--format=%B')).toContain('Cerbo-Trigger: init');
    expect(git('remote').trim()).toBe('');
    expect(await text('vault-info-no-remote')).toBe('none');
    // The git indicator shows without reopening the vault.
    await indicator().waitForExist({ timeout: 15_000 });
  });

  for (const size of ['desktop', 'phone'] as const) {
    it(`sets the switch from a pasted URL and rewrites the URL when flipped (${size})`, async () => {
      if (size === 'phone') await asPhone();
      try {
        await byTestId('vault-info-add-remote').click();
        const field = byTestId('vault-info-remote-url');
        await field.waitForDisplayed({ timeout: 10_000 });
        await field.setValue('git@forge.example:u/notes.git');
        await browser.waitUntil(async () => (await kindItem('ssh').getAttribute('data-state')) === 'on', {
          timeout: 5_000,
          timeoutMsg: 'the switch did not follow the pasted SSH URL',
        });
        await expectOnScreen('[data-testid="vault-info-remote-url-kind"]');
        await expectOnScreen('[data-testid="vault-info-setup-confirm"]');
        await kindItem('https').click();
        await expect(field).toHaveValue('https://forge.example/u/notes.git');
        await kindItem('ssh').click();
        await expect(field).toHaveValue('git@forge.example:u/notes.git');
        expect(git('remote').trim()).toBe('');
        // Esc cancels the edit, not the dialog.
        await browser.keys('Escape');
        await byTestId('vault-info-git-setup').waitForExist({ reverse: true, timeout: 5_000 });
        await expect(byTestId('vault-info-dialog')).toBeDisplayed();
      } finally {
        if (size === 'phone') await asDesktop();
      }
    });
  }

  it('adds a remote, shows it and syncs to it at once', async () => {
    await byTestId('vault-info-add-remote').click();
    await enterUrl(bareDir());
    await byTestId('vault-info-origin').waitForExist({ timeout: 15_000 });
    expect(await text('vault-info-origin')).toBe(bareDir());
    expect(git('remote', 'get-url', 'origin').trim()).toBe(bareDir());
    // Sync ran: the bare repository has the vault's branch.
    await browser.waitUntil(
      async () => {
        try {
          return remoteHead() === git('rev-parse', 'HEAD').trim();
        } catch {
          return false;
        }
      },
      {
        timeout: 30_000,
        interval: 500,
        timeoutMsg: 'Sync never pushed to the new remote',
      },
    );
    await byTestId('sync-outcome').waitForExist({ timeout: 15_000 });
    expect(await byTestId('sync-outcome').getAttribute('data-kind')).toBe('done');
    await browser.keys('Escape');
    await byTestId('vault-info-dialog').waitForExist({ reverse: true, timeout: 5_000 });
  });

  describe('over SSH', () => {
    let server: SshServer | null = null;

    before(async function () {
      server = await SshServer.start();
      if (!server) {
        console.warn('sshd is not on PATH: the SSH remote e2e tests are skipped (run them in `devenv shell`)');
        this.skip();
      }
      server.newClientKey('id_ed25519');
    });

    after(async () => {
      server?.stop();
      await asDesktop();
    });

    /** Change the remote to the bare repository over SSH; the sync starts at once. */
    async function changeToSsh(): Promise<void> {
      // Setting the URL origin already has changes nothing and starts no
      // sync: point it at the plain path first.
      git('remote', 'set-url', 'origin', bareDir());
      await openVaultInfo();
      await byTestId('vault-info-change-remote').click();
      await enterUrl(server!.url(bareDir()));
    }

    async function waitForSyncDone(): Promise<void> {
      await browser.waitUntil(async () => (await byTestId('sync-outcome').getAttribute('data-kind')) === 'done', {
        timeout: 30_000,
        timeoutMsg: 'the sync over SSH did not finish',
      });
    }

    async function closeVaultInfo(): Promise<void> {
      await browser.keys('Escape');
      await byTestId('vault-info-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    }

    for (const size of ['desktop', 'phone'] as const) {
      it(`asks once whether to trust a new host, showing its fingerprint (${size})`, async () => {
        if (size === 'phone') await asPhone();
        forgetHosts();
        await changeToSsh();
        const dialog = byTestId('ssh-host-dialog');
        await dialog.waitForDisplayed({ timeout: 30_000 });
        expect(await text('ssh-host-fingerprint')).toBe(server!.fingerprint());
        expect(await text('ssh-host-name')).toBe(`127.0.0.1:${server!.port}`);
        await expectOnScreen('[data-testid="ssh-host-trust"]');
        await expectOnScreen('[data-testid="ssh-host-cancel"]');
        if (size === 'phone') {
          const undo = await enlarge('[data-testid="ssh-host-dialog"]');
          await expectReachable('[data-testid="ssh-host-trust"]');
          await undo();
        }
        await byTestId('ssh-host-trust').click();
        await dialog.waitForExist({ reverse: true, timeout: 5_000 });
        await browser.waitUntil(() => knownHosts().includes(`[127.0.0.1]:${server!.port} ssh-ed25519 `), {
          timeout: 30_000,
          timeoutMsg: 'the trusted host was not added to known_hosts',
        });
        await waitForSyncDone();
        expect(git('remote', 'get-url', 'origin').trim()).toBe(server!.url(bareDir()));
        expect(remoteHead()).toBe(git('rev-parse', 'HEAD').trim());
        await closeVaultInfo();
        if (size === 'phone') await asDesktop();
      });
    }

    it('asks for an encrypted key’s passphrase, again when it was wrong (desktop)', async () => {
      server!.newClientKey('id_ed25519', 'pass-137');
      await changeToSsh();
      const dialog = byTestId('ssh-passphrase-dialog');
      await dialog.waitForDisplayed({ timeout: 30_000 });
      expect(await text('ssh-passphrase-key')).toMatch(/id_ed25519$/);
      await expect(byTestId('ssh-passphrase-wrong')).not.toExist();
      await byTestId('ssh-passphrase-input').setValue('not-it');
      await byTestId('ssh-passphrase-submit').click();
      await byTestId('ssh-passphrase-wrong').waitForDisplayed({ timeout: 30_000 });
      await byTestId('ssh-passphrase-input').setValue('pass-137');
      await byTestId('ssh-passphrase-submit').click();
      await dialog.waitForExist({ reverse: true, timeout: 30_000 });
      await waitForSyncDone();
      await closeVaultInfo();
    });

    it('asks for the passphrase on a phone, with its buttons in reach', async () => {
      // Another key file: the passphrase above is remembered for its own key only.
      server!.newClientKey('id_ecdsa', 'pass-137');
      await asPhone();
      await changeToSsh();
      await byTestId('ssh-passphrase-dialog').waitForDisplayed({ timeout: 30_000 });
      expect(await text('ssh-passphrase-key')).toMatch(/id_ecdsa$/);
      await expectOnScreen('[data-testid="ssh-passphrase-submit"]');
      await expectOnScreen('[data-testid="ssh-passphrase-cancel"]');
      const undo = await enlarge('[data-testid="ssh-passphrase-dialog"]');
      await expectReachable('[data-testid="ssh-passphrase-submit"]');
      await undo();
      await byTestId('ssh-passphrase-input').setValue('pass-137');
      await byTestId('ssh-passphrase-submit').click();
      await byTestId('ssh-passphrase-dialog').waitForExist({ reverse: true, timeout: 30_000 });
      await waitForSyncDone();
      await closeVaultInfo();
      await asDesktop();
    });
  });
});
