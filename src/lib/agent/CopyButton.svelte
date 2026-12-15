<script lang="ts">
  /** A small Copy button: puts `text` on the clipboard and shows a tick for a moment. */
  import { Check, Copy } from 'lucide-svelte';

  let { text, label = 'Copy' }: { text: string | (() => string); label?: string } = $props();

  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function copy(e: MouseEvent) {
    e.stopPropagation();
    try {
      await navigator.clipboard.writeText(typeof text === 'function' ? text() : text);
      copied = true;
      clearTimeout(timer);
      timer = setTimeout(() => (copied = false), 1500);
    } catch (err) {
      console.error('[agent] copy failed', err);
    }
  }
</script>

<button class="copy" data-testid="agent-copy" aria-label={copied ? 'Copied' : label} title={copied ? 'Copied' : label} onclick={copy}>
  {#if copied}<Check size={12} />{:else}<Copy size={12} />{/if}
</button>

<style>
  .copy {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }

  .copy:hover,
  .copy:focus-visible {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }
</style>
