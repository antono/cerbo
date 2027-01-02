<script lang="ts">
  /**
   * The canvas editor's text prompt: a text card's Markdown, a link card's
   * address or an edge's label (spec `canvas-editor`). A dialog on every
   * window size, so on a phone the text is typed above the keyboard and the
   * buttons stay reachable (the dialog scrolls when it is taller than the
   * screen). Ctrl+Enter, or Enter in a one-line field, saves.
   */
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import { Button } from '#lib/components/ui/button/index.js';
  import { Input } from '#lib/components/ui/input/index.js';
  import { Textarea } from '#lib/components/ui/textarea/index.js';

  let {
    title,
    description,
    label,
    value,
    multiline = false,
    placeholder = '',
    saveLabel = 'Save',
    allowEmpty = true,
    error = null,
    testid,
    onSave,
    onCancel,
    onDraft,
  }: {
    title: string;
    description?: string;
    /** Accessible name of the field. */
    label: string;
    /** The text it starts with. */
    value: string;
    multiline?: boolean;
    placeholder?: string;
    saveLabel?: string;
    /** Whether Save works with nothing typed. */
    allowEmpty?: boolean;
    /** Why the last value was refused, shown under the field. */
    error?: string | null;
    /** `data-testid` of the dialog; field `<testid>-input`, buttons `<testid>-save` and `<testid>-cancel`. */
    testid: string;
    onSave: (value: string) => void;
    onCancel: () => void;
    /** Whether something is typed that would be lost; false once the dialog is gone. */
    onDraft?: (changed: boolean) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let draft = $state(value);
  // svelte-ignore state_referenced_locally
  const start = value;
  $effect(() => onDraft?.(draft !== start));
  $effect(() => () => onDraft?.(false));
  let textEl = $state<HTMLTextAreaElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);
  const canSave = $derived(allowEmpty || draft.trim() !== '');

  function save() {
    if (canSave) onSave(draft);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey || !multiline)) {
      e.preventDefault();
      save();
    }
  }
</script>

<Dialog.Root open onOpenChange={(open) => !open && onCancel()}>
  <Dialog.Content
    data-testid={testid}
    class="canvas-dialog"
    onOpenAutoFocus={(e) => {
      e.preventDefault();
      if (multiline) textEl?.focus();
      else inputEl?.select();
    }}
  >
    <div class="canvas-dialog-body" data-testid="{testid}-body">
      <Dialog.Header>
        <Dialog.Title>{title}</Dialog.Title>
        {#if description}<Dialog.Description>{description}</Dialog.Description>{/if}
      </Dialog.Header>
      {#if multiline}
        <Textarea
          bind:ref={textEl}
          bind:value={draft}
          aria-label={label}
          {placeholder}
          rows={6}
          class="canvas-dialog-text"
          data-testid="{testid}-input"
          onkeydown={onKeydown}
        />
      {:else}
        <Input
          bind:ref={inputEl}
          bind:value={draft}
          aria-label={label}
          {placeholder}
          autocomplete="off"
          spellcheck="false"
          data-testid="{testid}-input"
          onkeydown={onKeydown}
        />
      {/if}
      {#if error}<p class="error" role="alert" data-testid="{testid}-error">{error}</p>{/if}
      <Dialog.Footer>
        <Button variant="outline" data-testid="{testid}-cancel" onclick={onCancel}>Cancel</Button>
        <Button data-testid="{testid}-save" disabled={!canSave} onclick={save}>{saveLabel}</Button>
      </Dialog.Footer>
    </div>
  </Dialog.Content>
</Dialog.Root>

<style>
  /* Taller than the screen (large system text, a short phone screen): the
     dialog scrolls, so its buttons stay reachable. */
  :global(.canvas-dialog) {
    max-height: calc(100dvh - 2rem);
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .canvas-dialog-body {
    display: grid;
    gap: 1rem;
  }

  :global(.canvas-dialog-text) {
    min-height: 8rem;
    max-height: 50dvh;
    resize: vertical;
    font-family: ui-monospace, monospace;
  }

  .error {
    margin: 0;
    color: var(--color-destructive);
    font-size: 0.85rem;
  }
</style>
