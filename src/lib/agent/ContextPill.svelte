<script lang="ts">
  /**
   * How full the session's context window is (change `agent-context-pill`):
   * a small pill that opens to what takes how many tokens.
   */
  import * as Popover from '#lib/components/ui/popover/index.js';
  import type { UsageReport } from './types';
  import { partRows, pillView, summaryRows } from './usage';

  let { usage }: { usage: UsageReport } = $props();

  let pill = $derived(pillView(usage));
  let rows = $derived(summaryRows(usage));
  let parts = $derived(partRows(usage));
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
  <Popover.Content class="w-[min(18rem,calc(100vw-16px))] p-3 text-xs" align="end">
    <div class="summary" data-testid="context-summary">
      <p class="heading">Context window</p>
      <dl>
        {#each rows as row (row.label)}
          <dt>{row.label}</dt>
          <dd>{row.value}</dd>
        {/each}
      </dl>
      {#if parts.length}
        <p class="heading">What fills it{usage.estimated ? ' (estimated)' : ''}</p>
        <ul>
          {#each parts as part (part.label)}
            <li data-testid="context-part" data-label={part.label}>
              <span class="label">{part.label}</span>
              <span class="tokens">{part.tokens}</span>
              <span class="bar" aria-hidden="true"><span style:width="{part.share}%"></span></span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="note" data-testid="context-no-parts">This agent tells only the total, not what fills it.</p>
      {/if}
    </div>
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
  }

  :global(.pill[data-level='filling']) {
    border-color: #d97706;
    color: #b45309;
  }

  :global(.pill[data-level='full']) {
    border-color: #dc2626;
    color: #dc2626;
  }

  .meter {
    position: relative;
    width: 1.6rem;
    height: 0.3rem;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in srgb, currentColor 20%, transparent);
  }

  .meter span,
  .bar span {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: inherit;
    background: currentColor;
  }

  .heading {
    margin: 0 0 0.35rem;
    font-weight: 600;
  }

  .heading:not(:first-child) {
    margin-top: 0.7rem;
  }

  dl {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.2rem 0.75rem;
    margin: 0;
  }

  dd {
    margin: 0;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  ul {
    display: grid;
    gap: 0.35rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.15rem 0.75rem;
  }

  .tokens {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .bar {
    position: relative;
    grid-column: 1 / -1;
    height: 0.25rem;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in srgb, currentColor 12%, transparent);
  }

  .note {
    margin: 0.6rem 0 0;
    opacity: 0.75;
  }
</style>
