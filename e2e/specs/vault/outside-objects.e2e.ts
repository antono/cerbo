import { $, browser, expect } from '@wdio/globals';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionVaultDir } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen, waitForSettled } from '../phone.ts';

// Spec `vault-outside-changes` (change `refresh-objects-on-outside-change`):
// a page made outside the app (an import, the CLI, an outside agent) shows up
// in the tree and links to it resolve; renamed outside, the tree follows;
// removed outside, it leaves the tree and links to it break. No reload of the
// vault in between. The page is written straight into the session's copy of
// the vault, as `cerbo import-vault` does.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const tb = (id: string) => $(`[data-testid="${id}"]`);
const objectDir = (uuid: string) => join(sessionVaultDir(), 'vault', uuid);
const indexFile = () => join(objectDir(INDEX_UUID), 'page.md');

function meta(uuid: string, title: string): string {
  return `@prefix schema: <https://schema.org/> .
@prefix cerbo: <cerbo://system/ontology/> .
<cerbo:///${uuid}> a schema:NoteDigitalDocument ;
	schema:name "${title}" ;
	cerbo:slug "${title.toLowerCase().replace(/[^a-z0-9]+/g, '-')}" .
`;
}

/** Write a page into the vault folder from outside the app. */
function writeOutsidePage(uuid: string, title: string) {
  mkdirSync(objectDir(uuid), { recursive: true });
  writeFileSync(join(objectDir(uuid), 'page.md'), `# ${title}\n\nWritten outside the app.\n`);
  writeFileSync(join(objectDir(uuid), 'meta.ttl'), meta(uuid, title));
}

/** The tree row's title for `uuid`, or null when the tree has no such row. */
function rowTitle(uuid: string): Promise<string | null> {
  return browser.execute(
    (u) => document.querySelector(`.page-list .item.page[data-uuid="${u}"] .label`)?.textContent ?? null,
    uuid,
  );
}

async function waitForRowTitle(uuid: string, title: string | null) {
  await browser.waitUntil(async () => (await rowTitle(uuid)) === title, {
    timeout: 10_000,
    timeoutMsg: `the tree row of ${uuid} was ${JSON.stringify(await rowTitle(uuid))}, not ${JSON.stringify(title)}`,
  });
}

/** Whether the editor draws the link with text `text` as resolved (null: no such link). */
function linkResolved(text: string): Promise<boolean | null> {
  return browser.execute((t) => {
    const el = Array.from(document.querySelectorAll('[data-testid="page-editor-input"] .cm-lp-cerbo-link')).find(
      (e) => e.textContent === t,
    );
    return el ? el.getAttribute('data-cerbo-resolved') === 'true' : null;
  }, text);
}

async function waitForLink(text: string, resolved: boolean) {
  await browser.waitUntil(async () => (await linkResolved(text)) === resolved, {
    timeout: 10_000,
    timeoutMsg: `the link "${text}" was ${await linkResolved(text)}, not ${resolved ? 'resolved' : 'broken'}`,
  });
}

async function openIndex() {
  await $(`.page-list .item.page[data-uuid="${INDEX_UUID}"] .page-btn`).waitForExist({ timeout: 30_000 });
  await browser.execute((u) => {
    document.querySelector<HTMLElement>(`.page-list .item.page[data-uuid="${u}"] .page-btn`)!.click();
  }, INDEX_UUID);
  await browser.waitUntil(
    async () => ((await tb('toolbar-page-menu').getProperty('textContent')) ?? '').toString().trim() === 'Index',
    { timeout: 10_000 },
  );
  const mode = tb('floating-mode');
  if ((await mode.getAttribute('data-mode')) !== 'write') await mode.click();
  await $('[data-testid="page-editor-input"]').waitForDisplayed({ timeout: 10_000 });
}

/** Run the outside create, rename and remove against page `uuid` titled `title`. */
function outsideLifecycle(uuid: string, title: string, link: string, whenListed?: () => Promise<void>) {
  it('lists a page made outside the app, and a link to it resolves', async () => {
    // The open page links to an object that does not exist yet: broken.
    writeFileSync(indexFile(), `# Index\n\n[${link}](cerbo:///${uuid})\n`);
    await waitForLink(link, false);

    writeOutsidePage(uuid, title);
    await waitForRowTitle(uuid, title);
    await waitForLink(link, true);
    await whenListed?.();
  });

  it('shows the new title after a rename outside the app', async () => {
    writeFileSync(join(objectDir(uuid), 'meta.ttl'), meta(uuid, `${title} renamed`));
    await waitForRowTitle(uuid, `${title} renamed`);
  });

  it('drops a page removed outside the app, and links to it break', async () => {
    rmSync(objectDir(uuid), { recursive: true, force: true });
    await waitForRowTitle(uuid, null);
    await waitForLink(link, false);
  });
}

describe('objects changed outside the app', () => {
  let original = '';
  before(async () => {
    original = readFileSync(indexFile(), 'utf8');
    await openIndex();
  });
  after(async () => {
    writeFileSync(indexFile(), original);
    await browser.pause(1_000);
  });

  outsideLifecycle('a1b2c3d4-0000-4000-8000-000000000137', 'Imported outside', 'To imported');
});

// The same on a phone-sized window: the tree sits in a drawer, which is
// kept open, and the page made outside the app is listed and on screen there.
describe('objects changed outside the app (phone)', () => {
  const uuid = 'a1b2c3d4-0000-4000-8000-000000001370';
  let original = '';
  before(async () => {
    original = readFileSync(indexFile(), 'utf8');
    await asPhone();
    if (!(await tb('tree-drawer').isExisting())) {
      await tb('toolbar-left-panel').click();
      await waitForSettled('[data-testid="tree-drawer"]');
    }
  });
  after(async () => {
    if (await tb('tree-drawer').isExisting()) await browser.keys('Escape');
    writeFileSync(indexFile(), original);
    await browser.pause(1_000);
    await asDesktop();
  });

  outsideLifecycle(uuid, 'Phone outside', 'To phone page', async () => {
    await browser.execute((u) => {
      document.querySelector(`.page-list .item.page[data-uuid="${u}"]`)!.scrollIntoView({ block: 'center' });
    }, uuid);
    await expectOnScreen(`.page-list .item.page[data-uuid="${uuid}"] .page-btn`);
  });
});

// Typing in a page saves `page.md` only: the lists are not reloaded for it.
describe('saving a page', () => {
  it('does not reload the lists', async () => {
    await openIndex();
    await browser.execute(() => {
      (window as unknown as { __listReloads: number }).__listReloads = 0;
    });
    // A page-list call is what a reload makes; count them while typing.
    await browser.execute(() => {
      const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a?: unknown, o?: unknown) => Promise<unknown> } })
        .__TAURI_INTERNALS__;
      const orig = internals.invoke.bind(internals);
      internals.invoke = (c, a, o) => {
        if (c === 'page_list') (window as unknown as { __listReloads: number }).__listReloads++;
        return orig(c, a, o);
      };
    });
    await $('[data-testid="page-editor-input"]').click();
    await browser.keys(['Control', 'End']);
    await browser.keys('137'.split(''));
    // Autosave waits 800 ms; the watcher reports 200 ms after the save.
    await browser.waitUntil(() => readFileSync(indexFile(), 'utf8').includes('137'), { timeout: 10_000 });
    await browser.pause(1_500);
    expect(await browser.execute(() => (window as unknown as { __listReloads: number }).__listReloads)).toBe(0);
  });
});
