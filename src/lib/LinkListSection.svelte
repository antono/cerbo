<script lang="ts">
  /**
   * One titled list of pages in the Links sub-panel (Backlinks, Outgoing
   * links): a loading line, a message, an empty line or the list. A click opens
   * the page by UUID; a non-page entry (a view, an agent memory, …) shows its
   * type's icon, and a view's click shows it in the sidebar, leaving the page open.
   */
  import { ListTree } from 'lucide-svelte';
  import type { BacklinksStatus } from './backlinks';
  import { rowIcon } from './object-icons';
  import { openPage, setActiveView, type BacklinkEntry } from './stores.svelte';

  function follow(link: BacklinkEntry): void {
    if (link.objectType === 'View') void setActiveView(link.uuid);
    else void openPage(link.uuid);
  }

  let {
    id,
    title,
    entries,
    status,
    message,
    loadingText,
    emptyText,
  }: {
    id: string;
    title: string;
    entries: BacklinkEntry[];
    status: BacklinksStatus;
    message: string;
    loadingText: string;
    emptyText: string;
  } = $props();
</script>

<section class="link-section" aria-labelledby="{id}-title" data-testid="{id}-section">
  <h3 id="{id}-title" class="section-title">{title}</h3>
  {#if status === 'loading'}
    <p class="empty" aria-busy="true">{loadingText}</p>
  {:else if status !== 'ready'}
    <p class="notice" role="status">{message}</p>
  {:else if entries.length === 0}
    <p class="empty">{emptyText}</p>
  {:else}
    <ul class="link-list">
      {#each entries as link (link.uuid)}
        <li>
          {#if link.objectType === 'View'}
            <button
              class="link-item view"
              onclick={() => follow(link)}
              title="View: {link.title}"
              aria-label="View {link.title}"
              data-testid="backlink-view"
              data-view={link.uuid}
            >
              <ListTree size={14} aria-hidden="true" /><span class="label">{link.title}</span>
            </button>
          {:else if link.objectType !== 'Note'}
            {@const Icon = rowIcon({ uuid: link.uuid, title: link.title, objectType: link.objectType })}
            <button class="link-item typed" onclick={() => follow(link)} title={link.title}>
              <Icon size={14} aria-hidden="true" /><span class="label">{link.title}</span>
            </button>
          {:else}
            <button class="link-item" onclick={() => follow(link)} title={link.title}>
              {link.title}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .link-section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .section-title {
    margin: 0;
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted-foreground);
  }

  .empty {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.8125rem;
    font-style: italic;
  }

  .notice {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.8125rem;
  }

  .link-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .link-item {
    background: none;
    border: none;
    padding: 0.4rem 0.6rem;
    border-radius: var(--radius);
    cursor: pointer;
    text-align: left;
    width: 100%;
    color: var(--fg);
    font-size: 0.8125rem;
    transition: background 0.15s, color 0.15s;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link-item.view,
  .link-item.typed {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .link-item.view :global(svg),
  .link-item.typed :global(svg) {
    flex: none;
    color: var(--muted-foreground);
  }

  .link-item.view .label,
  .link-item.typed .label {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .link-item:hover,
  .link-item:focus-visible {
    background: var(--accent-hover);
    color: var(--primary);
    outline: none;
  }
</style>
