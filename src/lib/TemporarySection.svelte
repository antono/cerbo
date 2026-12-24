<script lang="ts">
  /**
   * The "Temporary" section above the sidebar tree (spec `temporary-objects`):
   * one row per temporary object of the open vault. A row opens its object;
   * its menu (the ⋯ button or a right click) offers Open, Save to Vault and
   * Discard. Props only, so the catalog shows it too; nothing is drawn
   * without objects.
   */
  import { Hourglass, MoreHorizontal, Save, Trash2, ExternalLink } from 'lucide-svelte';
  import RowMenu, { type RowMenuItem } from './RowMenu.svelte';
  import { rowIcon } from './object-icons';
  import { TEMPORARY_TEXT, type TemporaryObject } from './temporary';

  let {
    objects,
    activeUuid = null,
    onOpen,
    onSave,
    onDiscard,
  }: {
    objects: readonly TemporaryObject[];
    activeUuid?: string | null;
    onOpen: (uuid: string) => void;
    onSave: (uuid: string) => void;
    onDiscard: (uuid: string) => void;
  } = $props();

  let menu = $state<{ x: number; y: number; items: RowMenuItem[] } | null>(null);

  function itemsFor(object: TemporaryObject): RowMenuItem[] {
    return [
      { id: 'temporary.open', label: 'Open', icon: ExternalLink, onSelect: () => onOpen(object.uuid) },
      { id: 'temporary.save', label: TEMPORARY_TEXT.save, icon: Save, onSelect: () => onSave(object.uuid) },
      { id: 'temporary.discard', label: TEMPORARY_TEXT.discard, icon: Trash2, danger: true, onSelect: () => onDiscard(object.uuid) },
    ];
  }

  function openMenuAt(e: MouseEvent, object: TemporaryObject) {
    e.preventDefault();
    e.stopPropagation();
    menu = { x: e.clientX, y: e.clientY, items: itemsFor(object) };
  }

  function openMenuUnder(e: MouseEvent, object: TemporaryObject) {
    e.stopPropagation();
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: rect.left, y: rect.bottom + 2, items: itemsFor(object) };
  }
</script>

{#if objects.length > 0}
  <section class="temporary-section" aria-label={TEMPORARY_TEXT.section} data-testid="temporary-section">
    <h3 class="heading"><Hourglass size={12} /> {TEMPORARY_TEXT.section}</h3>
    <ul class="rows">
      {#each objects as object (object.uuid)}
        {@const Icon = rowIcon(object)}
        <li class="row" class:active={object.uuid === activeUuid} data-uuid={object.uuid} oncontextmenu={(e) => openMenuAt(e, object)}>
          <button type="button" class="open" data-testid="temporary-row" title={object.title} onclick={() => onOpen(object.uuid)}>
            <Icon size={14} class="opacity-70" />
            <span class="label">{object.title}</span>
          </button>
          <button
            type="button"
            class="more"
            data-testid="temporary-row-menu"
            aria-label="Actions for {object.title}"
            aria-haspopup="menu"
            onclick={(e) => openMenuUnder(e, object)}
          >
            <MoreHorizontal size={14} />
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if menu}
  <RowMenu x={menu.x} y={menu.y} items={menu.items} onClose={() => (menu = null)} label="Temporary object" />
{/if}

<style>
  .temporary-section {
    flex-shrink: 0;
    /* Many reports do not push the tree out of the sidebar. */
    max-height: 40%;
    overflow-y: auto;
    padding: 0.25rem;
    border-bottom: 1px solid var(--temporary-border);
    background: var(--temporary-bg);
    font-size: 0.875rem;
  }
  .heading {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    margin: 0;
    padding: 0.25rem 0.5rem;
    font-size: 0.7rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--temporary-fg);
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    display: flex;
    align-items: center;
    border-radius: 0.375rem;
  }
  .row.active {
    background: var(--accent);
  }
  .row:hover {
    background: var(--accent-hover);
  }
  .open {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    flex: 1;
    min-width: 0;
    padding: 0.25rem 0.5rem;
    border: none;
    background: transparent;
    color: var(--fg);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .more {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 1.5rem;
    height: 1.5rem;
    margin-right: 0.25rem;
    border: none;
    border-radius: 0.25rem;
    background: transparent;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .more:hover,
  .more:focus-visible {
    background: var(--accent);
    color: var(--fg);
    outline: none;
  }
  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .open {
      padding-top: 0.75rem;
      padding-bottom: 0.75rem;
    }
    .more {
      width: 2.75rem;
      height: 2.75rem;
    }
  }
</style>
