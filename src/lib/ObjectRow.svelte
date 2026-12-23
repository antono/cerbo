<script lang="ts">
  /**
   * One object in a list of the vault history or the trash (change
   * `add-vault-history`): its type, its title — a link when `onOpen` is
   * given — a quiet note (what changed, when it was deleted) and, to the
   * right, its buttons. On a narrow screen the buttons wrap under the text.
   */
  import type { Snippet } from 'svelte';

  let {
    kind,
    title,
    note = '',
    path = false,
    onOpen,
    children,
    ...rest
  }: {
    kind: string;
    title: string;
    note?: string;
    /** The title is a file path: shown in a monospace face. */
    path?: boolean;
    onOpen?: () => void;
    children?: Snippet;
    [key: string]: unknown;
  } = $props();
</script>

<li class="object-row" {...rest}>
  <div class="main">
    <span class="kind">{kind}</span>
    {#if onOpen}
      <button class="title link" data-testid="object-row-open" onclick={onOpen}>{title || '(untitled)'}</button>
    {:else}
      <span class="title" class:path data-testid="object-row-title">{title || '(untitled)'}</span>
    {/if}
    {#if note}<span class="note">{note}</span>{/if}
  </div>
  {#if children}<div class="actions">{@render children()}</div>{/if}
</li>

<style>
  .object-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem 0.75rem;
    padding: 0.4rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.8125rem;
    list-style: none;
  }

  .object-row:last-child {
    border-bottom: none;
  }

  .main {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    min-width: 0;
    flex: 1 1 14rem;
  }

  .kind {
    flex-shrink: 0;
    min-width: 4.5rem;
    font-size: 0.7rem;
    color: var(--muted-foreground);
  }

  .title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }

  .title.path {
    font-family: ui-monospace, monospace;
    font-size: 0.75rem;
  }

  .title.link {
    padding: 0;
    background: none;
    border: none;
    font: inherit;
    text-align: left;
    color: var(--primary);
    cursor: pointer;
  }

  .title.link:hover,
  .title.link:focus-visible {
    text-decoration: underline;
    outline: none;
  }

  .note {
    flex-shrink: 0;
    font-size: 0.72rem;
    color: var(--muted-foreground);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
</style>
