<script lang="ts" module>
  export interface SelectOption {
    value: string;
    label: string;
    /** A second, quieter line under the label (a path, a note). */
    hint?: string;
    disabled?: boolean;
  }
</script>

<script lang="ts">
  /**
   * The app's dropdown: shadcn-svelte's Select (`#lib/components/ui/select`)
   * fed from a list of options. Use it in place of a native `<select>`; the
   * keyboard works as with one (arrows, Enter, Escape, typing a label).
   */
  import * as Select from '#lib/components/ui/select/index.js';
  import { cn } from '#lib/utils.js';

  let {
    value,
    options,
    onChange,
    onOpen,
    label,
    title,
    placeholder = 'Choose…',
    disabled = false,
    testid,
    size = 'default',
    id,
    class: className,
  }: {
    value: string | null;
    options: SelectOption[];
    onChange: (value: string) => void;
    /** Called as the list opens, to refresh what it offers. */
    onOpen?: () => void;
    /** Accessible name of the trigger. */
    label: string;
    title?: string;
    placeholder?: string;
    disabled?: boolean;
    /** `data-testid` of the trigger; options get `<testid>-option`. */
    testid?: string;
    size?: 'sm' | 'default';
    id?: string;
    class?: string;
  } = $props();

  let current = $derived(options.find((o) => o.value === value) ?? null);
  let items = $derived(options.map(({ value, label, disabled }) => ({ value, label, disabled })));
</script>

<Select.Root
  type="single"
  value={value ?? ''}
  {items}
  {disabled}
  onValueChange={(v) => {
    if (v !== '' && v !== value) onChange(v);
  }}
  onOpenChange={(open) => {
    if (open) onOpen?.();
  }}
>
  <Select.Trigger
    {id}
    {size}
    class={cn('option-select w-full min-w-0 bg-background', className)}
    data-testid={testid}
    data-value={value ?? ''}
    aria-label={label}
    title={title ?? current?.label ?? label}
  >
    <span data-slot="select-value" class={cn('truncate', !current && 'text-muted-foreground')}>
      {current?.label ?? placeholder}
    </span>
  </Select.Trigger>
  <Select.Content class="max-w-[min(28rem,calc(100vw-16px))]">
    {#each options as option (option.value)}
      <Select.Item
        value={option.value}
        label={option.label}
        disabled={option.disabled}
        data-testid={testid ? `${testid}-option` : undefined}
        data-value={option.value}
      >
        <span class="flex min-w-0 flex-col">
          <span class="truncate">{option.label}</span>
          {#if option.hint}<span class="text-muted-foreground truncate text-xs">{option.hint}</span>{/if}
        </span>
      </Select.Item>
    {/each}
  </Select.Content>
</Select.Root>

<style>
  /* Finger-sized on touch screens; same media pair as app.css. */
  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    :global(.option-select) {
      height: 44px !important;
      font-size: 0.9375rem;
    }
    :global([data-slot='select-item']) {
      padding-top: 0.6rem;
      padding-bottom: 0.6rem;
    }
  }
</style>
