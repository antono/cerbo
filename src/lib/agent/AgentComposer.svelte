<script lang="ts">
  /**
   * The composer: Enter sends, Shift+Enter breaks the line; the open page is a
   * removable context chip; `@` offers vault pages to attach. While the agent
   * works, Cancel stands beside Send, and what is sent waits in a queue above
   * the field until the turn ends; Cancel brings the queue back into the field.
   */
  import { Clock, Send, Square, X } from 'lucide-svelte';
  import { app, panelSubject } from '../stores.svelte';
  import {
    applyMention,
    canSend,
    composerKey,
    detectMention,
    filterMentions,
    messageContext,
    type MentionTrigger,
  } from './composer';
  import { clampSelection, moveSelection } from '../link-picker';
  import { restoreDraft, type QueuedMessage } from './queue';
  import type { PageRef } from './types';

  let {
    working,
    queued = [],
    onSend,
    onCancel,
    onUnqueue,
  }: {
    working: boolean;
    /** Messages waiting for the agent, oldest first. */
    queued?: readonly QueuedMessage[];
    onSend: (text: string, context: PageRef[]) => boolean | Promise<boolean>;
    /** Stop the turn; the messages it returns were waiting and go back into the field. */
    onCancel: () => void | QueuedMessage[] | Promise<void | QueuedMessage[]>;
    onUnqueue?: (id: number) => void;
  } = $props();

  let text = $state('');
  let input = $state<HTMLTextAreaElement | null>(null);
  let mentions = $state<PageRef[]>([]);
  /** The open page's chip was removed; the next page that opens brings it back. */
  let removedFor = $state<string | null>(null);
  let trigger = $state<MentionTrigger | null>(null);
  let selected = $state(0);
  let sending = $state(false);

  // The open object: the page in the editor, or the object in a viewer (a database).
  let openPage = $derived.by<PageRef | null>(() => {
    const subject = panelSubject();
    return subject ? { path: subject.uuid, title: subject.title } : null;
  });
  let openPageRemoved = $derived(openPage !== null && removedFor === openPage.path);
  let context = $derived(messageContext({ openPage, openPageRemoved, mentions }));

  let candidates = $derived(
    trigger
      ? filterMentions(
          app.pages,
          trigger.query,
          mentions.map((m) => m.path),
        )
      : [],
  );
  let popupOpen = $derived(trigger !== null && candidates.length > 0);

  $effect(() => {
    const clamped = clampSelection(selected, candidates.length);
    if (clamped !== selected) selected = clamped;
  });

  function updateTrigger() {
    if (!input) return;
    trigger = detectMention(text, input.selectionStart ?? text.length);
    selected = 0;
  }

  async function chooseMention(index: number) {
    const page = candidates[index];
    if (!page || !trigger || !input) return;
    const caret = input.selectionStart ?? text.length;
    const next = applyMention(text, trigger, caret);
    text = next.text;
    mentions = [...mentions, { path: page.uuid, title: page.title }];
    trigger = null;
    await Promise.resolve();
    input.focus();
    input.setSelectionRange(next.caret, next.caret);
  }

  /**
   * Grow the field to fit its text. The textarea is `border-box`, so the
   * border must be added to `scrollHeight` or the content overflows by the
   * border width and a scrollbar appears. Past the CSS `max-height` the field
   * stops growing and only then scrolls vertically.
   */
  function resize() {
    if (!input) return;
    input.style.height = 'auto';
    const border = input.offsetHeight - input.clientHeight;
    const needed = input.scrollHeight + border;
    const max = parseFloat(getComputedStyle(input).maxHeight);
    const capped = Number.isFinite(max) && needed > max;
    input.style.height = `${capped ? max : needed}px`;
    input.style.overflowY = capped ? 'auto' : 'hidden';
  }

  // Text also changes without an input event (mention inserted, field cleared
  // after send), so size the field whenever the text changes, and on mount.
  $effect(() => {
    void text;
    resize();
  });

  async function send() {
    if (!canSend(text) || sending) return;
    sending = true;
    const sent = text;
    const ctx = context;
    try {
      const ok = await onSend(sent, ctx);
      if (ok) {
        text = '';
        mentions = [];
        trigger = null;
      }
    } finally {
      sending = false;
    }
  }

  async function cancel() {
    const held = await onCancel();
    if (!held?.length) return;
    const draft = restoreDraft(held, text);
    text = draft.text;
    const shown = new Set([...(openPage && !openPageRemoved ? [openPage.path] : []), ...mentions.map((m) => m.path)]);
    mentions = [...mentions, ...draft.context.filter((ref) => !shown.has(ref.path))];
    input?.focus();
  }

  function onKeydown(e: KeyboardEvent) {
    if (popupOpen) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        selected = moveSelection(selected, e.key === 'ArrowDown' ? 1 : -1, candidates.length);
        return;
      }
      if ((e.key === 'Enter' || e.key === 'Tab') && !e.isComposing) {
        e.preventDefault();
        void chooseMention(selected);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        trigger = null;
        return;
      }
    }
    if (composerKey(e) === 'send') {
      e.preventDefault();
      void send();
    }
  }
</script>

<div class="composer" data-testid="agent-composer">
  {#if queued.length > 0}
    <ol class="queued" aria-label="Messages waiting for the agent" data-testid="agent-queued">
      {#each queued as message (message.id)}
        <li class="queued-item" data-testid="agent-queued-item">
          <Clock size={12} aria-hidden="true" />
          <span class="queued-text" title={message.text}>{message.text}</span>
          <button
            class="chip-remove"
            data-testid="agent-queued-remove"
            aria-label="Do not send: {message.text}"
            title="Do not send"
            onclick={() => onUnqueue?.(message.id)}
          >
            <X size={11} />
          </button>
        </li>
      {/each}
    </ol>
  {/if}
  {#if context.length > 0}
    <ul class="chips" aria-label="Context pages" data-testid="agent-context">
      {#if openPage && !openPageRemoved}
        <li class="chip" data-testid="agent-context-chip" data-page={openPage.path} data-kind="open">
          <span class="chip-label" title={openPage.title}>{openPage.title}</span>
          <button
            class="chip-remove"
            data-testid="agent-context-remove"
            aria-label="Remove {openPage.title} from the context"
            onclick={() => (removedFor = openPage.path)}
          >
            <X size={11} />
          </button>
        </li>
      {/if}
      {#each mentions as ref (ref.path)}
        <li class="chip" data-testid="agent-context-chip" data-page={ref.path} data-kind="mention">
          <span class="chip-label" title={ref.title}>{ref.title}</span>
          <button
            class="chip-remove"
            aria-label="Remove {ref.title} from the context"
            onclick={() => (mentions = mentions.filter((m) => m.path !== ref.path))}
          >
            <X size={11} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="field">
    {#if popupOpen}
      <ul class="mentions" role="listbox" aria-label="Pages to attach" data-testid="agent-mentions">
        {#each candidates as page, i (page.uuid)}
          <li role="option" aria-selected={i === selected}>
            <button
              class="mention"
              class:active={i === selected}
              data-testid="agent-mention-option"
              tabindex="-1"
              onmousedown={(e) => {
                e.preventDefault();
                void chooseMention(i);
              }}
            >
              <span class="m-title">{page.title}</span>
              {#if page.virtualPath}<span class="m-path">{page.virtualPath}</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <textarea
      bind:this={input}
      bind:value={text}
      rows="1"
      placeholder="Ask the agent… (@ adds a page)"
      aria-label="Message to the agent"
      data-testid="agent-input"
      oninput={updateTrigger}
      onkeydown={onKeydown}
      onkeyup={(e) => {
        if (e.key.startsWith('Arrow') && !popupOpen) updateTrigger();
      }}
      onclick={updateTrigger}
      onblur={() => (trigger = null)}
    ></textarea>
    {#if working}
      <button class="action cancel" data-testid="agent-cancel" aria-label="Cancel the agent's turn" title="Cancel" onclick={cancel}>
        <Square size={12} fill="currentColor" />
      </button>
    {/if}
    <button
      class="action send"
      data-testid="agent-send"
      aria-label={working ? 'Send when the agent is done' : 'Send'}
      title={working ? 'Send when the agent is done (Enter)' : 'Send (Enter)'}
      disabled={!canSend(text) || sending}
      onclick={send}
    >
      <Send size={14} />
    </button>
  </div>
</div>

<style>
  .composer {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem 0.75rem 0.75rem;
    border-top: 1px solid var(--border);
  }

  .chips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }

  .chip {
    display: flex;
    align-items: center;
    gap: 0.15rem;
    max-width: 100%;
    padding: 0.1rem 0.2rem 0.1rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--accent);
    font-size: 0.72rem;
  }

  .chip-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .queued {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    max-height: 30vh;
    overflow-y: auto;
  }

  .queued-item {
    display: flex;
    align-items: flex-start;
    gap: 0.35rem;
    padding: 0.25rem 0.25rem 0.25rem 0.5rem;
    border: 1px dashed var(--border);
    border-radius: var(--radius);
    color: var(--muted-foreground);
    font-size: 0.75rem;
  }

  .queued-item :global(svg:first-child) {
    flex-shrink: 0;
    margin-top: 0.15rem;
  }

  .queued-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .chip-remove {
    display: flex;
    padding: 2px;
    border: none;
    border-radius: 50%;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }

  .chip-remove:hover,
  .chip-remove:focus-visible {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  /* One box holds the text and the button, like a chat input: the border
     marks the whole composer and only changes colour on focus. */
  .field {
    position: relative;
    display: flex;
    align-items: flex-end;
    gap: 0.25rem;
    padding: 0.25rem 0.25rem 0.25rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: calc(var(--radius) * 2);
    background: var(--accent);
    transition: border-color 0.12s;
  }

  .field:focus-within {
    border-color: color-mix(in srgb, var(--primary) 60%, var(--border));
  }

  textarea {
    /* `block`: an inline textarea leaves a descender gap under it. */
    display: block;
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    resize: none;
    max-height: 50vh;
    overflow: hidden;
    overflow-wrap: anywhere;
    padding: 0.3rem 0;
    border: none;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: 0.8125rem;
    line-height: 1.4;
  }

  textarea:focus,
  textarea:focus-visible {
    outline: none;
  }

  textarea::placeholder {
    color: var(--muted-foreground);
  }

  .action {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    border: none;
    border-radius: var(--radius);
    background: var(--primary);
    color: var(--primary-foreground);
    cursor: pointer;
    transition: background 0.12s, opacity 0.12s;
  }

  .action.send:hover:not(:disabled) {
    background: var(--primary-hover);
  }

  .action.send:disabled {
    background: transparent;
    color: var(--muted-foreground);
    cursor: default;
  }

  .action.cancel {
    background: var(--accent-hover);
    color: #ef4444;
  }

  .action.cancel:hover {
    background: color-mix(in srgb, #ef4444 18%, var(--accent-hover));
  }

  .action:focus-visible {
    outline: 2px solid var(--primary);
    outline-offset: 1px;
  }

  .mentions {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 100%;
    z-index: 10;
    margin: 0 0 6px;
    padding: 0.25rem;
    list-style: none;
    max-height: 12rem;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    box-shadow: 0 4px 12px rgb(0 0 0 / 0.2);
  }

  .mention {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: 0.3rem 0.5rem;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--fg);
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }

  .mention.active,
  .mention:hover {
    background: var(--accent-hover);
  }

  .m-title,
  .m-path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .m-path {
    font-size: 0.7rem;
    color: var(--muted-foreground);
  }
</style>
