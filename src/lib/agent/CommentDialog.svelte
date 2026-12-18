<script lang="ts">
  /**
   * Comment on a selected passage (change `add-agent-chat-context`): shows the
   * passage and its source, takes the person's comment and adds both to the
   * agent chat context as one quote.
   */
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import { Button } from '#lib/components/ui/button/index.js';
  import { Textarea } from '#lib/components/ui/textarea/index.js';
  import { commentedQuote } from './composer';
  import { agentContext } from './context.svelte';
  import { fitToContent } from '../auto-grow';

  let comment = $state('');
  let input = $state<HTMLTextAreaElement | null>(null);
  const quote = $derived(agentContext.commenting);
  const entry = $derived(quote ? commentedQuote(quote, comment) : null);

  function close() {
    agentContext.commenting = null;
    comment = '';
  }

  function add() {
    const added = entry;
    if (!added) return;
    close();
    agentContext.add(added);
  }

  // Grow with the text, also when it is cleared without an input event.
  $effect(() => {
    void comment;
    if (input) fitToContent(input);
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      add();
    }
  }
</script>

<Dialog.Root open={quote !== null} onOpenChange={(open) => !open && close()}>
  <Dialog.Content
    data-testid="comment-dialog"
    class="comment-dialog"
    onOpenAutoFocus={(e) => {
      e.preventDefault();
      input?.focus();
    }}
  >
    <div class="comment-body" data-testid="comment-body">
    <Dialog.Header>
      <Dialog.Title>Comment on the selection</Dialog.Title>
      <Dialog.Description data-testid="comment-source">
        From {quote?.path ? `“${quote.title}”` : 'the agent chat'}
      </Dialog.Description>
    </Dialog.Header>
    <blockquote class="comment-quote" data-testid="comment-quote">{quote?.quote ?? ''}</blockquote>
    <Textarea
      bind:ref={input}
      bind:value={comment}
      data-testid="comment-input"
      class="comment-input"
      placeholder="Your comment for the agent"
      rows={2}
      onkeydown={onKeydown}
    />
    <Dialog.Footer>
      <Button variant="outline" data-testid="comment-cancel" onclick={close}>Cancel</Button>
      <Button data-testid="comment-add" disabled={!entry} onclick={add}>Add to chat context</Button>
    </Dialog.Footer>
    </div>
  </Dialog.Content>
</Dialog.Root>

<style>
  :global(.comment-dialog) {
    max-height: calc(100dvh - 2rem);
    overflow-y: auto;
  }

  .comment-body {
    display: grid;
    gap: 1rem;
  }

  /* Wraps, never scrolls sideways; grows to four lines, then scrolls. */
  :global(.comment-input) {
    display: block;
    resize: none;
    min-height: 0;
    overflow-x: hidden;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: calc(4lh + 1rem + 2px);
  }

  .comment-quote {
    margin: 0;
    max-height: 10rem;
    overflow-y: auto;
    padding: 0.5rem 0.75rem;
    border-left: 3px solid var(--color-border, rgba(127, 127, 127, 0.4));
    white-space: pre-wrap;
    font-style: italic;
    opacity: 0.85;
  }
</style>
