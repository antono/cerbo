<script lang="ts">
  /**
   * The chat feed: built from the session's events, kept at the newest
   * message unless the person scrolled up, and capped so a long session does
   * not render thousands of rows.
   */
  import { tick } from 'svelte';
  import { ArrowDown, Paperclip } from 'lucide-svelte';
  import { app, openCerboObject, openDiff } from '../stores.svelte';
  import { FEED_WINDOW, clipText, TEXT_LIMIT, groupFeed, windowItems, type FeedItem } from './feed';
  import { contextKey } from './composer';
  import { formatSize } from './attachments';
  import ApprovalCard from './ApprovalCard.svelte';
  import ToolGroup from './ToolGroup.svelte';
  import AgentMarkdown from './AgentMarkdown.svelte';
  import MessageText from './MessageText.svelte';
  import CopyButton from './CopyButton.svelte';
  import BrainSpinner from './BrainSpinner.svelte';
  import { AGENT_LABELS } from './status';
  import type { AgentKind } from './types';

  let {
    items,
    loading = false,
    starting = false,
    startingAgent = null,
    onAnswer,
    pendingIds = null,
  }: {
    items: FeedItem[];
    loading?: boolean;
    /** A new session is being created or its agent is still starting. */
    starting?: boolean;
    startingAgent?: AgentKind | null;
    onAnswer: (approval: number, approve: boolean) => void | Promise<void>;
    /** Approvals the daemon still waits on; null while unknown (buttons then follow the feed alone). */
    pendingIds?: ReadonlySet<number> | null;
  } = $props();

  /** Keys of long messages the person expanded. */
  let expanded = $state<Record<number, boolean>>({});

  /** How many items the cap allows; "Show earlier" raises it. */
  let limit = $state(FEED_WINDOW);
  let windowed = $derived(windowItems(items, limit));

  let scroller = $state<HTMLDivElement | null>(null);
  /** At the bottom (within a few pixels): new content keeps the view there. */
  let stuck = $state(true);
  const NEAR_BOTTOM = 24;

  function onScroll() {
    if (!scroller) return;
    stuck = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight <= NEAR_BOTTOM;
  }

  async function toBottom() {
    stuck = true;
    await tick();
    if (scroller) scroller.scrollTop = scroller.scrollHeight;
  }

  // Follow the newest content, and only while at the bottom.
  $effect(() => {
    // Streaming grows the last item's text, not the list: read both.
    void items.length;
    void items[items.length - 1];
    if (stuck) void toBottom();
  });

  async function showEarlier() {
    // Keep what the person reads in place while older items appear above.
    const before = scroller ? scroller.scrollHeight - scroller.scrollTop : 0;
    limit += FEED_WINDOW;
    await tick();
    if (scroller) scroller.scrollTop = scroller.scrollHeight - before;
  }

  function shown(key: number, text: string): string {
    return expanded[key] ? text : clipText(text).text;
  }

  /** The title of a changed object: a note, a database, any object of the vault. */
  function pageTitle(path: string): string {
    return titleOf(path) ?? path;
  }

  // Titles of the open vault's objects by UUID, for tool rows: pages, other
  // objects and views.
  let titles = $derived.by(() => {
    const map = new Map<string, string>();
    for (const list of [app.views, app.treeObjects ?? [], app.vaultObjects, app.pages]) {
      for (const o of list) if (o.title && !map.has(o.uuid)) map.set(o.uuid, o.title);
    }
    return map;
  });
  const titleOf = (uuid: string) => titles.get(uuid);
</script>

{#snippet more(key: number, text: string)}
  {#if text.length > TEXT_LIMIT}
    <button class="expand" data-testid="agent-expand" onclick={() => (expanded[key] = !expanded[key])}>
      {expanded[key] ? 'Show less' : 'Show more'}
    </button>
  {/if}
{/snippet}

<div class="feed-wrap">
  <div
    class="feed"
    data-testid="agent-feed"
    data-quote-source="chat"
    data-stuck={stuck}
    role="log"
    aria-live="polite"
    aria-label="Agent conversation"
    bind:this={scroller}
    onscroll={onScroll}
  >
    {#if windowed.hidden > 0}
      <button class="earlier" data-testid="agent-show-earlier" onclick={showEarlier}>
        Show {Math.min(windowed.hidden, FEED_WINDOW)} earlier of {windowed.hidden}
      </button>
    {/if}

    {#each groupFeed(windowed.shown) as item (item.key)}
      {#if item.kind === 'user'}
        <div class="message user" data-testid="agent-message" data-role="user">
          {#if item.text.trim()}
            <p class="text"><MessageText text={shown(item.key, item.text)} /></p>
            {@render more(item.key, item.text)}
          {/if}
          {#if item.context.length > 0}
            <ul class="context" aria-label="Context">
              {#each item.context as ref (contextKey(ref))}
                {#if ref.quote === undefined}
                  <li>{ref.title}</li>
                {:else}
                  <li class="quote" data-testid="agent-message-quote">
                    <blockquote class="quote-text" title={ref.quote}>{ref.quote}</blockquote>
                    <span class="quote-source" data-testid="agent-message-quote-source">{ref.path ? ref.title : 'Agent chat'}</span>
                    {#if ref.comment}<p class="comment" data-testid="agent-message-comment">{ref.comment}</p>{/if}
                  </li>
                {/if}
              {/each}
            </ul>
          {/if}
          {#if item.attachments.length > 0}
            <ul class="context files" aria-label="Attachments">
              {#each item.attachments as file (file.file)}
                <li data-testid="agent-message-file" title="{file.name} · {formatSize(file.size)}">
                  <Paperclip size={10} aria-hidden="true" />
                  <span class="file-name">{file.name}</span>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {:else if item.kind === 'agent'}
        <div class="message agent" data-testid="agent-message" data-role="agent">
          <AgentMarkdown text={shown(item.key, item.text)} />
          {@render more(item.key, item.text)}
          <div class="actions"><CopyButton text={item.text} label="Copy message" /></div>
        </div>
      {:else if item.kind === 'thought'}
        <details class="thought" data-testid="agent-thought">
          <summary>Thinking</summary>
          <p class="text">{shown(item.key, item.text)}</p>
          {@render more(item.key, item.text)}
        </details>
      {:else if item.kind === 'tools'}
        <ToolGroup tools={item.tools} {titleOf} />
      {:else if item.kind === 'approval'}
        <ApprovalCard {item} {onAnswer} live={pendingIds === null || pendingIds.has(item.approval.id)} />
      {:else if item.kind === 'page'}
        <!-- With the turn's texts the row opens what the agent changed as a
             diff (spec `object-types`), else the object itself. -->
        <button
          class="page-link"
          data-testid="agent-page-link"
          data-page={item.path}
          data-diff={item.files !== undefined}
          onclick={() =>
            item.files !== undefined
              ? openDiff(item.path, item.files, 'Changes by the agent')
              : openCerboObject(item.path)}
        >
          Changed: <span class="page-title">{pageTitle(item.path)}</span>
        </button>
      {:else if item.kind === 'notice'}
        <div class="notice" data-level={item.level} data-testid="agent-notice" role={item.level === 'error' ? 'alert' : 'status'}>
          <span>{item.text}</span>
          {#if item.detail}
            <details>
              <summary>Agent output</summary>
              <pre>{item.detail}</pre>
            </details>
          {/if}
        </div>
      {/if}
    {/each}

    {#if items.length === 0}
      {#if starting}
        <p class="hint starting" data-testid="agent-feed-empty" data-starting="true" role="status" aria-busy="true">
          <BrainSpinner size={16} label="Initializing" />
          <span>Initializing {startingAgent ? AGENT_LABELS[startingAgent] : 'the agent'}…</span>
        </p>
      {:else}
        <p class="hint" data-testid="agent-feed-empty">
          {loading ? 'Loading the session…' : 'Ask the agent about this vault.'}
        </p>
      {/if}
    {/if}
  </div>

  {#if !stuck}
    <button class="jump" data-testid="agent-jump-latest" aria-label="Jump to the newest message" onclick={toBottom}>
      <ArrowDown size={14} />
    </button>
  {/if}
</div>

<style>
  .feed-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .feed {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem;
  }

  /* The feed scrolls; its items never shrink to fit it. One that clips its
     content (a tool-call group) would otherwise be squeezed to a sliver once
     the conversation is taller than the panel. */
  .feed > :global(*) {
    flex-shrink: 0;
  }

  .message {
    max-width: 100%;
    font-size: 0.8125rem;
    line-height: 1.45;
  }

  .message.agent {
    position: relative;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    height: 22px;
    margin-top: 0.1rem;
    opacity: 0;
    transition: opacity 0.12s ease;
  }

  .message.agent:hover .actions,
  .actions:focus-within {
    opacity: 1;
  }

  .message.user {
    align-self: flex-end;
    max-width: 92%;
    padding: 0.4rem 0.6rem;
    border-radius: var(--radius);
    background: var(--primary);
    color: var(--primary-foreground);
  }

  .text {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .context {
    list-style: none;
    margin: 0.3rem 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    font-size: 0.7rem;
    opacity: 0.85;
  }

  .context li {
    padding: 0 0.4rem;
    border: 1px solid currentColor;
    border-radius: 999px;
  }
  .context.files li {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    max-width: 100%;
  }

  .file-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* A quote is a card of its own line: the passage, where it is from, the comment. */
  .context li.quote {
    flex-basis: 100%;
    display: grid;
    gap: 0.15rem;
    padding: 0.3rem 0.5rem;
    border: none;
    border-radius: calc(var(--radius) - 2px);
    background: color-mix(in srgb, currentColor 12%, transparent);
    font-size: 0.75rem;
  }
  .quote-text {
    margin: 0;
    padding-left: 0.45rem;
    border-left: 2px solid currentColor;
    font-style: italic;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
  }
  .quote-source {
    font-size: 0.7rem;
    opacity: 0.75;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .context .comment {
    margin: 0.1rem 0 0;
    font-size: 0.8rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    opacity: 1;
  }

  .thought {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }

  .thought summary {
    cursor: pointer;
  }

  .thought .text {
    margin-top: 0.25rem;
    font-style: italic;
  }

  .page-link {
    align-self: flex-start;
    max-width: 100%;
    padding: 0.2rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font-size: 0.75rem;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .page-title {
    color: var(--primary);
    font-weight: 600;
  }

  .page-link:hover,
  .page-link:focus-visible {
    background: var(--accent-hover);
    outline: none;
  }

  .notice {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }

  .notice[data-level='error'] {
    color: #ef4444;
  }

  .notice pre {
    margin: 0.25rem 0 0;
    max-height: 10rem;
    overflow: auto;
    padding: 0.4rem;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--fg);
    font-size: 0.7rem;
    white-space: pre-wrap;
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

  .earlier {
    align-self: center;
    padding: 0.2rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg);
    color: var(--muted-foreground);
    font-size: 0.72rem;
    cursor: pointer;
  }

  .hint {
    margin: auto 0;
    text-align: center;
    color: var(--muted-foreground);
    font-size: 0.8125rem;
    font-style: italic;
  }

  .hint.starting {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.45rem;
    font-style: normal;
  }

  .jump {
    position: absolute;
    right: 0.75rem;
    bottom: 0.5rem;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border: 1px solid var(--border);
    border-radius: 50%;
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.2);
    cursor: pointer;
  }
</style>
