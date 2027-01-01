<script lang="ts">
  /**
   * One step of an agent's work in its group's dense list: a line (icon, name,
   * preview, state) that opens to its details, or, as a `link`, opens
   * something elsewhere. All steps share it, so they look the same (changes
   * `thinking-in-tool-group`, `changes-in-tool-group`).
   */
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import { ChevronRight, type Brain } from 'lucide-svelte';

  let {
    part,
    Icon,
    label,
    preview = '',
    open = false,
    expandable = true,
    link = false,
    onToggle,
    state,
    children,
    ...rest
  }: {
    /** Prefix of the parts' test ids: `<part>-toggle`, `-name`, `-body`. */
    part: string;
    Icon: typeof Brain;
    label: string;
    preview?: string;
    /** Its group decides: one step open at a time. */
    open?: boolean;
    expandable?: boolean;
    /** A tap opens something outside the row, which has no details of its own. */
    link?: boolean;
    onToggle?: () => void;
    /** What the line ends with. */
    state?: Snippet;
    children?: Snippet;
  } & HTMLAttributes<HTMLDivElement> = $props();
</script>

<div class="step" {...rest} data-open={open}>
  <button
    class="head"
    data-testid="{part}-toggle"
    aria-expanded={expandable && !link ? open : undefined}
    disabled={!expandable && !link}
    onclick={() => onToggle?.()}
  >
    <span class="chevron" class:none={link} aria-hidden="true"><ChevronRight size={12} /></span>
    <span class="kind" aria-hidden="true"><Icon size={12} /></span>
    <span class="name" data-testid="{part}-name">{label}</span>
    {#if preview}<span class="args">{preview}</span>{/if}
    {#if state}<span class="end">{@render state()}</span>{/if}
  </button>

  {#if open && expandable && !link}
    <div class="body" data-testid="{part}-body">
      {@render children?.()}
    </div>
  {/if}
</div>

<style>
  /* One line in its group's dense list: no frame of its own. */
  .step {
    min-width: 0;
    background: var(--bg);
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    width: 100%;
    min-width: 0;
    padding: 0.2rem 0.5rem;
    border: 0;
    border-radius: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .head:disabled {
    cursor: default;
  }

  .head:not(:disabled):hover,
  .head:focus-visible {
    background: var(--accent-hover);
    outline: none;
  }

  .chevron,
  .kind {
    display: flex;
    flex-shrink: 0;
  }

  .chevron {
    transition: transform 0.12s ease;
  }

  .head:disabled .chevron,
  .chevron.none {
    visibility: hidden;
  }

  .step[data-open='true'] .chevron {
    transform: rotate(90deg);
  }

  .name {
    flex-shrink: 0;
    max-width: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    color: var(--fg);
  }

  .args {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.7rem;
  }

  .end {
    display: flex;
    flex-shrink: 0;
    margin-left: auto;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0 0.5rem 0.5rem;
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
