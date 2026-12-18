<script lang="ts">
  /**
   * A choice among many values that the person can filter by typing (an
   * agent's models: up to hundreds). shadcn-svelte's combobox: a popover
   * holding a command list. Short lists use `OptionSelect` instead.
   */
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import * as Command from '#lib/components/ui/command/index.js';
  import * as Popover from '#lib/components/ui/popover/index.js';
  import { cn } from '#lib/utils.js';
  import { filterOptions, type ChoiceOption } from './choices';

  /** The most options rendered at once; typing narrows the rest down. */
  const SHOWN = 200;

  let {
    value,
    options,
    onChange,
    label,
    disabled = false,
    testid,
    class: className,
  }: {
    value: string;
    options: ChoiceOption[];
    onChange: (value: string) => void;
    /** Accessible name of the trigger and placeholder of the filter. */
    label: string;
    disabled?: boolean;
    /** `data-testid` of the trigger; the filter gets `<testid>-filter`, options `<testid>-option`. */
    testid?: string;
    class?: string;
  } = $props();

  let open = $state(false);
  let query = $state('');
  let current = $derived(options.find((o) => o.value === value) ?? null);
  let matches = $derived(filterOptions(options, query));
  let shown = $derived(matches.slice(0, SHOWN));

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
      'choice-trigger flex h-8 w-full min-w-0 items-center justify-between gap-1 rounded-md border border-input bg-background px-2 text-sm disabled:opacity-50',
      className,
    )}
    data-testid={testid}
    data-value={value}
    aria-label={label}
    title={current ? `${label}: ${current.label}` : label}
  >
    <span class="truncate">{current?.label ?? value}</span>
    <ChevronsUpDown class="size-3.5 shrink-0 opacity-50" />
  </Popover.Trigger>
  <Popover.Content class="w-[min(24rem,calc(100vw-16px))] p-0" align="start">
    <Command.Root shouldFilter={false}>
      <Command.Input placeholder={`Find a ${label.toLowerCase()}…`} bind:value={query} data-testid={testid ? `${testid}-filter` : undefined} />
      <Command.List class="max-h-[min(20rem,50vh)]">
        <Command.Empty>Nothing matches.</Command.Empty>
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
          <p class="px-2 py-1.5 text-xs text-muted-foreground" data-testid={testid ? `${testid}-more` : undefined}>
            {matches.length - shown.length} more: type to narrow down.
          </p>
        {/if}
      </Command.List>
    </Command.Root>
  </Popover.Content>
</Popover.Root>
