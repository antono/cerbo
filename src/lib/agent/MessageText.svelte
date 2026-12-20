<script lang="ts">
  /**
   * The text of a message the person wrote: plain text, with each page named
   * by `@` (`[Title](cerbo:///<uuid>)`) as a pill that opens the page.
   */
  import { openCerboObjectIn } from '../stores.svelte';
  import { parseMentions } from './composer';

  let { text }: { text: string } = $props();

  let segments = $derived(parseMentions(text));
</script>

{#each segments as segment, i (i)}
  {#if 'mention' in segment}
    <button
      class="mention-pill"
      data-testid="agent-message-mention"
      data-page={segment.mention.uuid}
      title="Open {segment.mention.title}"
      onclick={() => void openCerboObjectIn(null, segment.mention.uuid)}>{segment.mention.title}</button
    >
  {:else}{segment.text}{/if}
{/each}

<style>
  .mention-pill {
    display: inline;
    padding: 0 0.35em;
    border: none;
    border-radius: 999px;
    background: color-mix(in srgb, currentColor 18%, transparent);
    color: inherit;
    font: inherit;
    font-weight: 500;
    cursor: pointer;
    box-decoration-break: clone;
    -webkit-box-decoration-break: clone;
  }

  .mention-pill:hover,
  .mention-pill:focus-visible {
    background: color-mix(in srgb, currentColor 28%, transparent);
    outline: none;
  }
</style>
