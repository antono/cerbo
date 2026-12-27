<script lang="ts">
  /**
   * How full the session's context window is (change `agent-context-pill`):
   * a small pill that opens to what takes how many tokens.
   */
  import * as Popover from '#lib/components/ui/popover/index.js';
  import type { UsageReport } from './types';
  import { pillView } from './usage';
  import ContextSummary from './ContextSummary.svelte';

  let { usage }: { usage: UsageReport } = $props();

  let pill = $derived(pillView(usage));
</script>

<Popover.Root>
  <Popover.Trigger
    class="pill"
    data-testid="context-pill"
    data-level={pill.level}
    aria-label={pill.title}
    title={pill.title}
  >
    {#if pill.percent !== null}
      <span class="meter" aria-hidden="true"><span style:width="{pill.percent}%"></span></span>
    {/if}
    <span data-testid="context-pill-text">{pill.text}</span>
  </Popover.Trigger>
  <Popover.Content
    class="w-[min(20rem,calc(100vw-16px))] gap-0 overflow-hidden rounded-xl p-0 shadow-lg"
    align="end"
  >
    <ContextSummary {usage} />
  </Popover.Content>
</Popover.Root>

<style>
  :global(.pill) {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 0.3rem;
    height: 2rem;
    padding: 0 0.55rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg);
    color: var(--muted, inherit);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition: background-color 120ms, border-color 120ms, color 120ms;
  }

  :global(.pill:hover),
  :global(.pill[data-state='open']) {
    border-color: color-mix(in oklab, currentColor 45%, var(--border));
    background: var(--accent);
  }

  :global(.pill[data-level='filling']) {
    border-color: var(--ctx-filling);
    color: var(--ctx-filling-ink);
  }

  :global(.pill[data-level='full']) {
    border-color: var(--danger);
    color: var(--danger);
  }

  .meter {
    position: relative;
    width: 1.6rem;
    height: 0.3rem;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in srgb, currentColor 20%, transparent);
  }

  .meter span {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: inherit;
    background: currentColor;
    transition: width 300ms ease;
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.pill),
    .meter span {
      transition: none;
    }
  }
</style>
