<script lang="ts">
  /**
   * Comment on a selected passage (change `add-agent-chat-context`): shows the
   * passage and its source, takes the person's comment and adds both to the
   * agent chat context as one quote.
   *
   * Like the comment boxes of OpenCode and Claude, it is one compact card: the
   * source and the passage, then the input with a small send button; Enter
   * sends and Shift+Enter breaks the line.
   */
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import { Button } from '#lib/components/ui/button/index.js';
  import { Textarea } from '#lib/components/ui/textarea/index.js';
  import { ArrowUp } from 'lucide-svelte';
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
    if (e.key === 'Enter' && !e.shiftKey) {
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
      <div class="comment-source" data-testid="comment-source">
        {quote?.path ? `“${quote.title}”` : 'The agent chat'}
      </div>
      <blockquote class="comment-quote" data-testid="comment-quote">{quote?.quote ?? ''}</blockquote>
      <div class="comment-row">
        <Textarea
          bind:ref={input}
          bind:value={comment}
          data-testid="comment-input"
          class="comment-input"
          placeholder="Comment for the agent… (Enter sends)"
          rows={1}
          onkeydown={onKeydown}
        />
        <Button
          size="icon-sm"
          class="comment-send"
          data-testid="comment-add"
          disabled={!entry}
          onclick={add}
          aria-label="Add to chat context"
        >
          <ArrowUp size={14} />
        </Button>
        <Button variant="ghost" size="sm" data-testid="comment-cancel" onclick={close}>Cancel</Button>
      </div>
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
    gap: 0.6rem;
  }

  .comment-source {
    font-size: 0.8rem;
    font-weight: 500;
    color: var(--muted-foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .comment-row {
    display: flex;
    align-items: flex-end;
    gap: 0.4rem;
  }

  /* Wraps, never scrolls sideways; grows to four lines, then scrolls. */
  :global(.comment-input) {
    flex: 1;
    min-width: 0;
    display: block;
    resize: none;
    min-height: 0;
    overflow-x: hidden;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: calc(4lh + 1rem + 2px);
  }

  :global(.comment-send) {
    flex: none;
  }

  .comment-quote {
    margin: 0;
    max-height: 6rem;
    overflow-y: auto;
    padding: 0.4rem 0.65rem;
    border-left: 2px solid var(--border);
    white-space: pre-wrap;
    font-size: 0.85rem;
    font-style: italic;
    opacity: 0.85;
  }
</style>
