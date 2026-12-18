<script lang="ts">
  /**
   * The Comment bubble over selected text in a note or the agent chat (change
   * `add-agent-chat-context`, D7). It follows the selection; its button keeps
   * the selection on press and opens the comment dialog for the passage.
   */
  import { MessageSquareQuote } from 'lucide-svelte';
  import { app } from '../stores.svelte';
  import { quoteRef } from './composer';
  import { AGENT_CONTEXT_AVAILABLE, agentContext } from './context.svelte';
  import { livePassage, type PassageAnchor } from './selection';
  import type { PageRef } from './types';

  let bubble = $state<{ anchor: PassageAnchor; quote: PageRef } | null>(null);
  let pointer: PassageAnchor | null = null;
  let dragging = false;
  let frame = 0;

  function titleOf(uuid: string): string {
    return app.pages.find((p) => p.uuid === uuid)?.title ?? uuid;
  }

  function update() {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (dragging || agentContext.commenting) {
        bubble = null;
        return;
      }
      const passage = livePassage(document, pointer);
      const path = passage?.source.path ?? '';
      const quote = passage && quoteRef(passage.text, { path, title: path ? titleOf(path) : 'Agent chat' });
      bubble = passage && quote ? { anchor: passage.anchor, quote } : null;
    });
  }

  function onPointerDown(e: PointerEvent) {
    if ((e.target as Element | null)?.closest?.('[data-testid="selection-comment"]')) return;
    dragging = e.pointerType === 'mouse' && e.button === 0;
    pointer = null;
    bubble = null;
  }

  function onPointerUp(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    pointer = { x: e.clientX, y: e.clientY };
    update();
  }

  function open(e: MouseEvent) {
    e.preventDefault();
    if (!bubble) return;
    agentContext.comment(bubble.quote);
    bubble = null;
  }

  $effect(() => {
    if (!agentContext.commenting) update();
  });

  // A textarea's selection fires `select`, which does not bubble.
  $effect(() => {
    document.addEventListener('select', update, true);
    return () => document.removeEventListener('select', update, true);
  });
</script>

<svelte:document
  onselectionchange={AGENT_CONTEXT_AVAILABLE ? update : undefined}
  onpointerdown={AGENT_CONTEXT_AVAILABLE ? onPointerDown : undefined}
  onpointerup={AGENT_CONTEXT_AVAILABLE ? onPointerUp : undefined}
  onkeyup={AGENT_CONTEXT_AVAILABLE ? update : undefined}
/>
<svelte:window onscrollcapture={AGENT_CONTEXT_AVAILABLE ? update : undefined} onresize={AGENT_CONTEXT_AVAILABLE ? update : undefined} />

{#if bubble}
  <button
    type="button"
    class="selection-bubble"
    data-testid="selection-comment"
    style:left="{Math.max(8, Math.min(bubble.anchor.x, window.innerWidth - 8))}px"
    style:top="{Math.max(8, bubble.anchor.y - 8)}px"
    onmousedown={(e) => e.preventDefault()}
    onclick={open}
  >
    <MessageSquareQuote size={14} />
    Comment
  </button>
{/if}

<style>
  .selection-bubble {
    position: fixed;
    z-index: 850;
    transform: translate(-50%, -100%);
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.3rem 0.65rem;
    border: 1px solid var(--color-border, rgba(127, 127, 127, 0.3));
    border-radius: 999px;
    background: var(--color-popover, var(--bg-primary));
    color: var(--color-popover-foreground, var(--text-primary));
    font: inherit;
    font-size: 0.8rem;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.18);
    cursor: pointer;
  }

  .selection-bubble:hover,
  .selection-bubble:focus-visible {
    background: var(--color-accent, var(--bg-hover));
  }
</style>
