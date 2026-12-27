<script lang="ts">
  /**
   * The composer: Enter sends, Shift+Enter breaks the line. `@` offers pages;
   * a chosen one stays in the text as a pill and is sent as the link
   * `[Title](cerbo:///<uuid>)` (inline-page-mentions). What the person added
   * as context (`agentContext`: objects from the tree, quoted passages) are
   * removable chips, and nothing is added on its own. While the agent works,
   * Cancel stands beside Send, and what is sent waits in a queue above the
   * field until the turn ends; Cancel brings the queue back into the field.
   * Files come in by paste, by drop and by the attach button and wait as
   * chips above the field (change `agent-attachments`).
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWebview } from '@tauri-apps/api/webview';
  import { Clock, FileText, Paperclip, Send, Square, X } from 'lucide-svelte';
  import { app } from '../stores.svelte';
  import { canSend, composerKey, contextKey, filterMentions, plainText, quotePreview } from './composer';
  import {
    caretToEnd,
    fieldTrigger,
    insertPill,
    pillBeforeCaret,
    readField,
    writeField,
    type FieldTrigger,
  } from './composer-field';
  import { clampSelection, moveSelection } from '../link-picker';
  import { agentContext } from './context.svelte';
  import MessageText from './MessageText.svelte';
  import { restoreDraft, type QueuedMessage } from './queue';
  import { dropPositionToClient } from '../attachment-drop';
  import { admit, attachmentOf, classifyComposerPaste, filesOf, formatSize, fromMessageFile, releaseAttachments, type Attachment, type MessageFile } from './attachments';
  import type { PageRef } from './types';

  let {
    working,
    disabled = false,
    queued = [],
    onSend,
    onCancel,
    onUnqueue,
  }: {
    working: boolean;
    /** The new session is not created yet: sending waits. */
    disabled?: boolean;
    /** Messages waiting for the agent, oldest first. */
    queued?: readonly QueuedMessage[];
    onSend: (text: string, context: PageRef[], attachments: Attachment[]) => boolean | Promise<boolean>;
    /** Stop the turn; the messages it returns were waiting and go back into the field. */
    onCancel: () => void | QueuedMessage[] | Promise<void | QueuedMessage[]>;
    onUnqueue?: (id: number) => void;
  } = $props();

  /** The message as sent: the field's text with each pill as its link. */
  let text = $state('');
  let input = $state<HTMLDivElement | null>(null);
  let trigger = $state<FieldTrigger | null>(null);
  let selected = $state(0);
  let sending = $state(false);
  /** The files of the message being written. */
  let attachments = $state.raw<Attachment[]>([]);
  /** Why a file was not attached; gone with the next change. */
  let attachProblem = $state<string | null>(null);
  let root = $state<HTMLDivElement | null>(null);
  let picker = $state<HTMLInputElement | null>(null);

  let context = $derived(agentContext.items);

  /** Attach what fits within the limits; say why the rest was left out. */
  function attach(incoming: Attachment[]) {
    const { accepted, problem } = admit(attachments, incoming);
    releaseAttachments(incoming.filter((a) => !accepted.includes(a)));
    attachments = [...attachments, ...accepted];
    attachProblem = problem;
    input?.focus();
  }

  function attachFiles(files: File[]) {
    if (files.length > 0) attach(files.map((file) => attachmentOf(file, file.name)));
  }

  function removeAttachment(id: number) {
    releaseAttachments(attachments.filter((a) => a.id === id));
    attachments = attachments.filter((a) => a.id !== id);
    attachProblem = null;
  }

  /** Files the OS dropped: the app reads them by path. */
  async function attachPaths(paths: string[]) {
    try {
      attach((await invoke<MessageFile[]>('agent_read_files', { paths })).map(fromMessageFile));
    } catch (e) {
      const message = e && typeof e === 'object' && 'message' in e ? String(e.message) : String(e);
      attachProblem = message.charAt(0).toUpperCase() + message.slice(1) + '.';
    }
  }

  /**
   * A paste the webview gave no file for: take the copied files or the
   * picture from the system clipboard, else paste the text it did give.
   */
  async function pasteFromClipboard(text: string) {
    let files: MessageFile[] = [];
    try {
      files = await invoke<MessageFile[]>('agent_clipboard_files');
    } catch (e) {
      // A refused file says why; outside Tauri there is no clipboard to ask.
      const refused = !(e instanceof Error);
      const message = e && typeof e === 'object' && 'message' in e ? String(e.message) : String(e);
      if (refused && message) {
        attachProblem = message.charAt(0).toUpperCase() + message.slice(1) + '.';
        return;
      }
    }
    if (files.length > 0) attach(files.map(fromMessageFile));
    else {
      input?.focus();
      insertPlain(text);
    }
  }

  // OS file drops arrive from Tauri as paths with a position, not as DOM
  // drops: take the ones that land on the agent panel.
  onMount(() => {
    let stop: (() => void) | null = null;
    let gone = false;
    try {
      void getCurrentWebview()
        .onDragDropEvent((event) => {
          const payload = event.payload;
          if (payload.type !== 'drop' || !payload.paths.length) return;
          const panel = root?.closest('[data-testid="agent-panel"]') ?? root;
          if (!panel) return;
          const { x, y } = dropPositionToClient(payload.position, window.devicePixelRatio, navigator.userAgent);
          const box = panel.getBoundingClientRect();
          if (box.width === 0 || x < box.left || x > box.right || y < box.top || y > box.bottom) return;
          void attachPaths(payload.paths);
        })
        .then((unlisten) => {
          if (gone) unlisten();
          else stop = unlisten;
        })
        .catch(() => {});
    } catch {
      // Outside Tauri (unit tests, the catalog) there is no webview to listen to.
    }
    return () => {
      gone = true;
      stop?.();
    };
  });

  // Context added from the tree or a selection: take the focus to type the question.
  $effect(() => {
    if (agentContext.focusRequest === 0) return;
    input?.focus();
  });

  let candidates = $derived(trigger ? filterMentions(app.pages, trigger.query) : []);
  let popupOpen = $derived(trigger !== null && candidates.length > 0);

  $effect(() => {
    const clamped = clampSelection(selected, candidates.length);
    if (clamped !== selected) selected = clamped;
  });

  /** Read the message from the field; an emptied field loses its leftover `<br>`, so the placeholder shows. */
  function sync(composing = false) {
    if (!input) return;
    text = readField(input);
    if (!text && !composing && input.childNodes.length > 0 && !input.textContent) input.replaceChildren();
  }

  function updateTrigger() {
    trigger = input ? fieldTrigger(input) : null;
    selected = 0;
  }

  function setField(value: string) {
    text = value;
    if (input) writeField(input, value);
  }

  function chooseMention(index: number) {
    const page = candidates[index];
    if (!page || !trigger || !input) return;
    insertPill(trigger, { title: page.title, uuid: page.uuid });
    trigger = null;
    sync();
    input.focus();
  }

  function lineBreak() {
    if (!document.execCommand('insertLineBreak')) {
      const selection = document.getSelection();
      const range = selection?.rangeCount ? selection.getRangeAt(0) : null;
      if (!range || !input) return;
      range.deleteContents();
      const br = document.createElement('br');
      range.insertNode(br);
      if (!br.nextSibling) br.after(document.createElement('br'));
      range.setStartAfter(br);
      range.collapse(true);
      selection!.removeAllRanges();
      selection!.addRange(range);
    }
    sync();
  }

  /** Paste and drop bring plain text only. */
  function insertPlain(value: string) {
    if (!value) return;
    document.execCommand('insertText', false, value);
    sync();
    updateTrigger();
  }

  /** A waiting message by its text, or by its first context entry when it has none. */
  function queuedLabel(message: QueuedMessage): string {
    const label = plainText(message.text).trim();
    if (label) return label;
    const first = message.context[0];
    return first ? (first.comment ?? first.quote ?? first.title) : '';
  }

  async function send() {
    if (disabled || !canSend(text, context.length + attachments.length) || sending) return;
    sending = true;
    const sent = text;
    const ctx = context;
    const files = attachments;
    try {
      const ok = await onSend(sent, ctx, files);
      if (ok) {
        setField('');
        // Only what was sent: a file attached while sending stays.
        attachments = attachments.filter((a) => !files.includes(a));
        attachProblem = null;
        // Only what was sent: an entry added while sending stays.
        const sentKeys = new Set(ctx.map(contextKey));
        for (const key of sentKeys) agentContext.remove(key);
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
    setField(draft.text);
    agentContext.restore(draft.context);
    attachments = [...draft.attachments, ...attachments];
    if (input) {
      input.focus();
      caretToEnd(input);
    }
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
        chooseMention(selected);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        trigger = null;
        return;
      }
    }
    const key = composerKey(e);
    if (key === 'send') {
      e.preventDefault();
      void send();
    } else if (key === 'newline') {
      e.preventDefault();
      lineBreak();
    }
  }

  function onBeforeInput(e: InputEvent) {
    if (!input) return;
    if (e.inputType === 'deleteContentBackward') {
      // A pill goes whole, the same on keyboards that send no Backspace keydown.
      const pill = pillBeforeCaret(input);
      if (!pill) return;
      e.preventDefault();
      pill.remove();
      sync();
      updateTrigger();
    } else if (e.inputType === 'insertParagraph') {
      // Enter from a keyboard that sent no keydown for it (some Android ones).
      e.preventDefault();
      if (popupOpen) chooseMention(selected);
      else void send();
    } else if (e.inputType === 'insertFromDrop') {
      e.preventDefault();
    }
  }
</script>

<div
  class="composer"
  data-testid="agent-composer"
  bind:this={root}
  role="group"
  aria-label="Message"
  ondragover={(e) => {
    if (e.dataTransfer?.types.includes('Files')) e.preventDefault();
  }}
  ondrop={(e) => {
    const files = filesOf(e.dataTransfer);
    if (files.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    attachFiles(files);
  }}
>
  {#if queued.length > 0}
    <ol class="queued" aria-label="Messages waiting for the agent" data-testid="agent-queued">
      {#each queued as message (message.id)}
        <li class="queued-item" data-testid="agent-queued-item">
          <Clock size={12} aria-hidden="true" />
          <span class="queued-text" title={queuedLabel(message)}>
            {#if message.text.trim()}<MessageText text={message.text} />{:else}{queuedLabel(message)}{/if}
          </span>
          <button
            class="chip-remove"
            data-testid="agent-queued-remove"
            aria-label="Do not send: {queuedLabel(message)}"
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
    <ul class="chips" aria-label="Context" data-testid="agent-context">
      {#each context as ref (contextKey(ref))}
        {@const label = ref.quote === undefined ? ref.title : `“${quotePreview(ref.quote)}”`}
        {@const source = ref.quote === undefined ? '' : ref.path ? ref.title : 'Agent chat'}
        <li
          class="chip"
          class:quote={ref.quote !== undefined}
          data-testid="agent-context-chip"
          data-page={ref.path}
          data-kind={ref.quote === undefined ? 'object' : 'quote'}
        >
          <span class="chip-label" title={ref.quote ?? ref.title}>{label}</span>
          {#if source}<span class="chip-source" title={source}>{source}</span>{/if}
          {#if ref.comment}<span class="chip-comment" title={ref.comment} data-testid="agent-context-comment">{quotePreview(ref.comment, 30)}</span>{/if}
          <button
            class="chip-remove"
            data-testid="agent-context-remove"
            aria-label="Remove {ref.quote === undefined ? ref.title : `the quote from ${source}`} from the context"
            onclick={() => agentContext.remove(contextKey(ref))}
          >
            <X size={11} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if attachments.length > 0}
    <ul class="chips" aria-label="Attachments" data-testid="agent-attachments">
      {#each attachments as file (file.id)}
        <li class="chip file" data-testid="agent-attachment-chip" data-name={file.name}>
          {#if file.preview}
            <img class="thumb" src={file.preview} alt="" data-testid="agent-attachment-thumb" />
          {:else}
            <FileText size={12} aria-hidden="true" />
          {/if}
          <span class="chip-label" title={file.name}>{file.name}</span>
          <span class="chip-source">{formatSize(file.size)}</span>
          <button class="chip-remove" data-testid="agent-attachment-remove" aria-label="Remove {file.name}" onclick={() => removeAttachment(file.id)}>
            <X size={11} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if attachProblem}
    <p class="attach-problem" role="status" data-testid="agent-attachment-problem">{attachProblem}</p>
  {/if}

  <div class="field" class:disabled>
    {#if popupOpen}
      <ul class="mentions" role="listbox" aria-label="Pages to mention" data-testid="agent-mentions">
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
    <div
      bind:this={input}
      class="input"
      contenteditable="true"
      role="textbox"
      tabindex="0"
      aria-multiline="true"
      aria-label="Message to the agent"
      data-placeholder="Ask the agent… (@ names a page)"
      data-testid="agent-input"
      aria-disabled={disabled}
      oninput={(e) => {
        sync(e instanceof InputEvent && e.isComposing);
        updateTrigger();
      }}
      onbeforeinput={onBeforeInput}
      onkeydown={onKeydown}
      onkeyup={(e) => {
        if (e.key.startsWith('Arrow') && !popupOpen) updateTrigger();
      }}
      onclick={updateTrigger}
      onpaste={(e) => {
        e.preventDefault();
        // Files become attachments; anything else is pasted as plain text.
        const pasted = classifyComposerPaste(e.clipboardData);
        if (pasted.kind === 'files') attachFiles(pasted.files);
        else if (pasted.kind === 'paths') void attachPaths(pasted.paths);
        else if (pasted.kind === 'clipboard') void pasteFromClipboard(pasted.text);
        else insertPlain(pasted.text);
      }}
      ondrop={(e) => {
        e.preventDefault();
        const files = filesOf(e.dataTransfer);
        if (files.length > 0) {
          e.stopPropagation();
          attachFiles(files);
        } else insertPlain(e.dataTransfer?.getData('text/plain') ?? '');
      }}
      onblur={() => (trigger = null)}
    ></div>
    <input
      bind:this={picker}
      class="picker"
      type="file"
      multiple
      tabindex="-1"
      aria-hidden="true"
      data-testid="agent-attach-input"
      onchange={() => {
        attachFiles(Array.from(picker?.files ?? []));
        if (picker) picker.value = '';
      }}
    />
    <button class="action attach" data-testid="agent-attach" aria-label="Attach files" title="Attach files" onclick={() => picker?.click()}>
      <Paperclip size={14} />
    </button>
    {#if working}
      <button class="action cancel" data-testid="agent-cancel" aria-label="Cancel the agent's turn" title="Cancel" onclick={cancel}>
        <Square size={12} fill="currentColor" />
      </button>
    {/if}
    <button
      class="action send"
      data-testid="agent-send"
      aria-label={disabled ? 'The agent is initializing' : working ? 'Send when the agent is done' : 'Send'}
      title={disabled ? 'The agent is initializing' : working ? 'Send when the agent is done (Enter)' : 'Send (Enter)'}
      disabled={disabled || !canSend(text, context.length + attachments.length) || sending}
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

  .chip.quote .chip-label {
    font-style: italic;
  }

  .chip-source {
    flex-shrink: 1;
    min-width: 0;
    max-width: 8rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    opacity: 0.7;
  }

  .chip-comment {
    flex-shrink: 1;
    min-width: 0;
    max-width: 8rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding-left: 0.35rem;
    border-left: 1px solid currentColor;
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

  .field.disabled {
    opacity: 0.65;
  }

  .field:focus-within {
    border-color: color-mix(in srgb, var(--primary) 60%, var(--border));
  }

  .input {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    max-height: 50vh;
    overflow-x: hidden;
    overflow-y: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    padding: 0.3rem 0;
    color: var(--fg);
    font-size: 0.8125rem;
    line-height: 1.4;
    cursor: text;
  }

  .input:focus,
  .input:focus-visible {
    outline: none;
  }

  .input:empty::before {
    content: attr(data-placeholder);
    color: var(--muted-foreground);
    pointer-events: none;
  }

  .input :global(.mention-pill),
  .queued-text :global(.mention-pill) {
    padding: 0 0.35em;
    border-radius: 999px;
    background: color-mix(in srgb, var(--primary) 22%, transparent);
    color: var(--fg);
    font-weight: 500;
    white-space: nowrap;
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

  .action.attach {
    background: transparent;
    color: var(--muted-foreground);
  }

  .action.attach:hover {
    background: var(--accent-hover);
    color: var(--fg);
  }

  .picker {
    display: none;
  }

  .chip.file {
    gap: 0.3rem;
    padding-left: 0.3rem;
  }

  .thumb {
    width: 1.4rem;
    height: 1.4rem;
    flex-shrink: 0;
    border-radius: calc(var(--radius) / 2);
    object-fit: cover;
  }

  .attach-problem {
    margin: 0;
    font-size: 0.72rem;
    color: #ef4444;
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
