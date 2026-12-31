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
  import StepRow from './StepRow.svelte';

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

<StepRow
  data-testid="agent-tool-row"
  data-status={status}
  data-tool-kind={item.toolKind}
  part="agent-tool"
  Icon={KindIcon}
  {label}
  preview={preview === label ? '' : preview}
  {open}
  {expandable}
  {onToggle}
>
  {#snippet state()}
    <span class="state" data-status={status} aria-label={STATE_LABEL[status]} role="img">
      {#if status === 'running'}
        <LoaderCircle size={12} class="spin" />
      {:else if status === 'done'}
        <Check size={12} />
      {:else}
        <X size={12} />
      {/if}
    </span>
  {/snippet}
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
      <pre class:failed={status === 'failed'} data-testid="agent-tool-output">{output}</pre>
    </section>
  {/if}
</StepRow>

<style>
  .state {
    display: flex;
  }

  .state[data-status='done'] {
    color: #16a34a;
  }

  .state[data-status='failed'] {
    color: #ef4444;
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

  pre.failed {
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
  }
</style>
