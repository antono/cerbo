<script lang="ts">
  /**
   * One tool call: a compact row for people (kind, name in words, the titles
   * of what it works on, state) that opens to the details: the tool's own
   * name, the call's id and the whole input (UUIDs and all) and output, each
   * with a Copy button. Drawn inside its group's list, one line among others.
   */
  import {
    Brain,
    Check,
    ChevronRight,
    FilePen,
    FileText,
    Globe,
    LoaderCircle,
    MoveRight,
    Search,
    SquareTerminal,
    Trash2,
    Wrench,
    X,
  } from 'lucide-svelte';
  import { prettyToolText, toolLabel, toolPreview, toolStatusKind, type FeedItem, type TitleOf } from './feed';
  import CopyButton from './CopyButton.svelte';

  let {
    item,
    titleOf,
    open = false,
    onToggle,
  }: {
    item: Extract<FeedItem, { kind: 'tool' }>;
    titleOf?: TitleOf;
    /** Its group decides: one call open at a time (change `group-tool-calls`). */
    open?: boolean;
    onToggle?: () => void;
  } = $props();
  let status = $derived(toolStatusKind(item.status));
  let label = $derived(toolLabel(item.title));
  let preview = $derived(toolPreview(item.input, titleOf));
  let input = $derived(item.input ? prettyToolText(item.input) : '');
  let output = $derived(item.output ? prettyToolText(item.output) : '');
  let expandable = $derived(input !== '' || output !== '' || label !== item.title);

  const STATE_LABEL = { running: 'Running', done: 'Done', failed: 'Failed' } as const;
  const KIND_ICONS = {
    read: FileText,
    edit: FilePen,
    delete: Trash2,
    move: MoveRight,
    search: Search,
    execute: SquareTerminal,
    think: Brain,
    fetch: Globe,
  } as const;
  let KindIcon = $derived(KIND_ICONS[item.toolKind as keyof typeof KIND_ICONS] ?? Wrench);
</script>

<div class="tool" data-testid="agent-tool-row" data-status={status} data-tool-kind={item.toolKind} data-open={open}>
  <button
    class="head"
    data-testid="agent-tool-toggle"
    aria-expanded={expandable ? open : undefined}
    disabled={!expandable}
    onclick={() => onToggle?.()}
  >
    <span class="chevron" aria-hidden="true"><ChevronRight size={12} /></span>
    <span class="kind" aria-hidden="true"><KindIcon size={12} /></span>
    <span class="name" data-testid="agent-tool-name">{label}</span>
    {#if preview && preview !== label}<span class="args">{preview}</span>{/if}
    <span class="state" aria-label={STATE_LABEL[status]} role="img">
      {#if status === 'running'}
        <LoaderCircle size={12} class="spin" />
      {:else if status === 'done'}
        <Check size={12} />
      {:else}
        <X size={12} />
      {/if}
    </span>
  </button>

  {#if open && expandable}
    <div class="body" data-testid="agent-tool-body">
      <dl class="meta" data-testid="agent-tool-meta">
        <dt>Tool</dt><dd>{item.title}</dd>
        <dt>Call</dt><dd>{item.id}</dd>
      </dl>
      {#if input}
        <section>
          <header><span>Input</span><CopyButton text={input} label="Copy input" /></header>
          <pre data-testid="agent-tool-input">{input}</pre>
        </section>
      {/if}
      {#if output}
        <section>
          <header><span>{status === 'failed' ? 'Error' : 'Output'}</span><CopyButton text={output} label="Copy output" /></header>
          <pre data-testid="agent-tool-output">{output}</pre>
        </section>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* One line in its group's dense list: no frame of its own. */
  .tool {
    min-width: 0;
    background: var(--bg);
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    width: 100%;
    min-width: 0;
    padding: 0.2rem 0.5rem;
    border: 0;
    border-radius: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .head:disabled {
    cursor: default;
  }

  .head:not(:disabled):hover,
  .head:focus-visible {
    background: var(--accent-hover);
    outline: none;
  }

  .chevron,
  .kind,
  .state {
    display: flex;
    flex-shrink: 0;
  }

  .chevron {
    transition: transform 0.12s ease;
  }

  .head:disabled .chevron {
    visibility: hidden;
  }

  .tool[data-open='true'] .chevron {
    transform: rotate(90deg);
  }

  .name {
    flex-shrink: 0;
    max-width: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    color: var(--fg);
  }

  .args {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.7rem;
  }

  .state {
    margin-left: auto;
  }

  .tool[data-status='done'] .state {
    color: #16a34a;
  }

  .tool[data-status='failed'] {
    border-color: rgb(239 68 68 / 0.5);
  }

  .tool[data-status='failed'] .state {
    color: #ef4444;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0 0.5rem 0.5rem;
  }

  .meta {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 0.1rem 0.5rem;
    margin: 0;
    font-size: 0.68rem;
  }

  .meta dt {
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .meta dd {
    margin: 0;
    color: var(--fg);
    font-family: var(--font-mono, ui-monospace, monospace);
    overflow-wrap: anywhere;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  pre {
    margin: 0.15rem 0 0;
    max-height: 18rem;
    overflow: auto;
    padding: 0.4rem 0.5rem;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--fg);
    font-size: 0.7rem;
    line-height: 1.4;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .tool[data-status='failed'] section:last-child pre {
    color: #ef4444;
  }

  :global(.spin) {
    animation: agent-spin 1s linear infinite;
  }

  @keyframes agent-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.spin) {
      animation: none;
    }
    .chevron {
      transition: none;
    }
  }
</style>
