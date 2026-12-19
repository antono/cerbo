<script lang="ts">
  import type { EditorView } from '@codemirror/view';
  import type { VaultObject } from './stores.svelte';
  import {
    buildLinkIndex,
    clampSelection,
    createFenceMemo,
    insertionFor,
    moveSelection,
    searchLinkIndex,
    type LinkCandidate,
    type LinkIndex,
  } from './link-picker';
  import {
    detectPicker,
    docSource,
    searchEmoji,
    searchPrefixes,
    type EmojiCandidate,
    type PickerBridge,
    type PickerKey,
    type PickerTrigger,
    type PrefixCandidate,
  } from './editor-pickers';

  /**
   * EditorPickers: the link, emoji and mention pickers of the Write mode
   * (design D8). A CodeMirror extension (`createPickerBridge`) detects the
   * trigger on the text before the caret and calls into this component, which
   * shows the dropdown at `coordsAtPos` and inserts with one `dispatch`, so one
   * undo step. Focus stays in the editor: the search field only mirrors the
   * query, so typing, Backspace and IME work as usual and dismissing leaves the
   * typed text alone.
   */

  let {
    bridge,
    getVaultObjects,
    getPagePaths = () => [],
    getPrefixes = () => ({}),
  }: {
    bridge: PickerBridge;
    getVaultObjects: () => VaultObject[];
    /** Pages with their virtual path; the object list does not carry it. */
    getPagePaths?: () => { uuid: string; virtualPath: string | null }[];
    /** The vault's `prefix -> namespace` map, for mentions. */
    getPrefixes?: () => Record<string, string>;
  } = $props();

  // ── State ────────────────────────────────────────────────────────────────────

  let open = $state(false);
  let query = $state('');
  let selected = $state(0);
  let triggerStart = $state(-1);
  let triggerKind = $state<PickerTrigger['kind']>('link');
  /** Start of the trigger closed with Escape; it stays closed while typing on. */
  let dismissedStart = -1;
  /** Fenced-code answer for the caret's line; dropped whenever focus leaves. */
  const fenceMemo = createFenceMemo();
  // Not $state: a proxied view breaks CodeMirror's identity checks.
  let view: EditorView | undefined;

  // Dropdown position: the caret's rectangle in the window, placed by `left`/`top`.
  let anchor = $state<{ left: number; top: number; bottom: number } | null>(null);
  let boxWidth = $state(0);
  let boxHeight = $state(0);
  let windowWidth = $state(0);
  let windowHeight = $state(0);
  let positionFrame = 0;

  let listEl = $state<HTMLDivElement | null>(null);

  const isLinkKind = $derived(triggerKind === 'link' || triggerKind === 'wikilink' || triggerKind === 'cerbo-link');

  // ── Search index ─────────────────────────────────────────────────────────────

  // Built eagerly in idle time after the object or page list changes, so no
  // keystroke pays for it (~75 ms at 13 700 objects). Opening the picker before
  // the idle build ran builds it at once (`ensureIndex`).
  let index = $state.raw<LinkIndex>(buildLinkIndex([]));
  let pendingBuild: (() => LinkIndex) | null = null;

  const idle: (cb: () => void) => number =
    typeof requestIdleCallback === 'function'
      ? (cb) => requestIdleCallback(cb, { timeout: 1000 })
      : (cb) => window.setTimeout(cb, 50);
  const cancelIdle: (handle: number) => void =
    typeof cancelIdleCallback === 'function' ? cancelIdleCallback : window.clearTimeout;

  function ensureIndex() {
    if (!pendingBuild) return;
    const build = pendingBuild;
    pendingBuild = null;
    index = build();
  }

  $effect(() => {
    const objects = getVaultObjects();
    const paths = new Map(getPagePaths().map((p) => [p.uuid, p.virtualPath]));
    pendingBuild = () => buildLinkIndex(objects, (uuid) => paths.get(uuid));
    const handle = idle(ensureIndex);
    return () => cancelIdle(handle);
  });

  // The emoji names come with markdown-it-emoji; loaded on the first `:`.
  let emojiDefs = $state.raw<Record<string, string> | null>(null);
  function loadEmoji() {
    if (emojiDefs) return;
    void import('markdown-it-emoji/lib/data/full.mjs').then((m) => {
      emojiDefs = m.default;
    });
  }

  const linkResults = $derived<LinkCandidate[]>(open && isLinkKind ? searchLinkIndex(index, query) : []);
  const emojiResults = $derived<EmojiCandidate[]>(
    open && triggerKind === 'emoji' && emojiDefs ? searchEmoji(emojiDefs, query) : []
  );
  const prefixResults = $derived<PrefixCandidate[]>(
    open && triggerKind === 'mention' ? searchPrefixes(getPrefixes(), query) : []
  );
  const count = $derived(
    isLinkKind ? linkResults.length : triggerKind === 'emoji' ? emojiResults.length : prefixResults.length
  );
  // The link picker shows an empty state; the others show nothing without a match.
  const visible = $derived(open && (isLinkKind || count > 0));

  // A rebuilt index can shrink the list under the selection.
  $effect(() => {
    const clamped = clampSelection(selected, count);
    if (clamped !== selected) selected = clamped;
  });

  // ── Position ─────────────────────────────────────────────────────────────────

  /** Next frame: one `coordsAtPos` per opened trigger, never on the keystroke path. */
  function schedulePosition() {
    if (positionFrame) return;
    positionFrame = requestAnimationFrame(() => {
      positionFrame = 0;
      if (!open || !view) return;
      const rect = view.coordsAtPos(triggerStart);
      if (rect) anchor = { left: rect.left, top: rect.top, bottom: rect.bottom };
    });
  }

  const MARGIN = 8;
  const placed = $derived.by(() => {
    if (!anchor) return { left: 0, top: 0 };
    const left = Math.max(MARGIN, Math.min(anchor.left, windowWidth - boxWidth - MARGIN));
    // Below the caret; above it when the box would run off the window.
    const fitsBelow = anchor.bottom + boxHeight + MARGIN <= windowHeight;
    const top = fitsBelow || anchor.top - boxHeight < MARGIN ? anchor.bottom : anchor.top - boxHeight;
    return { left, top };
  });

  // ── Insertion ────────────────────────────────────────────────────────────────

  function insert(text: string) {
    const v = view;
    if (!v) return;
    const from = triggerStart;
    const to = v.state.selection.main.head;
    close();
    // One transaction, so one undo step; `input.complete` is not typing, so the
    // picker does not reopen on the inserted text.
    v.dispatch({
      changes: { from, to, insert: text },
      selection: { anchor: from + text.length },
      userEvent: 'input.complete',
    });
    v.focus();
  }

  function accept(i: number) {
    if (triggerKind === 'emoji') {
      const hit = emojiResults[i];
      if (hit) insert(`:${hit.name}:`);
    } else if (triggerKind === 'mention') {
      const hit = prefixResults[i];
      if (hit) insert(`${hit.prefix}:`);
    } else {
      const hit = linkResults[i];
      if (hit && (triggerKind === 'link' || triggerKind === 'wikilink' || triggerKind === 'cerbo-link')) {
        insert(insertionFor(triggerKind, hit));
      }
    }
  }

  function close() {
    open = false;
    query = '';
    selected = 0;
    triggerStart = -1;
    triggerKind = 'link';
    if (positionFrame) {
      cancelAnimationFrame(positionFrame);
      positionFrame = 0;
    }
  }

  /** Re-read the trigger at the caret; opens the picker only when `mayOpen`. */
  function sync(v: EditorView, mayOpen: boolean) {
    view = v;
    const sel = v.state.selection.main;
    const trigger = sel.empty ? detectPicker(docSource(v.state.doc), sel.head, fenceMemo) : null;

    if (!trigger) {
      dismissedStart = -1;
      if (open) close();
      return;
    }
    if (trigger.start === dismissedStart) return;
    dismissedStart = -1;

    const isNew = !open || trigger.start !== triggerStart || trigger.kind !== triggerKind;
    if (isNew && !(mayOpen || open)) return;
    if (isNew && open && !mayOpen) {
      // The caret moved into another trigger: close rather than jump.
      close();
      return;
    }
    triggerKind = trigger.kind;
    triggerStart = trigger.start;
    query = trigger.query;
    selected = 0;
    if (isNew) {
      if (trigger.kind === 'emoji') loadEmoji();
      else ensureIndex();
      open = true;
      schedulePosition();
    }
  }

  function key(_v: EditorView, k: PickerKey): boolean {
    if (!visible) return false;
    if (k === 'down' || k === 'up') {
      if (count > 0) selected = moveSelection(selected, k === 'down' ? 1 : -1, count);
      return true;
    }
    if (k === 'accept') {
      if (count === 0) return false;
      accept(clampSelection(selected, count));
      return true;
    }
    dismissedStart = triggerStart;
    close();
    return true;
  }

  function blur() {
    // The text may change while focus is away (page switch).
    fenceMemo.last = null;
    // Small timeout to allow a click on the suggestions.
    setTimeout(() => {
      if (open) close();
    }, 150);
  }

  $effect(() => {
    bridge.host = { sync, key, blur, forgetFence: () => (fenceMemo.last = null) };
    return () => {
      bridge.host = null;
      if (positionFrame) cancelAnimationFrame(positionFrame);
    };
  });

  // Tells the editor's window-level Escape handler (switch to preview) that
  // Escape belongs to the picker.
  $effect(() => {
    const shown = visible;
    const dom = view?.contentDOM;
    if (!dom) return;
    if (shown) dom.dataset.linkPicker = 'open';
    else delete dom.dataset.linkPicker;
  });

  $effect(() => {
    if (!visible || !listEl) return;
    listEl.querySelector<HTMLElement>(`[data-index="${selected}"]`)?.scrollIntoView({ block: 'nearest' });
  });
</script>

<svelte:window bind:innerWidth={windowWidth} bind:innerHeight={windowHeight} />

{#if visible}
  <!-- Mouse down must not take focus from the editor. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="wikilink-autocomplete"
    data-testid={triggerKind === 'emoji'
      ? 'page-emoji-picker'
      : triggerKind === 'mention'
        ? 'page-mention-picker'
        : 'page-link-picker'}
    style:left="{placed.left}px"
    style:top="{placed.top}px"
    style:visibility={anchor ? 'visible' : 'hidden'}
    bind:clientWidth={boxWidth}
    bind:clientHeight={boxHeight}
    onmousedown={(e) => e.preventDefault()}
  >
    {#if isLinkKind}
      <input
        class="link-picker-query"
        type="text"
        readonly
        tabindex="-1"
        value={query}
        placeholder="Search objects"
        aria-label="Link search"
      />
    {/if}
    <div class="link-picker-list" role="listbox" aria-label="Suggestions" bind:this={listEl}>
      {#if isLinkKind}
        {#each linkResults as obj, i (obj.uuid)}
          <button
            class="wikilink-autocomplete-item"
            class:selected={i === selected}
            role="option"
            tabindex="-1"
            data-index={i}
            aria-selected={i === selected}
            onmousedown={(e) => { e.preventDefault(); accept(i); }}
            title={obj.virtualPath ? `${obj.virtualPath}/${obj.title}` : obj.uuid}
          >
            <span class="object-type">[{obj.objectType}]</span>
            <span class="object-title">{obj.title}</span>
            {#if obj.virtualPath}
              <span class="object-path">{obj.virtualPath}</span>
            {/if}
          </button>
        {:else}
          <div class="link-picker-empty">No objects found</div>
        {/each}
      {:else if triggerKind === 'emoji'}
        {#each emojiResults as hit, i (hit.name)}
          <button
            class="wikilink-autocomplete-item"
            class:selected={i === selected}
            role="option"
            tabindex="-1"
            data-index={i}
            aria-selected={i === selected}
            onmousedown={(e) => { e.preventDefault(); accept(i); }}
          >
            <span class="object-type emoji-glyph">{hit.emoji}</span>
            <span class="object-title">:{hit.name}:</span>
          </button>
        {/each}
      {:else}
        {#each prefixResults as hit, i (hit.prefix)}
          <button
            class="wikilink-autocomplete-item"
            class:selected={i === selected}
            role="option"
            tabindex="-1"
            data-index={i}
            aria-selected={i === selected}
            onmousedown={(e) => { e.preventDefault(); accept(i); }}
            title={hit.namespace}
          >
            <span class="object-title">{hit.prefix}:</span>
            <span class="object-path">{hit.namespace}</span>
          </button>
        {/each}
      {/if}
    </div>
  </div>
{/if}

<style>
  .wikilink-autocomplete {
    position: fixed;
    z-index: 1000;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.2);
    min-width: 240px;
    max-width: min(420px, calc(100vw - 16px));
    font-size: 0.875rem;
  }

  .link-picker-query {
    margin: 0.375rem;
    padding: 0.25rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    pointer-events: none;
  }

  .link-picker-list {
    max-height: 240px;
    overflow-y: auto;
  }

  .link-picker-empty {
    padding: 0.375rem 0.75rem;
    opacity: 0.7;
  }

  .wikilink-autocomplete-item {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    width: 100%;
    text-align: left;
    padding: 0.375rem 0.75rem;
    border: none;
    background: none;
    cursor: pointer;
    color: var(--fg);
    min-width: 0;
  }

  .wikilink-autocomplete-item:hover,
  .wikilink-autocomplete-item.selected {
    background: var(--accent);
    color: var(--fg);
  }

  .object-type {
    flex-shrink: 0;
    font-size: 0.75rem;
    opacity: 0.7;
    font-weight: 500;
  }

  .emoji-glyph {
    font-size: 1rem;
    opacity: 1;
  }

  .object-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .object-path {
    margin-left: auto;
    flex-shrink: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.75rem;
    opacity: 0.6;
  }
</style>
