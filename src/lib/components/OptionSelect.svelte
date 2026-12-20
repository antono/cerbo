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
  let open = $state(false);

  /*
   * A tap on an option. On a touch screen bits-ui selects an option only on
   * the click that follows the finger's release, but its pointerdown handler
   * cancels the press, and WebKitGTK (Linux phones) then sends no click: the
   * tap did nothing. A tap whose click has not come within TAP_CLICK_MS
   * selects the option here. Where the click comes (Android) the list is
   * closed by then, and this does nothing.
   */
  const TAP_CLICK_MS = 400;
  let press: { x: number; y: number } | null = null;
  let tapTimer: ReturnType<typeof setTimeout> | undefined;

  function onItemPointerDown(e: PointerEvent) {
    press = e.pointerType === 'touch' ? { x: e.clientX, y: e.clientY } : null;
  }

  function onItemPointerUp(e: PointerEvent, option: SelectOption) {
    const start = press;
    press = null;
    if (e.pointerType !== 'touch' || !start || option.disabled) return;
    // A finger that moved scrolled the list; that is no choice.
    if (Math.hypot(e.clientX - start.x, e.clientY - start.y) > 10) return;
    clearTimeout(tapTimer);
    tapTimer = setTimeout(() => {
      if (!open) return;
      open = false;
      if (option.value !== value) onChange(option.value);
    }, TAP_CLICK_MS);
  }

  $effect(() => () => clearTimeout(tapTimer));
  let items = $derived(options.map(({ value, label, disabled }) => ({ value, label, disabled })));
</script>

<Select.Root
  bind:open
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
        onpointerdown={onItemPointerDown}
        onpointerup={(e: PointerEvent) => onItemPointerUp(e, option)}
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
