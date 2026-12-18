import { $, browser, expect } from '@wdio/globals';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot, sessionVaultDir } from '../../session.ts';
import { git, setCerboIdentity, startClean, waitForChanges } from './vault-git-helpers.ts';

// Change `add-vault-git`, task 9.7: spec `vault-git-lfs` "Missing attachment
// content", scenario "Offline after fetch". Another machine ("the laptop")
// pushes a page showing a new image attachment, its bytes in the remote's
// LFS store (`origin` is a local bare repository: Cerbo copies LFS objects
// from its `lfs/objects/`). The vault's LFS server is first unreachable
// (`lfs.url` points to a closed local port): the sync merges, and the page
// shows the image as not downloaded. Once the server is back, the next sync
// downloads it and the page shows the image. No network.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);
const outcome = () => byTestId('sync-outcome');

/** The attachment and the page that shows it, both new on the laptop. */
const SCAN = '5ca0e137-0000-4000-8000-0000000001a7';
const PAGE = '5ca0e137-0000-4000-8000-0000000001a8';
/** A tiny PNG (1x1, transparent). */
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

const laptopDir = () => join(sessionRoot(), 'laptop');
const bareDir = () => join(sessionRoot(), 'srv', 'notes.git');
const scanOnDisk = () => readFileSync(join(sessionVaultDir(), 'vault', SCAN, 'scan.png'));

function laptopGit(...args: string[]): string {
  return execFileSync('git', ['-C', laptopDir(), '-c', 'user.name=Laptop', '-c', 'user.email=laptop@example.com', ...args], {
    encoding: 'utf8',
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
  });
}

/** Commit what the app itself changed meanwhile, so a sync is not refused for it. */
function commitLeftovers(): void {
  if (git('status', '--porcelain').trim()) {
    git('add', '--all');
    git('commit', '--quiet', '--message=app changes');
  }
}

/**
 * On the laptop, as Cerbo with LFS would: the attachment committed as its
 * LFS pointer under Cerbo's `.gitattributes`, its bytes in the remote's LFS
 * store, and a page that shows it; pushed.
 */
function pushAttachmentFromLaptop(): void {
  const laptop = laptopDir();
  writeFileSync(
    join(laptop, '.gitattributes'),
    [
      'vault/** filter=lfs diff=lfs merge=lfs -text',
      'trash/** filter=lfs diff=lfs merge=lfs -text',
      'vault/*/page.md !filter !diff !merge !text',
      'trash/*/page.md !filter !diff !merge !text',
      'vault/*/meta.ttl !filter !diff !text merge=cerbo-ttl',
      'trash/*/meta.ttl !filter !diff !text merge=cerbo-ttl',
      '',
    ].join('\n'),
  );
  const oid = createHash('sha256').update(PNG).digest('hex');
  const store = join(bareDir(), 'lfs', 'objects', oid.slice(0, 2), oid.slice(2, 4));
  mkdirSync(store, { recursive: true });
  writeFileSync(join(store, oid), PNG);

  const scan = join(laptop, 'vault', SCAN);
  mkdirSync(scan, { recursive: true });
  writeFileSync(
    join(scan, 'meta.ttl'),
    `@prefix schema: <https://schema.org/> .\n<cerbo:///${SCAN}> a schema:MediaObject ;\n\tschema:name "scan.png" ;\n\tschema:encodingFormat "image/png" .\n`,
  );
  writeFileSync(join(scan, 'scan.png'), `version https://git-lfs.github.com/spec/v1\noid sha256:${oid}\nsize ${PNG.length}\n`);

  const page = join(laptop, 'vault', PAGE);
  mkdirSync(page, { recursive: true });
  writeFileSync(
    join(page, 'meta.ttl'),
    `@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n@prefix schema: <https://schema.org/> .\n<cerbo:///${PAGE}> a schema:NoteDigitalDocument ;\n\tschema:name "Scan" ;\n\tschema:dateCreated "2026-12-06T10:00:00+00:00"^^xsd:dateTime ;\n\tschema:dateModified "2026-12-06T10:00:00+00:00"^^xsd:dateTime .\n`,
  );
  writeFileSync(join(page, 'page.md'), `The scan:\n\n![scan](cerbo:///${SCAN})\n`);

  laptopGit('add', '--all');
  laptopGit('commit', '--quiet', '--message=Add scan');
  laptopGit('push', '--quiet', 'origin', 'main');
}

async function waitForOutcome(kind: string): Promise<string> {
  try {
    await browser.waitUntil(async () => (await outcome().isExisting()) && (await outcome().getAttribute('data-kind')) === kind, {
      timeout: 30_000,
      interval: 300,
    });
  } catch {
    const seen = await browser.execute(() => document.querySelector('[data-testid="remote-notice"]')?.textContent ?? 'no notice');
    throw new Error(`the sync never ended with ${kind}: ${seen}`);
  }
  return outcome().getText();
}

async function dismissNotices(): Promise<void> {
  while (await byTestId('remote-later').isExisting()) {
    await byTestId('remote-later').click();
  }
}

/** Run "Sync with remote" from command mode. */
async function syncFromCommandMode(): Promise<void> {
  await browser.keys(['Control', 'Shift', 'p']);
  const search = $('.search-modal .search-input');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue('>sync with remote');
  await browser.waitUntil(
    async () =>
      (await browser.execute(() => document.querySelector('.search-modal .command-item.selected')?.getAttribute('data-action'))) === 'git.sync',
    { timeout: 10_000, timeoutMsg: 'Sync with remote was not offered' },
  );
  await browser.keys('Enter');
}

/** Open the page `uuid` from the page list once it is listed. */
async function openListedPage(uuid: string): Promise<void> {
  const row = $(`.page-list .item.page[data-uuid="${uuid}"] .page-btn`);
  await row.waitForExist({ timeout: 15_000, timeoutMsg: 'the merged page never showed in the list' });
  await row.click();
}

const placeholder = () => $(`[data-testid="page-preview"] [data-cerbo-not-downloaded="${SCAN}"]`);
const image = () => $(`[data-testid="page-preview"] img[data-cerbo-uuid="${SCAN}"]`);

describe('an attachment the LFS server could not deliver', () => {
  before(async () => {
    setCerboIdentity();
    await startClean();
    // Let the app finish what it writes after opening the vault.
    await browser.pause(3_000);
    commitLeftovers();
    mkdirSync(join(sessionRoot(), 'srv'), { recursive: true });
    execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch=main', bareDir()]);
    git('remote', 'add', 'origin', bareDir());
    git('push', '--quiet', '-u', 'origin', 'main');
    execFileSync('git', ['clone', '--quiet', bareDir(), laptopDir()]);
    // The vault's LFS server cannot be reached: nothing listens on port 1.
    git('config', 'lfs.url', 'http://127.0.0.1:1/notes.git/info/lfs');
  });

  it('shows as not downloaded after a merge while the LFS server is unreachable', async () => {
    pushAttachmentFromLaptop();
    commitLeftovers();
    await syncFromCommandMode();
    // Pulled (or merged, when the app had committed meanwhile).
    expect(await waitForOutcome('done')).toMatch(
      /^Synced: 1 new commit (pulled|merged and pushed)\. 1 attachment is not downloaded yet; the next sync tries again\.$/,
    );
    await dismissNotices();
    // The file keeps its pointer, and the pointer is no change to commit.
    expect(scanOnDisk().toString('utf8')).toContain('version https://git-lfs.github.com/spec/v1');
    await waitForChanges(0);

    await openListedPage(PAGE);
    await placeholder().waitForExist({ timeout: 15_000 });
    await expect(placeholder()).toHaveText(expect.stringContaining('not downloaded'));
    await expect(image()).not.toExist();
    // Opening the page may rewrite it (its metadata): commit that now, while
    // the attachment still holds its pointer, so only the download is left.
    await browser.pause(3_000);
    commitLeftovers();
    await waitForChanges(0);
  });

  it('is downloaded by the next successful sync, and the page shows the image', async () => {
    git('config', '--unset', 'lfs.url');
    commitLeftovers();
    await syncFromCommandMode();
    expect(await waitForOutcome('done')).not.toContain('not downloaded');
    await dismissNotices();
    expect(scanOnDisk().equals(PNG)).toBe(true);
    await image().waitForExist({ timeout: 15_000 });
    await expect(placeholder()).not.toExist();
    // The downloaded bytes are the committed attachment: no change (Cerbo's
    // status compares them with the pointer's oid).
    await waitForChanges(0);
  });
});
