<script lang="ts">
  /**
   * Choose the object of a new object card (spec `canvas-editor`, "Adding
   * cards"): a search over the vault's objects with the same index and order
   * as the editor's link picker (`link-picker.ts`: titles starting with the
   * query first, at most 50 shown), in shadcn-svelte's command list inside a
   * dialog whose Cancel button stays reachable on a phone.
   */
  import * as Command from '#lib/components/ui/command/index.js';
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import { Button } from '#lib/components/ui/button/index.js';
  import { app } from '../../stores.svelte';
  import { rowIcon, rowTypeLabel } from '../../object-icons';
  import { buildLinkIndex, searchLinkIndex, type LinkCandidate } from '../../link-picker';

  let {
    exclude,
    onPick,
    onCancel,
  }: {
    /** The canvas itself, which is not offered. */
    exclude: string;
    onPick: (object: LinkCandidate) => void;
    onCancel: () => void;
  } = $props();

  let query = $state('');
  const index = $derived.by(() => {
    const paths = new Map(app.pages.map((p) => [p.uuid, p.virtualPath]));
    // Views are not objects of the board; neither is the canvas itself.
    const objects = app.vaultObjects.filter((o) => o.objectType !== 'View' && o.uuid !== exclude);
    return buildLinkIndex(objects, (uuid) => paths.get(uuid));
  });
  const results = $derived(searchLinkIndex(index, query.trim()));
</script>

<Dialog.Root open onOpenChange={(open) => !open && onCancel()}>
  <Dialog.Content data-testid="canvas-object-picker" class="canvas-dialog gap-3 p-4" showCloseButton={false}>
    <div class="picker-body" data-testid="canvas-object-picker-body">
      <Dialog.Header>
        <Dialog.Title>Add an object</Dialog.Title>
        <Dialog.Description>Choose the note or object the card shows.</Dialog.Description>
      </Dialog.Header>
      <Command.Root shouldFilter={false} class="rounded-md border">
        <Command.Input placeholder="Search objects…" bind:value={query} data-testid="canvas-object-search" />
        <Command.List class="max-h-[min(20rem,45dvh)]">
          <Command.Empty>Nothing matches.</Command.Empty>
          {#each results as o (o.uuid)}
            {@const Icon = rowIcon(o)}
            <Command.Item
              value={o.uuid}
              onSelect={() => onPick(o)}
              data-testid="canvas-object-option"
              data-uuid={o.uuid}
            >
              <Icon class="size-4 shrink-0 opacity-70" aria-label={rowTypeLabel(o)} />
              <span class="flex min-w-0 flex-col">
                <span class="truncate">{o.title || 'Untitled'}</span>
                {#if o.virtualPath}<span class="truncate text-xs text-muted-foreground">{o.virtualPath}</span>{/if}
              </span>
            </Command.Item>
          {/each}
        </Command.List>
      </Command.Root>
      <Dialog.Footer>
        <Button variant="outline" data-testid="canvas-object-picker-cancel" onclick={onCancel}>Cancel</Button>
      </Dialog.Footer>
    </div>
  </Dialog.Content>
</Dialog.Root>

<style>
  .picker-body {
    display: grid;
    gap: 0.75rem;
  }
</style>
