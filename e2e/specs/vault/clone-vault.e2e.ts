import { $, browser, expect } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { sessionRoot } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';
import { knownHosts, SshServer } from './ssh-server.ts';

// Spec `vault-git`, "Add a vault by cloning", "Cloning a vault that is
// already registered" and "Empty repository" (change `add-vault-git`, task
// 7.3): the "Add vault from git" dialog clones a local bare repository,
// registers the vault with the id from its `cerbo.toml` and opens it; a second
// clone of the same vault is refused naming the first folder; an empty
// repository asks before a new vault is made. Repositories are made with the
// git program; no network. The URL field's HTTPS / SSH switch follows a
// pasted URL, and a clone over SSH (a throwaway sshd on 127.0.0.1) asks
// whether to trust the host (change `add-ssh-remotes`, task 6.3). While it
// clones, the dialog shows a spinner, then a bar with counts (change
// `clone-progress`, task 4.1; the session holds each stage 700 ms).

const CLONED_ID = '00000000-0000-4000-8000-000000000139';
const repoRoot = resolve(import.meta.dirname, '..', '..', '..');

const dialog = () => $('[data-testid="clone-vault-dialog"]');
const field = (id: string) => $(`[data-testid="${id}"]`);

function git(dir: string, ...args: string[]): string {
  return execFileSync('git', ['-C', dir, '-c', 'user.name=E2E', '-c', 'user.email=e2e@example.com', ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

/** A bare repository `<root>/srv/<name>.git` on `main`, holding a copy of the fixture vault with its own id (or nothing). */
function bareRepository(name: string, withVault: boolean, vaultId = CLONED_ID): string {
  const root = sessionRoot();
  const bare = join(root, 'srv', `${name}.git`);
  mkdirSync(join(root, 'srv'), { recursive: true });
  execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch=main', bare]);
  if (withVault) {
    const work = join(root, `work-${name}`);
    mkdirSync(work, { recursive: true });
    const fixture = join(repoRoot, 'test-vault.cerbo');
    for (const entry of ['vault', 'README.md', 'AGENTS.md', '.gitignore']) {
      if (existsSync(join(fixture, entry))) cpSync(join(fixture, entry), join(work, entry), { recursive: true });
    }
    const config = readFileSync(join(fixture, 'cerbo.toml'), 'utf8').replace(/^id = ".*"$/m, `id = "${vaultId}"`);
    writeFileSync(join(work, 'cerbo.toml'), config);
    git(work, 'init', '--quiet', '--initial-branch=main');
    git(work, 'add', '--all');
    git(work, 'commit', '--quiet', '--message=vault');
    git(work, 'push', '--quiet', bare, 'main');
  }
  return bare;
}

async function openCloneDialog() {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await browser.keys('clone'.split(''));
  // The first command is selected before the typed text filters the list.
  await browser.waitUntil(
    () => browser.execute(() => document.querySelector('.search-modal .command-item.selected')?.getAttribute('data-action') === 'vault.clone'),
    { timeout: 10_000, timeoutMsg: 'the command "vault.clone" was not selected' },
  );
  await browser.keys('Enter');
  await dialog().waitForDisplayed({ timeout: 10_000 });
}

/**
 * Press Clone once it can be hit: the hints under the fields come and go with
 * what was typed, and each moves the button.
 */
async function submit() {
  let covered = '';
  let place = '';
  const ready = async () => {
    const now = await browser.execute(() => {
      const button = document.querySelector('[data-testid="clone-submit"]') as HTMLButtonElement;
      const box = button.getBoundingClientRect();
      const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      return { free: !button.disabled && button.contains(top), top: top?.outerHTML.slice(0, 137) ?? '', place: `${box.left},${box.top}` };
    });
    covered = now.top;
    const still = now.place === place;
    place = now.place;
    return now.free && still;
  };
  await browser.waitUntil(ready, { timeout: 10_000, interval: 50 }).catch(() => {
    throw new Error(`the Clone button cannot be pressed; at its place: ${covered}`);
  });
  await field('clone-submit').click();
}

async function fill(url: string, path: string) {
  await field('clone-url').setValue(url);
  await field('clone-path').setValue(path);
}

function registry(): string {
  return readFileSync(join(sessionRoot(), 'config', 'cerbo', 'vaults.toml'), 'utf8');
}

/**
 * Wait until the vault cloned to `target` is open. The dialog closes before
 * that: the loading screen then takes clicks, and the editor takes the focus
 * (and the keys typed for the command palette) when it puts the caret back.
 */
async function waitForOpened(target: string) {
  await dialog().waitForExist({ reverse: true, timeout: 30_000 });
  const statePath = join(sessionRoot(), 'cache', 'cerbo', 'state.toml');
  const isActive = () => {
    const config = join(target, 'cerbo.toml');
    if (!existsSync(config) || !existsSync(statePath)) return false;
    const id = /^id = "(.*)"$/m.exec(readFileSync(config, 'utf8'))?.[1];
    return !!id && readFileSync(statePath, 'utf8').includes(`activeVaultId = "${id}"`);
  };
  const isShown = () =>
    browser.execute(() => {
      const page = document.querySelector('.page-editor') as HTMLElement | null;
      if (!page || document.querySelector('.loading-overlay')) return false;
      return !page.classList.contains('write-mode') || page.dataset.caretRestored === page.dataset.page;
    });
  await browser.waitUntil(async () => isActive() && (await isShown()), {
    timeout: 30_000,
    timeoutMsg: `the vault cloned to ${target} did not open`,
  });
}

describe('add vault from git', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  });

  // A dialog left open by a failed test would take the keys of the next ones.
  afterEach(async function () {
    if (this.currentTest?.state !== 'failed') return;
    for (let i = 0; i < 3 && (await $('.search-modal, [data-testid="clone-vault-dialog"]').isExisting()); i++) {
      await browser.keys('Escape');
      await browser.pause(300);
    }
  });

  it('clones a vault repository, registers it with its id and opens it', async () => {
    const bare = bareRepository('notes', true);
    const target = join(sessionRoot(), 'cloned', 'notes.cerbo');
    await openCloneDialog();
    await fill(bare, target);
    // The name defaults to the folder's.
    await expect(field('clone-name')).toHaveValue('notes');
    await submit();

    await waitForOpened(target);
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    // The cloned vault is the active one now.
    const statePath = join(sessionRoot(), 'cache', 'cerbo', 'state.toml');
    await browser.waitUntil(() => existsSync(statePath) && readFileSync(statePath, 'utf8').includes(CLONED_ID), {
      timeout: 10_000,
      timeoutMsg: 'the cloned vault was not opened',
    });

    expect(readFileSync(join(target, 'cerbo.toml'), 'utf8')).toContain(CLONED_ID);
    expect(existsSync(join(target, '.git'))).toBe(true);
    expect(registry()).toContain(CLONED_ID);
    expect(registry()).toContain(target);
  });

  it('refuses a second copy of the same vault, naming the folder it is registered at', async () => {
    const bare = join(sessionRoot(), 'srv', 'notes.git');
    const first = join(sessionRoot(), 'cloned', 'notes.cerbo');
    const second = join(sessionRoot(), 'cloned', 'notes2.cerbo');
    const before = registry();
    await openCloneDialog();
    await fill(bare, second);
    await submit();

    const error = field('clone-error');
    await error.waitForDisplayed({ timeout: 30_000 });
    expect(await error.getText()).toContain(first);
    expect(existsSync(second)).toBe(false);
    expect(registry()).toBe(before);

    await browser.keys('Escape');
    await dialog().waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('asks before making a new vault in an empty repository', async () => {
    const bare = bareRepository('fresh', false);
    const target = join(sessionRoot(), 'cloned', 'fresh.cerbo');
    await openCloneDialog();
    await fill(bare, target);
    await submit();

    await field('clone-empty-repository').waitForDisplayed({ timeout: 30_000 });
    // Nothing is kept until the person confirms.
    expect(existsSync(target)).toBe(false);
    await field('clone-init-confirm').click();

    await waitForOpened(target);
    await browser.waitUntil(() => existsSync(join(target, 'cerbo.toml')), { timeout: 10_000, timeoutMsg: 'no vault was made' });
    const id = /^id = "(.*)"$/m.exec(readFileSync(join(target, 'cerbo.toml'), 'utf8'))?.[1];
    expect(id).toBeTruthy();
    expect(registry()).toContain(id!);
    // The init changes are not committed: the repository has no commit.
    expect(() => git(target, 'rev-parse', '--verify', '--quiet', 'HEAD')).toThrow();
    expect(git(target, 'symbolic-ref', 'HEAD').trim()).toBe('refs/heads/main');
  });

  for (const size of ['desktop', 'phone'] as const) {
    it(`shows a spinner, then a bar with counts, while it clones (${size})`, async () => {
      const bare = bareRepository(`progress-${size}`, true, `00000000-0000-4000-8000-00000000014${size === 'phone' ? 2 : 1}`);
      const target = join(sessionRoot(), 'cloned', `progress-${size}.cerbo`);
      if (size === 'phone') await asPhone();
      try {
        await openCloneDialog();
        await fill(bare, target);
        await submit();

        await field('clone-spinner').waitForDisplayed({ timeout: 10_000 });
        await expect(field('clone-stage')).toHaveText(/^(Connecting|Receiving|Resolving)…$/);
        if (size === 'phone') await expectOnScreen('[data-testid="clone-progress"]');

        await field('clone-bar').waitForDisplayed({ timeout: 20_000 });
        await expect(field('clone-counts')).toHaveText(/^\d+ \/ \d+ (objects|deltas|files)/);
        await expect(field('clone-spinner')).not.toBeDisplayed();
        if (size === 'phone') {
          await expectOnScreen('[data-testid="clone-progress"]');
          // A phone whose screen is smaller than the page thinks: still reachable.
          const undo = await enlarge('[data-testid="clone-vault-dialog"]');
          try {
            await expectReachable('[data-testid="clone-counts"]');
          } finally {
            await undo();
          }
        }

        await waitForOpened(target);
        expect(registry()).toContain(target);
      } finally {
        if (size === 'phone') await asDesktop();
      }
    });

    it(`sets the switch from a pasted URL and rewrites the URL when flipped (${size})`, async () => {
      if (size === 'phone') await asPhone();
      try {
        await openCloneDialog();
        await field('clone-url').setValue('https://forge.example/u/notes.git');
        await expect(field('clone-url-kind-https')).toHaveAttribute('data-state', 'on');
        await expectOnScreen('[data-testid="clone-url-kind"]');
        await expectOnScreen('[data-testid="clone-submit"]');
        await field('clone-url-kind-ssh').click();
        await expect(field('clone-url')).toHaveValue('git@forge.example:u/notes.git');
        // An SSH URL is taken on the desktop: no problem shown, Clone enabled.
        await expect(field('clone-submit')).toBeEnabled();
        await browser.keys('Escape');
        await dialog().waitForExist({ reverse: true, timeout: 5_000 });
      } finally {
        if (size === 'phone') await asDesktop();
      }
    });
  }

  it('clones over SSH after asking whether to trust the host', async function () {
    const server = await SshServer.start();
    if (!server) {
      console.warn('sshd is not on PATH: the SSH clone e2e test is skipped (run it in `devenv shell`)');
      this.skip();
    }
    try {
      server.newClientKey('id_ed25519');
      const id = '00000000-0000-4000-8000-000000000140';
      const bare = bareRepository('over-ssh', true, id);
      const target = join(sessionRoot(), 'cloned', 'over-ssh.cerbo');
      await openCloneDialog();
      await fill(server.url(bare), target);
      await expect(field('clone-url-kind-ssh')).toHaveAttribute('data-state', 'on');
      await submit();

      await field('ssh-host-dialog').waitForDisplayed({ timeout: 30_000 });
      expect(await field('ssh-host-fingerprint').getText()).toBe(server.fingerprint());
      await field('ssh-host-trust').click();

      await waitForOpened(target);
      await browser.waitUntil(() => existsSync(join(target, 'cerbo.toml')), { timeout: 10_000, timeoutMsg: 'nothing was cloned' });
      expect(readFileSync(join(target, 'cerbo.toml'), 'utf8')).toContain(id);
      expect(git(target, 'remote', 'get-url', 'origin').trim()).toBe(server.url(bare));
      expect(registry()).toContain(id);
      expect(knownHosts()).toContain(`[127.0.0.1]:${server.port} ssh-ed25519 `);
    } finally {
      server.stop();
    }
  });
});
