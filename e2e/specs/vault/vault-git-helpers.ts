// Shared steps of the `vault-git-*` specs (change `add-vault-git`, group 9).
// The session (e2e/session.ts) makes the fixture vault its own repository,
// every file committed, and gives the daemon no git identity of the user's.
import { $, browser } from '@wdio/globals';
import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot, sessionVaultDir } from '../../session.ts';

/** The fixture vault's one page, "Index". */
export const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';

/** Run the git program in the vault, with no user or system config. */
export function git(...args: string[]): string {
  return execFileSync('git', ['-C', sessionVaultDir(), '-c', 'user.name=E2E', '-c', 'user.email=e2e@example.com', ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

/** Give Cerbo a commit identity in its own settings. */
export function setCerboIdentity(): void {
  const dir = join(sessionRoot(), 'config', 'cerbo');
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'git.toml'), '[user]\nname = "E2E User"\nemail = "e2e@example.com"\n');
}

/** Change the Index page on disk, as an editor outside the app would. */
export function editIndex(line: string): void {
  appendFileSync(join(sessionVaultDir(), 'vault', INDEX_UUID, 'page.md'), `\n${line}\n`);
}

export const indicator = () => $('[data-testid="git-status"]');

/** Make the indicator read the status again (it does on window focus). */
export async function refreshIndicator(): Promise<void> {
  await browser.execute(() => window.dispatchEvent(new Event('focus')));
}

/** Wait until the indicator shows `count` changes. */
export async function waitForChanges(count: number, timeout = 20_000): Promise<void> {
  await indicator().waitForExist({ timeout });
  await browser.waitUntil(
    async () => {
      await refreshIndicator();
      return (await indicator().getAttribute('data-changes')) === String(count);
    },
    { timeout, interval: 500, timeoutMsg: `the git indicator never showed ${count} changes` },
  );
}

/** Commit whatever the app's open left changed (a refreshed guide block), so a spec starts clean. */
export async function startClean(): Promise<void> {
  await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  await indicator().waitForExist({ timeout: 30_000 });
  if (git('status', '--porcelain').trim()) {
    git('add', '--all');
    git('commit', '--quiet', '--message=after open');
  }
  await waitForChanges(0);
}

/** The full message of HEAD. */
export function headMessage(): string {
  return git('log', '-1', '--format=%B');
}
