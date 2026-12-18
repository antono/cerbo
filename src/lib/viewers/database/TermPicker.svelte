<script lang="ts">
  /**
   * A class or property of the vault's ontologies to pick by typing (spec
   * `database-editing`, "Column meaning in the column dialog"): shadcn-svelte's
   * combobox, a popover holding a command list, that also takes a prefixed name
   * or `<IRI>` typed in full when the vocabulary does not list it.
   */
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import * as Command from '#lib/components/ui/command/index.js';
  import * as Popover from '#lib/components/ui/popover/index.js';
  import { cn } from '#lib/utils.js';
  import { filterOptions } from '../../agent/choices';
  import type { TermOption } from './vocabulary';

  /** The most options rendered at once; typing narrows the rest down. */
  const SHOWN = 100;

  let {
    value,
    options,
    onChange,
    label,
    placeholder = 'None',
    loading = false,
    disabled = false,
    testid,
    class: className,
  }: {
    /** The name stored, or '' for none. */
    value: string;
    options: TermOption[];
    onChange: (value: string) => void;
    /** Accessible name of the trigger. */
    label: string;
    placeholder?: string;
    /** The vocabulary is still being read. */
    loading?: boolean;
    disabled?: boolean;
    /** `data-testid` of the trigger; filter `<testid>-filter`, options `<testid>-option`, typed name `<testid>-custom`, clear `<testid>-clear`. */
    testid?: string;
    class?: string;
  } = $props();

  let open = $state(false);
  let query = $state('');
  const matches = $derived(filterOptions(options, query));
  const shown = $derived(matches.slice(0, SHOWN));
  const typed = $derived(query.trim());
  const offerTyped = $derived(typed !== '' && !options.some((o) => o.value === typed));

  function pick(v: string) {
    open = false;
    query = '';
    if (v !== value) onChange(v);
  }
</script>

<Popover.Root bind:open onOpenChange={(o) => !o && (query = '')}>
  <Popover.Trigger
    {disabled}
    class={cn(
      'flex h-9 w-full min-w-0 items-center justify-between gap-1 rounded-md border border-input bg-background px-2 text-sm disabled:opacity-50',
      className,
    )}
    data-testid={testid}
    data-value={value}
    aria-label="{label}: {value || placeholder}"
    title={label}
  >
    <span class="truncate" class:text-muted-foreground={value === ''}>{value || placeholder}</span>
    <ChevronsUpDown class="size-3.5 shrink-0 opacity-50" />
  </Popover.Trigger>
  <Popover.Content class="z-[6000] w-[min(24rem,calc(100vw-16px))] p-0" align="start">
    <Command.Root shouldFilter={false}>
      <Command.Input
        placeholder={`Find or type a ${label.toLowerCase()}…`}
        bind:value={query}
        data-testid={testid ? `${testid}-filter` : undefined}
      />
      <Command.List class="max-h-[min(18rem,45vh)]">
        {#if loading}
          <p class="px-2 py-1.5 text-xs text-muted-foreground">Reading the vault's ontologies…</p>
        {:else if matches.length === 0 && !offerTyped}
          <Command.Empty>Nothing matches.</Command.Empty>
        {/if}
        {#if value !== ''}
          <Command.Item value=":none" onSelect={() => pick('')} data-testid={testid ? `${testid}-clear` : undefined}>
            <span class="text-muted-foreground">None</span>
          </Command.Item>
        {/if}
        {#if offerTyped}
          <Command.Item value={`:typed:${typed}`} onSelect={() => pick(typed)} data-testid={testid ? `${testid}-custom` : undefined}>
            <span class="truncate">Use “{typed}”</span>
          </Command.Item>
        {/if}
        {#each shown as o (o.value)}
          <Command.Item
            value={o.value}
            onSelect={() => pick(o.value)}
            data-testid={testid ? `${testid}-option` : undefined}
            data-value={o.value}
            data-checked={o.value === value}
          >
            <span class="flex min-w-0 flex-col">
              <span class="truncate">{o.label}</span>
              {#if o.hint}<span class="truncate text-xs text-muted-foreground">{o.hint}</span>{/if}
            </span>
          </Command.Item>
        {/each}
        {#if matches.length > shown.length}
          <p class="px-2 py-1.5 text-xs text-muted-foreground">{matches.length - shown.length} more: type to narrow down.</p>
        {/if}
      </Command.List>
    </Command.Root>
  </Popover.Content>
</Popover.Root>
