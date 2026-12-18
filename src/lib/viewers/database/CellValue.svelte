<script lang="ts">
  /**
   * A stored cell as the grid shows it (spec `database-editing`, "Multiple
   * values", "URL, email, date-time and duration cells"): chips for the values
   * of a multiple cell, a link for a page, a URL or an email, else the text.
   * A page that is not of the column's class is marked, and a missing row,
   * page or attachment is dimmed.
   */
  import type { CellView } from './types';

  let {
    view,
    onOpenPage,
    onOpenLink,
  }: {
    view: CellView;
    onOpenPage: (uuid: string) => void;
    onOpenLink: (href: string) => void;
  } = $props();
</script>

{#snippet one(v: CellView)}
  {#if v.page}
    {@const target = v.page}
    <button
      class="link"
      class:not-of-class={v.notOfClass}
      title={v.notOfClass ? 'not of the column’s class' : undefined}
      onclick={(e) => {
        e.stopPropagation();
        onOpenPage(target);
      }}>{v.text}</button
    >
  {:else if v.href}
    {@const href = v.href}
    <a
      class="link"
      {href}
      onclick={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onOpenLink(href);
      }}>{v.text}</a
    >
  {:else}
    {v.text}
  {/if}
{/snippet}

{#if view.items}
  <ul class="chips" data-testid="cell-chips">
    {#each view.items as item, i (i)}
      <li class="chip" class:missing={item.missing} class:invalid={item.invalid}>{@render one(item)}</li>
    {/each}
  </ul>
{:else}
  {@render one(view)}
{/if}

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    padding: 0.05rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--sidebar-bg);
    font-size: 0.8rem;
    white-space: nowrap;
  }
  .chip.missing {
    color: var(--muted-foreground);
    font-style: italic;
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--primary);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .link.not-of-class {
    text-decoration: underline wavy #f59e0b;
  }
</style>
