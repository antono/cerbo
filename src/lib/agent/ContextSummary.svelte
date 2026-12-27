<script lang="ts">
  /**
   * What the context pill opens to (change `agent-context-pill`): the window's
   * gauge and proportional map, what the session spent, and the ledger of what
   * fills the window. Pure of the popover, so the catalog shows it too.
   */
  import type { UsageReport } from './types';
  import { barSegments, partRows, pillView, summaryRows, tokens } from './usage';

  let { usage }: { usage: UsageReport } = $props();

  let pill = $derived(pillView(usage));
  let rows = $derived(summaryRows(usage));
  let parts = $derived(partRows(usage));
  let segments = $derived(barSegments(usage));
  let usedText = $derived(tokens(usage.used));
  let sizeText = $derived(usage.size ? tokens(usage.size) : null);

  function segColor(tone: string): string {
    if (tone === 'free') return 'transparent';
    if (tone === 'used') return 'var(--primary)';
    return `var(--ctx-${tone})`;
  }
</script>

<div class="summary" data-testid="context-summary">
  <header class="head">
    <div class="head-copy">
      <p class="eyebrow">Context window</p>
      <p class="used">
        <span class="used-num" data-testid="context-used">{usedText}</span>{' '}
        {#if sizeText}
          <span class="used-of">of {sizeText} tokens</span>
        {:else}
          <span class="used-of">tokens in use</span>
        {/if}
      </p>
    </div>
    {#if pill.percent !== null}
      <div class="gauge" data-level={pill.level} data-testid="context-gauge" title={pill.title}>
        <svg viewBox="0 0 44 44" aria-hidden="true">
          <circle class="gauge-track" cx="22" cy="22" r="18" />
          <circle
            class="gauge-fill"
            cx="22"
            cy="22"
            r="18"
            pathLength="100"
            stroke-dasharray={`${pill.percent} 100`}
          />
        </svg>
        <span class="gauge-num">{pill.percent}%</span>
      </div>
    {/if}
  </header>

  {#if segments.length}
    <div class="map" role="img" aria-label={pill.title} data-testid="context-map">
      {#each segments as segment (segment.key)}
        <span
          class="seg"
          class:seg-free={segment.tone === 'free'}
          style:flex-grow={Math.max(segment.share, 0)}
          style:background={segColor(segment.tone)}
          title={`${segment.label}: ${segment.tokens} tokens`}
        ></span>
      {/each}
    </div>
  {/if}

  {#if rows.length}
    <dl class="stats" class:single={rows.length === 1}>
      {#each rows as row (row.label)}
        <div class="stat">
          <dt>{row.label}</dt>
          <dd>{row.value}</dd>
        </div>
      {/each}
    </dl>
  {/if}

  <section class="parts">
    <div class="parts-head">
      <p class="heading">What fills it</p>
      {#if usage.estimated}
        <span class="estimated" data-testid="context-estimated">estimated</span>
      {/if}
    </div>
    {#if parts.length}
      <ul class="ledger">
        {#each parts as part (part.label)}
          <li data-testid="context-part" data-label={part.label}>
            <span class="dot" style:background={`var(--ctx-${part.tone})`} aria-hidden="true"></span>
            <span class="label">{part.label}</span>
            <span class="mini" aria-hidden="true">
              <span style:width={`${part.share}%`} style:background={`var(--ctx-${part.tone})`}></span>
            </span>
            <span class="tokens">{part.tokens}</span>
            <span class="share">{part.share}%</span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="note" data-testid="context-no-parts">This agent tells only the total, not what fills it.</p>
    {/if}
  </section>
</div>

<style>
  .summary {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    max-height: min(70vh, 26rem);
    overflow-y: auto;
    padding: 0.95rem 1rem 1rem;
    color: var(--fg);
    font-size: 0.75rem;
    line-height: 1.35;
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.75rem;
  }

  .eyebrow,
  .heading {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.66rem;
    font-weight: 600;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }

  .used {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.3rem;
    margin: 0.2rem 0 0;
    font-variant-numeric: tabular-nums;
  }

  .used-num {
    font-size: 1.35rem;
    font-weight: 650;
    line-height: 1.1;
    letter-spacing: -0.02em;
  }

  .used-of {
    color: var(--muted-foreground);
    font-size: 0.75rem;
  }

  .gauge {
    --gauge-color: var(--primary);
    position: relative;
    display: grid;
    flex: 0 0 auto;
    width: 2.75rem;
    height: 2.75rem;
    place-items: center;
    color: var(--gauge-color);
  }

  .gauge[data-level='filling'] {
    --gauge-color: var(--ctx-filling-ink);
  }

  .gauge[data-level='full'] {
    --gauge-color: var(--danger);
  }

  .gauge svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
  }

  .gauge-track {
    fill: none;
    stroke: color-mix(in oklab, currentColor 16%, transparent);
    stroke-width: 3.5;
  }

  .gauge-fill {
    fill: none;
    stroke: currentColor;
    stroke-width: 3.5;
    stroke-linecap: round;
    transition: stroke-dasharray 300ms ease;
  }

  .gauge-num {
    font-size: 0.7rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .map {
    display: flex;
    gap: 2px;
    height: 0.75rem;
    padding: 2px;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in oklab, var(--fg) 7%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--fg) 5%, transparent);
  }

  .seg {
    position: relative;
    flex-basis: 0;
    min-width: 2px;
    overflow: hidden;
    border-radius: 999px;
    transition: flex-grow 350ms ease;
  }

  .seg:not(.seg-free)::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, rgb(255 255 255 / 0.28), rgb(255 255 255 / 0) 65%);
    pointer-events: none;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(0, 1fr));
    gap: 0.45rem;
    margin: 0;
  }

  .stat {
    padding: 0.45rem 0.55rem;
    border: 1px solid color-mix(in oklab, var(--fg) 6%, transparent);
    border-radius: calc(var(--radius) + 2px);
    background: color-mix(in oklab, var(--fg) 4%, transparent);
  }

  .stat dt {
    overflow: hidden;
    color: var(--muted-foreground);
    font-size: 0.66rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .stat dd {
    margin: 0.1rem 0 0;
    font-size: 0.82rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .parts {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .parts-head {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .estimated {
    padding: 0.05rem 0.35rem;
    border: 1px dashed color-mix(in oklab, var(--ctx-filling-ink) 55%, transparent);
    border-radius: 999px;
    color: var(--ctx-filling-ink);
    font-size: 0.62rem;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .ledger {
    display: flex;
    flex-direction: column;
    gap: 0.05rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ledger li {
    display: grid;
    grid-template-columns: 0.45rem minmax(0, 1fr) 2.6rem auto 2.2rem;
    align-items: center;
    gap: 0.45rem;
    margin: 0 -0.35rem;
    padding: 0.28rem 0.35rem;
    border-radius: calc(var(--radius) + 1px);
    transition: background-color 120ms;
  }

  .ledger li:hover {
    background: color-mix(in oklab, var(--fg) 5%, transparent);
  }

  .dot {
    width: 0.45rem;
    height: 0.45rem;
    border-radius: 50%;
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mini {
    position: relative;
    height: 0.2rem;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in oklab, var(--fg) 9%, transparent);
  }

  .mini span {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: inherit;
  }

  .tokens {
    text-align: right;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .share {
    text-align: right;
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .note {
    margin: 0;
    padding: 0.55rem 0.65rem;
    border: 1px dashed color-mix(in oklab, var(--fg) 14%, transparent);
    border-radius: calc(var(--radius) + 2px);
    color: var(--muted-foreground);
    line-height: 1.4;
  }

  @media (prefers-reduced-motion: reduce) {
    .gauge-fill,
    .seg,
    .ledger li {
      transition: none;
    }
  }
</style>
