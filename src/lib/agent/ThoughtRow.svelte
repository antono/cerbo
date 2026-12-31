<script lang="ts">
  /** One thought of the agent among its tool calls: a row that opens to the text. */
  import { Brain } from 'lucide-svelte';
  import { TEXT_LIMIT, clipText, thoughtPreview, type ThoughtItem } from './feed';
  import StepRow from './StepRow.svelte';

  let { item, open = false, onToggle }: { item: ThoughtItem; open?: boolean; onToggle?: () => void } = $props();

  /** A long thought is shown whole. */
  let whole = $state(false);
</script>

<StepRow data-testid="agent-thought" part="agent-thought" Icon={Brain} label="Thinking" preview={thoughtPreview(item.text)} {open} {onToggle}>
  <p class="text" data-testid="agent-thought-text">{whole ? item.text : clipText(item.text).text}</p>
  {#if item.text.length > TEXT_LIMIT}
    <button class="expand" data-testid="agent-expand" onclick={() => (whole = !whole)}>{whole ? 'Show less' : 'Show more'}</button>
  {/if}
</StepRow>

<style>
  .text {
    margin: 0.15rem 0 0;
    font-style: italic;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .expand {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background: none;
    color: var(--primary);
    font-size: 0.72rem;
    cursor: pointer;
  }
</style>
