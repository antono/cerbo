<script lang="ts">
  /**
   * A brain with signals running along its lines (change `group-tool-calls`,
   * D3): lucide's Brain drawn faint, and again on top as short dashes that
   * move along every path. `pathLength` gives every path the same dash.
   * Without motion when the person prefers reduced motion: the brain pulses.
   */
  let { size = 14, label = 'Working' }: { size?: number; label?: string } = $props();

  // lucide-svelte's Brain icon (ISC licence), path for path.
  const PATHS = [
    'M12 18V5',
    'M15 13a4.17 4.17 0 0 1-3-4 4.17 4.17 0 0 1-3 4',
    'M17.598 6.5A3 3 0 1 0 12 5a3 3 0 1 0-5.598 1.5',
    'M17.997 5.125a4 4 0 0 1 2.526 5.77',
    'M18 18a4 4 0 0 0 2-7.464',
    'M19.967 17.483A4 4 0 1 1 12 18a4 4 0 1 1-7.967-.517',
    'M6 18a4 4 0 0 1-2-7.464',
    'M6.003 5.125a4 4 0 0 0-2.526 5.77',
  ];
</script>

<svg
  class="brain"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke-linecap="round"
  stroke-linejoin="round"
  role="img"
  aria-label={label}
  data-testid="brain-spinner"
>
  <g class="base">
    {#each PATHS as d (d)}<path {d} />{/each}
  </g>
  <g class="signals">
    {#each PATHS as d, i (d)}<path {d} pathLength="20" style="animation-delay: {-(i * 0.17).toFixed(2)}s" />{/each}
  </g>
</svg>

<style>
  .brain {
    flex-shrink: 0;
  }

  .base {
    stroke: currentColor;
    stroke-width: 2;
    opacity: 0.35;
  }

  .signals {
    stroke: var(--primary);
    stroke-width: 2.4;
  }

  .signals path {
    stroke-dasharray: 3 17;
    animation: run 1.1s linear infinite;
  }

  @keyframes run {
    to {
      stroke-dashoffset: -20;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .signals path {
      animation: none;
    }

    .brain {
      animation: pulse 2s ease-in-out infinite;
    }

    @keyframes pulse {
      50% {
        opacity: 0.5;
      }
    }
  }
</style>
