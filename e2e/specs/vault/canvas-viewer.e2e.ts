import { $, $$, browser, expect } from '@wdio/globals';
import { ANN_UUID, CANVAS_UUID, CARD, EDGE, GROUP_EDGE } from '../../fixtures/canvas.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';

// Spec `canvas-editor` (change `add-canvas-object`, tasks 6.1 and 6.2): the
// board of a canvas with its cards, edges (one ending at a group), group and a
// missing object; text, object and link cards added from the toolbar, a card
// moved and two cards connected, all saved and shown again after a reload; a
// change an agent made shown, a save refused for a stale read reloaded, an
// edit made again after an outside change saved; a group moved with its
// cards; an edge label edited; an object opened from its card; a new canvas
// from the New menu; on a phone, the toolbar on screen, a text card added,
// and every dialog's buttons reachable. The name holds `canvas-viewer`
// so the session writes the "Board" fixture (`e2e/fixtures/canvas.ts`).
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM;
// buttons are clicked through the DOM (its pointer lands off on a phone-sized
// window), and only the board's drags use the pointer.

type Card = { id: string; type: string; x: number; y: number; width: number; height: number; [k: string]: unknown };
type Edge = { id: string; fromNode: string; toNode: string; fromSide?: string; toSide?: string; label?: string };
type Canvas = { title: string; version: string; nodes: Card[]; edges: Edge[] };

const tb = (id: string) => $(`[data-testid="${id}"]`);
const cardSel = (id: string) => `[data-testid="canvas-card"][data-card-id="${id}"]`;

/** The canvas as core reads it from `canvas.json`. */
function readCanvas(uuid = CANVAS_UUID): Promise<Canvas> {
  return browser.execute(async (u) => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    return (await t.invoke('canvas_read', { uuid: u })) as Canvas;
  }, uuid);
}

/** Wait until the saved canvas passes `check` (saves follow the last change by ~500 ms). */
async function waitForSaved(check: (c: Canvas) => boolean, what: string): Promise<Canvas> {
  let last: Canvas | undefined;
  await browser.waitUntil(
    async () => {
      last = await readCanvas();
      return check(last);
    },
    { timeout: 10_000, interval: 250, timeoutMsg: `${what}: ${JSON.stringify(last)}` },
  );
  return last!;
}

/** Change the canvas the way an agent does: `canvas_edit` on the last read version. */
async function editAsAgent(ops: unknown[]): Promise<void> {
  const { version } = await readCanvas();
  await browser.execute(
    async (u, o, v) => {
      const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
      await t.invoke('canvas_edit', { uuid: u, ops: o, baseVersion: v });
    },
    CANVAS_UUID,
    ops,
    version,
  );
}

/** The text the board shows on text card `id`. */
function shownText(id: string): Promise<string> {
  return browser.execute(
    (s) => document.querySelector(`${s} [data-testid="canvas-text"]`)?.textContent?.trim() ?? '',
    cardSel(id),
  );
}

/** Wait until the board shows `text` on text card `id`. */
async function waitForShownText(id: string, text: string, what: string) {
  await browser.waitUntil(async () => (await shownText(id)) === text, { timeout: 10_000, interval: 250, timeoutMsg: what });
}

/** Open the text dialog of text card `id` (a double click on it) and save `text`. */
async function editText(id: string, text: string) {
  await browser.execute((s) => document.querySelector(s)!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), cardSel(id));
  await tb('canvas-text-dialog').waitForDisplayed({ timeout: 5_000 });
  await typeInto('[data-testid="canvas-text-dialog-input"]', text);
  await click('[data-testid="canvas-text-dialog-save"]');
  await tb('canvas-text-dialog').waitForExist({ reverse: true, timeout: 5_000 });
}

/** Open the label dialog of edge `id` (a double click on its label). */
async function openLabel(id: string) {
  await browser.execute(
    (e) => document.querySelector(`[data-testid="canvas-edge-label"][data-edge-id="${e}"]`)!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })),
    id,
  );
  await tb('canvas-label-dialog').waitForDisplayed({ timeout: 5_000 });
}

/** Ids of the cards on the board. */
function boardCards(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[data-testid="canvas-card"]')].map((c) => c.getAttribute('data-card-id') ?? ''),
  );
}

/** Ids of the edges on the board. */
function boardEdges(): Promise<string[]> {
  return browser.execute(() => [...document.querySelectorAll('.svelte-flow__edge')].map((e) => e.getAttribute('data-id') ?? ''));
}

/** Click through the DOM (see above). */
async function click(selector: string) {
  await $(selector).waitForExist({ timeout: 10_000 });
  await browser.execute((s) => document.querySelector<HTMLElement>(s)!.click(), selector);
}

/** Type `text` into the focused field, as typing does (`browser.keys` drops repeated letters). */
async function typeInto(selector: string, text: string) {
  await $(selector).waitForExist({ timeout: 5_000 });
  await browser.execute(
    (s, t) => {
      const el = document.querySelector<HTMLInputElement | HTMLTextAreaElement>(s)!;
      el.focus();
      el.select();
      document.execCommand('insertText', false, t);
    },
    selector,
    text,
  );
}

/** The title the open viewer shows. */
function shownTitle(): Promise<string | undefined> {
  return browser.execute(() => document.querySelector('[data-testid="viewer-title"]')?.textContent?.trim());
}

/** The open object's title as the window names it. */
function windowTitle(): Promise<string> {
  return browser.execute(() => document.title.split(' — ')[0]);
}

/** Open the canvas `title` from its row in the tree, until its viewer shows. */
async function openCanvas(uuid = CANVAS_UUID, title = 'Board') {
  const row = `.page-list .item.page[data-uuid="${uuid}"] .page-btn`;
  await $(row).waitForExist({ timeout: 30_000 });
  const open = async () => (await tb('canvas-viewer').isExisting()) && (await shownTitle()) === title;
  await browser.waitUntil(
    async () => {
      if (await open()) return true;
      await browser.execute((s) => document.querySelector<HTMLElement>(s)?.click(), row);
      await browser.pause(500);
      return open();
    },
    { timeout: 20_000, interval: 250, timeoutMsg: `the canvas ${title} never opened` },
  );
}

/** Switch the canvas between view (`preview`) and edit (`write`) mode. */
async function setMode(target: 'write' | 'preview') {
  const toggle = tb('floating-mode');
  if ((await toggle.getAttribute('data-mode')) !== target) await click('[data-testid="floating-mode"]');
  await browser.waitUntil(async () => (await toggle.getAttribute('data-mode')) === target, {
    timeout: 10_000,
    timeoutMsg: `canvas did not switch to ${target} mode`,
  });
}

/** The middle of `selector` on screen, in whole pixels. */
async function centerOf(selector: string): Promise<{ x: number; y: number }> {
  return browser.execute((s) => {
    const r = document.querySelector(s)!.getBoundingClientRect();
    return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
  }, selector);
}

/** Drag with the pointer from `from` to `to`, in small steps as a hand does. */
async function drag(from: { x: number; y: number }, to: { x: number; y: number }) {
  const steps = 8;
  let chain = browser.action('pointer').move({ origin: 'viewport', ...from }).down({ button: 0 }).pause(50);
  for (let i = 1; i <= steps; i++) {
    chain = chain.move({
      origin: 'viewport',
      x: Math.round(from.x + ((to.x - from.x) * i) / steps),
      y: Math.round(from.y + ((to.y - from.y) * i) / steps),
      duration: 20,
    });
  }
  await chain.pause(50).up({ button: 0 }).perform();
}

/** Add a text card through the toolbar and its dialog. */
async function addText(text: string) {
  await click('[data-testid="canvas-add-text"]');
  await tb('canvas-text-dialog').waitForDisplayed({ timeout: 5_000 });
  await typeInto('[data-testid="canvas-text-dialog-input"]', text);
  await click('[data-testid="canvas-text-dialog-save"]');
  await tb('canvas-text-dialog').waitForExist({ reverse: true, timeout: 5_000 });
}

/**
 * A touchpad pinch over the board (spec `touchpad-pinch`). WebDriver has none,
 * so this sends what the app sends for one: the pointer's place and the scale.
 */
async function pinchZoomsBoard() {
  const state = () =>
    browser.execute(() => ({
      board: new DOMMatrix(getComputedStyle(document.querySelector('.svelte-flow__viewport')!).transform).a,
      interface: visualViewport!.scale * devicePixelRatio,
    }));
  const before = await state();
  await browser.execute(async () => {
    const r = document.querySelector('[data-testid="canvas-board"]')!.getBoundingClientRect();
    const payload = { x: (r.left + r.width / 2) / innerWidth, y: (r.top + r.height / 2) / innerHeight, factor: 1.1 };
    const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string, args: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
    await tauri.invoke('plugin:event|emit', { event: 'touchpad-pinch', payload });
  });
  await browser.waitUntil(async () => Math.abs((await state()).board / before.board - 1.1) < 0.01, {
    timeout: 5_000,
    timeoutMsg: 'the pinch did not zoom the board by its scale',
  });
  expect((await state()).interface).toBe(before.interface);
}

describe('canvas viewer', () => {
  before(async () => {
    await asDesktop();
    await openCanvas();
  });

  it('shows the board: cards, the group in its colour, the edges with their labels', async () => {
    await browser.waitUntil(async () => (await boardCards()).length === 4, { timeout: 10_000, timeoutMsg: 'not four cards' });
    expect((await boardCards()).sort()).toEqual([CARD.dashin, CARD.missing, CARD.group, CARD.text].sort());
    // The edge to the group is drawn too, though a group takes no new edges.
    await browser.waitUntil(async () => (await boardEdges()).length === 2, { timeout: 10_000, timeoutMsg: 'not two edges' });
    expect((await boardEdges()).sort()).toEqual([EDGE, GROUP_EDGE].sort());
    const shown = await browser.execute(
      (t, g, d) => ({
        text: document.querySelector(`[data-card-id="${t}"] [data-testid="canvas-text"]`)?.innerHTML ?? '',
        group: document.querySelector(`[data-card-id="${g}"] [data-testid="canvas-group-label"]`)?.textContent?.trim(),
        tinted: document.querySelector(`[data-card-id="${g}"]`)?.classList.contains('tinted'),
        dashin: document.querySelector(`[data-card-id="${d}"] [data-testid="canvas-file-title"]`)?.textContent?.trim(),
        label: document.querySelector(`[data-testid="canvas-edge-label"][data-edge-id="e1"]`)?.textContent?.trim(),
        groupLabel: document.querySelector(`[data-testid="canvas-edge-label"][data-edge-id="e2"]`)?.textContent?.trim(),
        groupPath: document.querySelector('.svelte-flow__edge[data-id="e2"] path')?.getAttribute('d') ?? '',
        // The text in its own colour, not the card's background (a Tailwind
        // utility named like a class once painted it so).
        textColor: getComputedStyle(document.querySelector(`[data-card-id="${t}"] [data-testid="canvas-text"]`)!).color,
        cardBg: getComputedStyle(document.querySelector(`[data-card-id="${t}"]`)!).backgroundColor,
      }),
      CARD.text,
      CARD.group,
      CARD.dashin,
    );
    expect(shown.text).toContain('<strong>Start</strong>');
    expect(shown.group).toBe('Plan');
    expect(shown.tinted).toBe(true);
    expect(shown.dashin).toBe('Dashin');
    expect(shown.label).toBe('about');
    expect(shown.groupLabel).toBe('part of');
    expect(shown.groupPath).not.toBe('');
    expect(shown.textColor).not.toBe(shown.cardBg);
    // The note's start under its title, a missing object said so.
    await browser.waitUntil(
      () => browser.execute((d) => document.querySelector(`[data-card-id="${d}"] [data-testid="canvas-file-excerpt"]`)?.textContent ?? '', CARD.dashin),
      { timeout: 10_000, timeoutMsg: 'no excerpt of Dashin' },
    ).then((t) => expect(t).toContain('A town by the river.'));
    expect(await $(`${cardSel(CARD.missing)} [data-testid="canvas-file-missing"]`).isExisting()).toBe(true);
    // Every card fitted into the board.
    const inView = await browser.execute(() => {
      const board = document.querySelector('[data-testid="canvas-board"]')!.getBoundingClientRect();
      return [...document.querySelectorAll('[data-testid="canvas-card"]')].every((c) => {
        const r = c.getBoundingClientRect();
        return r.left >= board.left - 1 && r.top >= board.top - 1 && r.right <= board.right + 1 && r.bottom <= board.bottom + 1;
      });
    });
    expect(inView).toBe(true);
  });

  it('opens in view mode and its zoom buttons work', async () => {
    await expect(tb('canvas-viewer')).toHaveAttribute('data-mode', 'preview');
    expect(await tb('canvas-add-text').isExisting()).toBe(false);
    const board = await browser.execute(() => document.querySelector('[data-testid="canvas-board"]')!.getBoundingClientRect().toJSON());
    const before = await browser.execute(() => document.querySelector<HTMLElement>('.svelte-flow__viewport')!.style.transform);
    await click('[data-testid="canvas-zoom-in"]');
    await browser.waitUntil(
      async () => (await browser.execute(() => document.querySelector<HTMLElement>('.svelte-flow__viewport')!.style.transform)) !== before,
      { timeout: 5_000, timeoutMsg: 'Zoom in did not change the board' },
    );
    const zoomed = await browser.execute(() => document.querySelector<HTMLElement>('.svelte-flow__viewport')!.style.transform);
    await click('[data-testid="canvas-zoom-out"]');
    await browser.waitUntil(
      async () => (await browser.execute(() => document.querySelector<HTMLElement>('.svelte-flow__viewport')!.style.transform)) !== zoomed,
      { timeout: 5_000, timeoutMsg: 'Zoom out did not change the board' },
    );
    expect(board.width).toBeGreaterThan(0);
    // View mode does not edit: a double-click opens no text dialog.
    await browser.execute((s) => document.querySelector(s)!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), cardSel(CARD.text));
    expect(await tb('canvas-text-dialog').isExisting()).toBe(false);
  });

  it('adds a text card and an object card from the toolbar and saves them', async () => {
    await setMode('write');
    await addText('Idea');
    let saved = await waitForSaved((c) => c.nodes.some((n) => n.type === 'text' && n.text === 'Idea'), 'the text card was not saved');
    const idea = saved.nodes.find((n) => n.text === 'Idea')!;
    expect(await boardCards()).toContain(idea.id);

    await click('[data-testid="canvas-add-object"]');
    await tb('canvas-object-picker').waitForDisplayed({ timeout: 5_000 });
    await typeInto('[data-testid="canvas-object-search"]', 'Ann');
    await click(`[data-testid="canvas-object-option"][data-uuid="${ANN_UUID}"]`);
    await tb('canvas-object-picker').waitForExist({ reverse: true, timeout: 5_000 });
    saved = await waitForSaved((c) => c.nodes.some((n) => n.file === `cerbo:///${ANN_UUID}`), 'the object card was not saved');
    const ann = saved.nodes.find((n) => n.file === `cerbo:///${ANN_UUID}`)!;
    await browser.waitUntil(
      () => browser.execute((s) => document.querySelector(`${s} [data-testid="canvas-file-title"]`)?.textContent?.trim(), cardSel(ann.id)),
      { timeout: 10_000, timeoutMsg: 'the card of Ann shows no title' },
    ).then((t) => expect(t).toBe('Ann'));
    // Both were put in the middle of the view: their centres meet.
    expect(Math.abs(idea.x + idea.width / 2 - (ann.x + ann.width / 2))).toBeLessThan(2);
    // Groups, colours and the edge are kept.
    expect(saved.nodes.find((n) => n.id === CARD.group)).toMatchObject({ color: '1', label: 'Plan' });
    expect(saved.edges.map((e) => e.id).sort()).toEqual([EDGE, GROUP_EDGE].sort());
  });

  it('moves a card by dragging it and connects two cards from a side handle', async () => {
    let saved = await readCanvas();
    const idea = saved.nodes.find((n) => n.text === 'Idea')!;
    const ann = saved.nodes.find((n) => n.file === `cerbo:///${ANN_UUID}`)!;
    // Ann lies over Idea: drag Ann down by its body, off the text card.
    const from = await centerOf(`${cardSel(ann.id)} .excerpt, ${cardSel(ann.id)}`);
    await drag({ x: from.x + 60, y: from.y + 40 }, { x: from.x + 60, y: from.y + 240 });
    saved = await waitForSaved((c) => c.nodes.find((n) => n.id === ann.id)!.y > ann.y + 50, 'the moved card was not saved');
    expect(saved.nodes.find((n) => n.id === ann.id)!.x).toBe(ann.x);

    // Show the handles, then drag from Idea's bottom one to Ann's top one.
    await browser.execute((s) => document.querySelector(s)?.closest('.svelte-flow__node')?.dispatchEvent(new MouseEvent('mouseover', { bubbles: true })), cardSel(idea.id));
    const start = await centerOf(`.svelte-flow__node[data-id="${idea.id}"] [data-testid="canvas-handle"][data-side="bottom"]`);
    const end = await centerOf(`.svelte-flow__node[data-id="${ann.id}"] [data-testid="canvas-handle"][data-side="top"]`);
    await drag(start, end);
    saved = await waitForSaved((c) => c.edges.length === 3, 'the new edge was not saved');
    const edge = saved.edges.find((e) => e.id !== EDGE && e.id !== GROUP_EDGE)!;
    expect(edge).toMatchObject({ fromNode: idea.id, fromSide: 'bottom', toNode: ann.id, toSide: 'top' });
    expect(await boardEdges()).toContain(edge.id);
  });

  it('shows the saved cards and edges again after a reload', async () => {
    const saved = await readCanvas();
    await browser.refresh();
    await openCanvas();
    await setMode('write');
    await browser.waitUntil(async () => (await boardCards()).length === saved.nodes.length, {
      timeout: 10_000,
      timeoutMsg: `not ${saved.nodes.length} cards after the reload`,
    });
    expect((await boardCards()).sort()).toEqual(saved.nodes.map((n) => n.id).sort());
    expect((await boardEdges()).sort()).toEqual(saved.edges.map((e) => e.id).sort());
    const texts = await browser.execute(() =>
      [...document.querySelectorAll('[data-testid="canvas-text"]')].map((t) => t.textContent?.trim() ?? ''),
    );
    expect(texts).toContain('Idea');
  });

  it('deletes a selected card with its edges from the toolbar', async () => {
    const idea = (await readCanvas()).nodes.find((n) => n.text === 'Idea')!;
    // Select it with the pointer, as a hand does.
    const at = await centerOf(cardSel(idea.id));
    await browser.action('pointer').move({ origin: 'viewport', ...at }).down({ button: 0 }).up({ button: 0 }).perform();
    await browser.waitUntil(
      () => browser.execute(() => !document.querySelector<HTMLButtonElement>('[data-testid="canvas-delete"]')!.disabled),
      { timeout: 5_000, timeoutMsg: 'the card was not selected' },
    );
    await click('[data-testid="canvas-delete"]');
    const saved = await waitForSaved((c) => !c.nodes.some((n) => n.id === idea.id), 'the card was not deleted');
    expect(saved.edges.map((e) => e.id).sort()).toEqual([EDGE, GROUP_EDGE].sort());
    expect(await boardCards()).not.toContain(idea.id);
    expect((await boardEdges()).sort()).toEqual([EDGE, GROUP_EDGE].sort());
  });

  it('adds a link card, refusing an address that is not one', async () => {
    await click('[data-testid="canvas-add-link"]');
    await tb('canvas-link-dialog').waitForDisplayed({ timeout: 5_000 });
    await typeInto('[data-testid="canvas-link-dialog-input"]', 'not an address');
    await click('[data-testid="canvas-link-dialog-save"]');
    await tb('canvas-link-dialog-error').waitForExist({ timeout: 5_000 });
    expect(await tb('canvas-link-dialog').isExisting()).toBe(true);
    await typeInto('[data-testid="canvas-link-dialog-input"]', 'example.org');
    await click('[data-testid="canvas-link-dialog-save"]');
    await tb('canvas-link-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    const saved = await waitForSaved((c) => c.nodes.some((n) => n.type === 'link'), 'the link card was not saved');
    const link = saved.nodes.find((n) => n.type === 'link')!;
    expect(link.url).toBe('https://example.org');
    await $(cardSel(link.id)).waitForExist({ timeout: 5_000 });
  });

  it('edits an edge label in its dialog', async () => {
    await openLabel(EDGE);
    await typeInto('[data-testid="canvas-label-dialog-input"]', 'schema:about');
    await click('[data-testid="canvas-label-dialog-save"]');
    await tb('canvas-label-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    await waitForSaved((c) => c.edges.find((e) => e.id === EDGE)?.label === 'schema:about', 'the label was not saved');
    const shown = await browser.execute(
      (e) => document.querySelector(`[data-testid="canvas-edge-label"][data-edge-id="${e}"]`)?.textContent?.trim(),
      EDGE,
    );
    expect(shown).toBe('schema:about');
  });

  it('shows a change an agent made', async () => {
    await editAsAgent([{ kind: 'updateNode', id: CARD.text, fields: { text: 'From an agent' } }]);
    await waitForShownText(CARD.text, 'From an agent', 'the outside change is not shown');
  });

  it('saves an edit made again after an outside change', async () => {
    await editText(CARD.text, 'Hello');
    await waitForSaved((c) => c.nodes.find((n) => n.id === CARD.text)?.text === 'Hello', 'the first edit was not saved');
    await editAsAgent([{ kind: 'updateNode', id: CARD.text, fields: { text: 'Hi' } }]);
    await waitForShownText(CARD.text, 'Hi', 'the outside change is not shown');
    // The same change as the first save, now against the agent's version.
    await editText(CARD.text, 'Hello');
    await waitForSaved((c) => c.nodes.find((n) => n.id === CARD.text)?.text === 'Hello', 'the edit made again was not saved');
  });

  it('reloads the board and says so when a save meets a newer canvas', async () => {
    // The dialog holds the board still, so the poll does not show the agent's change first.
    await click('[data-testid="canvas-add-text"]');
    await tb('canvas-text-dialog').waitForDisplayed({ timeout: 5_000 });
    await editAsAgent([{ kind: 'updateNode', id: CARD.text, fields: { text: 'Agent wins' } }]);
    await typeInto('[data-testid="canvas-text-dialog-input"]', 'Too late');
    await click('[data-testid="canvas-text-dialog-save"]');
    await tb('canvas-message').waitForExist({ timeout: 10_000 });
    await waitForShownText(CARD.text, 'Agent wins', 'the board was not read again');
    const saved = await readCanvas();
    expect(saved.nodes.some((n) => n.text === 'Too late')).toBe(false);
    expect(saved.nodes.find((n) => n.id === CARD.text)?.text).toBe('Agent wins');
    await browser.waitUntil(async () => !(await boardCards()).some((id) => !saved.nodes.some((n) => n.id === id)), {
      timeout: 5_000,
      timeoutMsg: 'the refused card is still on the board',
    });
  });

  it('moves a group with its cards', async () => {
    const before = await readCanvas();
    const at = (c: Canvas, id: string) => c.nodes.find((n) => n.id === id)!;
    const from = await centerOf(`${cardSel(CARD.group)} [data-testid="canvas-group-label"]`);
    await drag(from, { x: from.x + 80, y: from.y + 40 });
    const saved = await waitForSaved((c) => at(c, CARD.group).x > at(before, CARD.group).x + 20, 'the moved group was not saved');
    const dx = at(saved, CARD.group).x - at(before, CARD.group).x;
    const dy = at(saved, CARD.group).y - at(before, CARD.group).y;
    for (const id of [CARD.text, CARD.dashin]) {
      expect(Math.abs(at(saved, id).x - at(before, id).x - dx)).toBeLessThanOrEqual(1);
      expect(Math.abs(at(saved, id).y - at(before, id).y - dy)).toBeLessThanOrEqual(1);
    }
    // The card outside the group stays.
    expect(at(saved, CARD.missing)).toMatchObject({ x: at(before, CARD.missing).x, y: at(before, CARD.missing).y });
  });

  it('opens an object from its card', async () => {
    await click(`${cardSel(CARD.dashin)} [data-testid="canvas-file-title"]`);
    // The open object names the window.
    await browser.waitUntil(async () => (await browser.execute(() => document.title.split(' — ')[0])) === 'Dashin', {
      timeout: 10_000,
      timeoutMsg: 'Dashin did not open',
    });
    await tb('canvas-viewer').waitForExist({ reverse: true, timeout: 5_000 });
  });

  // Spec `navigation-history` (change `object-navigation-history`): a canvas
  // is a step of the back/forward history like a page.
  it('steps back to a page and forward to the canvas', async () => {
    await click(`.page-list .item.page[data-uuid="${ANN_UUID}"] .page-btn`);
    await browser.waitUntil(async () => (await windowTitle()) === 'Ann', { timeout: 10_000, timeoutMsg: 'Ann did not open' });
    await openCanvas();
    expect(await $('[data-testid="toolbar-back"]').isEnabled()).toBe(true);
    await click('[data-testid="toolbar-back"]');
    await browser.waitUntil(async () => (await windowTitle()) === 'Ann', { timeout: 10_000, timeoutMsg: 'Back did not open Ann' });
    await tb('canvas-viewer').waitForExist({ reverse: true, timeout: 5_000 });
    await click('[data-testid="toolbar-forward"]');
    await tb('canvas-viewer').waitForExist({ timeout: 10_000 });
    await browser.waitUntil(async () => (await shownTitle()) === 'Board', { timeout: 10_000, timeoutMsg: 'Forward did not open Board' });
  });

  it('zooms the board on Ctrl+wheel over a card, not the interface', async () => {
    const boardTouch = await browser.execute(() => getComputedStyle(document.querySelector('[data-testid="canvas-board"]')!).touchAction);
    expect(boardTouch).toBe('none');
    const before = await browser.execute(() => document.querySelector<HTMLElement>('.svelte-flow__viewport')!.style.transform);
    // WebDriver has no touchpad pinch, so send the wheel event a pinch yields.
    const prevented = await browser.execute((sel) => {
      const card = document.querySelector(sel)!;
      const r = card.getBoundingClientRect();
      const ev = new WheelEvent('wheel', {
        deltaY: -100,
        ctrlKey: true,
        clientX: r.left + r.width / 2,
        clientY: r.top + r.height / 2,
        bubbles: true,
        cancelable: true,
      });
      return !card.dispatchEvent(ev);
    }, cardSel(CARD.text));
    expect(prevented).toBe(true);
    await browser.waitUntil(
      async () => (await browser.execute(() => document.querySelector<HTMLElement>('.svelte-flow__viewport')!.style.transform)) !== before,
      { timeout: 5_000, timeoutMsg: 'Ctrl+wheel over a card did not zoom the board' },
    );
  });

  it('zooms the board on a touchpad pinch, not the interface', async () => {
    await pinchZoomsBoard();
  });

  it('makes a new canvas from the New menu, its title ready to type', async () => {
    await tb('toolbar-new').click();
    await $('.row-menu').waitForDisplayed({ timeout: 5_000 });
    await $('.row-menu .menu-item[data-action="new:canvas"]').click();
    await tb('viewer-title-input').waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(
      () =>
        browser.execute(() => {
          const el = document.activeElement as HTMLInputElement | null;
          return el?.dataset.testid === 'viewer-title-input' && el.value.slice(el.selectionStart ?? 0, el.selectionEnd ?? 0) === 'Untitled canvas';
        }),
      { timeout: 10_000, timeoutMsg: '"Untitled canvas" is not selected' },
    );
    await browser.execute(() => document.execCommand('insertText', false, 'Map'));
    await browser.keys('Enter');
    await browser.waitUntil(async () => (await shownTitle()) === 'Map', { timeout: 10_000, timeoutMsg: 'the title is not Map' });
    await tb('canvas-empty').waitForExist({ timeout: 10_000 });
    expect(await $$('[data-testid="canvas-card"]').length).toBe(0);
    await browser.waitUntil(
      () =>
        browser.execute(() =>
          [...document.querySelectorAll('.page-list .item.page')].some(
            (l) => l.getAttribute('data-object-type') === 'Canvas' && l.querySelector('.label')?.textContent?.trim() === 'Map',
          ),
        ),
      { timeout: 10_000, timeoutMsg: 'the canvas is not in the tree' },
    );
  });

  describe('on a phone', () => {
    before(async () => {
      // Open it at desktop size, where the tree shows its row.
      await openCanvas();
      await asPhone();
      await setMode('write');
    });
    after(async () => {
      await asDesktop();
    });

    it('zooms the board on a touchpad pinch', async () => {
      await pinchZoomsBoard();
    });

    it('keeps the toolbar on screen', async () => {
      await expectOnScreen('[data-testid="canvas-toolbar"]');
      for (const id of ['canvas-add-text', 'canvas-add-object', 'canvas-add-link', 'canvas-edit', 'canvas-delete', 'canvas-zoom-in', 'canvas-zoom-out', 'canvas-fit']) {
        await expectOnScreen(`[data-testid="${id}"]`);
      }
      // The board fills the rest of the screen.
      const fill = await browser.execute(() => {
        const r = document.querySelector('[data-testid="canvas-board"]')!.getBoundingClientRect();
        return { width: r.width, height: r.height, vw: document.documentElement.clientWidth, vh: document.documentElement.clientHeight };
      });
      expect(fill.width).toBeGreaterThan(fill.vw * 0.9);
      expect(fill.height).toBeGreaterThan(fill.vh * 0.5);
    });

    it('reaches the text dialog buttons, also when it is taller than the screen', async () => {
      await click('[data-testid="canvas-add-text"]');
      await tb('canvas-text-dialog').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="canvas-text-dialog-save"]');
      await expectOnScreen('[data-testid="canvas-text-dialog-cancel"]');
      const undo = await enlarge('[data-testid="canvas-text-dialog-body"]');
      try {
        await expectReachable('[data-testid="canvas-text-dialog-save"]');
        await expectReachable('[data-testid="canvas-text-dialog-cancel"]');
      } finally {
        await undo();
      }
      await click('[data-testid="canvas-text-dialog-cancel"]');
      await tb('canvas-text-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('adds a text card, the toolbar still on screen', async () => {
      const before = (await readCanvas()).nodes.length;
      await addText('Phone idea');
      const saved = await waitForSaved((c) => c.nodes.some((n) => n.text === 'Phone idea'), 'the card from the phone was not saved');
      expect(saved.nodes).toHaveLength(before + 1);
      const id = saved.nodes.find((n) => n.text === 'Phone idea')!.id;
      await $(cardSel(id)).waitForExist({ timeout: 5_000 });
      await expectOnScreen('[data-testid="canvas-toolbar"]');
      await expectOnScreen('[data-testid="canvas-add-text"]');
    });

    it('reaches the link dialog buttons, also when it is taller than the screen', async () => {
      await click('[data-testid="canvas-add-link"]');
      await tb('canvas-link-dialog').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="canvas-link-dialog-save"]');
      await expectOnScreen('[data-testid="canvas-link-dialog-cancel"]');
      const undo = await enlarge('[data-testid="canvas-link-dialog-body"]');
      try {
        await expectReachable('[data-testid="canvas-link-dialog-save"]');
        await expectReachable('[data-testid="canvas-link-dialog-cancel"]');
      } finally {
        await undo();
      }
      await click('[data-testid="canvas-link-dialog-cancel"]');
      await tb('canvas-link-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('reaches the edge label dialog buttons, also when it is taller than the screen', async () => {
      await openLabel(GROUP_EDGE);
      await expectOnScreen('[data-testid="canvas-label-dialog-save"]');
      await expectOnScreen('[data-testid="canvas-label-dialog-cancel"]');
      const undo = await enlarge('[data-testid="canvas-label-dialog-body"]');
      try {
        await expectReachable('[data-testid="canvas-label-dialog-save"]');
        await expectReachable('[data-testid="canvas-label-dialog-cancel"]');
      } finally {
        await undo();
      }
      await click('[data-testid="canvas-label-dialog-cancel"]');
      await tb('canvas-label-dialog').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('reaches the object picker buttons, also when it is taller than the screen', async () => {
      await click('[data-testid="canvas-add-object"]');
      await tb('canvas-object-picker').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="canvas-object-picker-cancel"]');
      const undo = await enlarge('[data-testid="canvas-object-picker-body"]');
      try {
        await expectReachable('[data-testid="canvas-object-picker-cancel"]');
      } finally {
        await undo();
      }
      await click('[data-testid="canvas-object-picker-cancel"]');
      await tb('canvas-object-picker').waitForExist({ reverse: true, timeout: 5_000 });
    });

    it('goes back from the canvas to the canvas opened before it', async () => {
      // The history so far ends with the new canvas "Map", then "Board". A
      // phone's toolbar has Back only.
      await expectOnScreen('[data-testid="toolbar-back"]');
      await click('[data-testid="toolbar-back"]');
      await browser.waitUntil(async () => (await shownTitle()) === 'Map', { timeout: 10_000, timeoutMsg: 'Back did not open Map' });
    });
  });
});
