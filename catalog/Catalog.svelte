<script lang="ts">
  /**
   * The design system's showcase: the main widgets and patterns, grouped by
   * tabs, in both themes. It reuses the app's real components and tokens, so
   * what shows here is what the app draws. Add a section when a pattern
   * settles, and a tab when a group grows.
   */
  import { Button } from '#lib/components/ui/button/index.js';
  import { Badge } from '#lib/components/ui/badge/index.js';
  import { Input } from '#lib/components/ui/input/index.js';
  import { Textarea } from '#lib/components/ui/textarea/index.js';
  import { Switch } from '#lib/components/ui/switch/index.js';
  import { Toggle } from '#lib/components/ui/toggle/index.js';
  import { Progress } from '#lib/components/ui/progress/index.js';
  import { Spinner } from '#lib/components/ui/spinner/index.js';
  import { Separator } from '#lib/components/ui/separator/index.js';
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import * as Select from '#lib/components/ui/select/index.js';
  import * as Popover from '#lib/components/ui/popover/index.js';
  import * as Command from '#lib/components/ui/command/index.js';
  import * as Collapsible from '#lib/components/ui/collapsible/index.js';
  import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
  import * as InputGroup from '#lib/components/ui/input-group/index.js';
  import OptionSelect from '#lib/components/OptionSelect.svelte';
  import ConflictDiff from '#lib/ConflictDiff.svelte';
  import TemporaryBar from '#lib/TemporaryBar.svelte';
  import TemporarySection from '#lib/TemporarySection.svelte';
  import TemporaryQuitList from '#lib/TemporaryQuitList.svelte';
  import type { UnsavedTemporary } from '#lib/temporary.js';
  import ObjectRow from '#lib/ObjectRow.svelte';
  import ContextSummary from '#lib/agent/ContextSummary.svelte';
  import type { UsageReport } from '#lib/agent/types.js';
  import { icons } from './icons';
  import logo from '../src-tauri/icons/logo.svg';
  import favicon from '../src/favicon.svg';
  import appIcon from '../src-tauri/icons/icon.png';
  import smallIcon from '../src-tauri/icons/32x32.png';
  import productShot from '../docs/images/cerbo-desktop.png';

  // The app's dark mode is the `.dark` class on <html>; `.light` pins the light
  // tokens when the system prefers dark. More themes can join this list later.
  const THEME_KEY = 'cerbo-design-theme';
  let theme = $state<'light' | 'dark'>(
    (localStorage.getItem(THEME_KEY) as 'light' | 'dark' | null) ??
      (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'),
  );
  $effect(() => {
    document.documentElement.classList.toggle('dark', theme === 'dark');
    document.documentElement.classList.toggle('light', theme === 'light');
    localStorage.setItem(THEME_KEY, theme);
  });

  const groups = [
    { id: 'buttons', label: 'Buttons & badges' },
    { id: 'fields', label: 'Fields' },
    { id: 'dropdowns', label: 'Dropdowns' },
    { id: 'feedback', label: 'Feedback' },
    { id: 'dialog', label: 'Dialog' },
    { id: 'conflict', label: 'Conflict diff' },
    { id: 'temporary', label: 'Temporary' },
    { id: 'history', label: 'History & trash' },
    { id: 'brand', label: 'Brand' },
    { id: 'icons', label: 'Icons' },
  ] as const;
  // The open tab lives in the URL hash, so a reload keeps it.
  let group = $state<(typeof groups)[number]['id']>(
    groups.find((g) => `#${g.id}` === location.hash)?.id ?? 'buttons',
  );
  $effect(() => {
    history.replaceState(null, '', `#${group}`);
  });

  // Context window (change `agent-context-pill`): Agilo's estimated parts and
  // an agent that reports only the total, nearly full.
  const demoUsage: UsageReport = {
    used: 74_000,
    size: 200_000,
    spent: 137_000,
    cost_micro_usd: 137_000,
    estimated: true,
    parts: [
      { label: 'System prompt', tokens: 1_370 },
      { label: 'Tools', tokens: 60_000 },
      { label: 'Conversation', tokens: 12_630 },
    ],
  };
  const demoUsageFull: UsageReport = { used: 185_000, size: 200_000, cost_micro_usd: 140_000 };

  const vaults = [
    { value: 'notes', label: 'Notes', hint: '~/notes.cerbo' },
    { value: 'work', label: 'Work', hint: '~/work.cerbo' },
    { value: 'old', label: 'Old vault', disabled: true },
  ];
  /** A text conflict of a stopped sync, as `git_conflicts` gives it. */
  // Temporary objects (spec `temporary-objects`).
  const sampleTemporary = [
    { uuid: 't1', title: 'Q4 report', objectType: 'Note', virtualPath: null },
    { uuid: 't2', title: 'Costs by team', objectType: 'Database', virtualPath: null },
    { uuid: 't3', title: 'How the 137 pages link to each other', objectType: 'Canvas', virtualPath: null },
  ];
  let temporaryAction = $state('');
  let quitRows = $state<UnsavedTemporary[]>([
    { ...sampleTemporary[0], vaultId: 'v', vaultName: null, saved: true, error: null },
    { ...sampleTemporary[1], vaultId: 'v', vaultName: null, saved: false, error: null },
    { ...sampleTemporary[2], vaultId: 'w', vaultName: 'Work', saved: false, error: 'The vault folder is read-only.' },
  ]);

  const sampleConflict = {
    object: '00000000-0000-4000-8000-000000000137',
    title: 'Berlin trip',
    kind: 'text' as const,
    files: [],
    local: '',
    remote: '',
    merged: [
      '# Berlin trip',
      '',
      'Notes for the trip in May.',
      '',
      '<<<<<<< local',
      'We leave on Friday morning and come back on Monday.',
      '=======',
      'We leave on Thursday evening and come back on Monday.',
      '>>>>>>> remote',
      '',
      '## Places',
      '',
      '- Museum Island',
      '- Tempelhofer Feld',
      '- Mauerpark',
      '- Tiergarten',
      '- Kreuzberg',
      '- Prenzlauer Berg',
      '- Teufelsberg',
      '',
      '## Budget',
      '',
      '<<<<<<< local',
      'About 137 euro a day.',
      '=======',
      'About 137 euro a day, without the hotel.',
      'The hotel is paid already.',
      '>>>>>>> remote',
      '',
    ].join('\n'),
  };
  let conflictResult = $state('');

  let picked = $state('notes');
  let chosen = $state('notes');

  // The whole Lucide palette is here; draw a first slice and let the filter
  // narrow it, so the page stays light.
  const ICON_LIMIT = 240;
  let iconFilter = $state('');
  const matchingIcons = $derived(
    Object.entries(icons).filter(([name]) => name.toLowerCase().includes(iconFilter.trim().toLowerCase())),
  );
</script>

<svelte:head><title>Cerbo design system</title></svelte:head>

<div class="h-screen overflow-y-auto">
  <div class="mx-auto flex min-h-full max-w-3xl flex-col gap-6 px-6 py-8">
    <header class="flex items-center justify-between gap-4">
      <h1 class="text-xl font-semibold">Cerbo design system</h1>
      <div class="flex rounded-md border border-border p-0.5 text-sm" role="group" aria-label="Theme">
        {#each ['light', 'dark'] as const as name}
          <button
            type="button"
            class="rounded px-3 py-1 capitalize"
            class:bg-muted={theme === name}
            aria-pressed={theme === name}
            onclick={() => (theme = name)}
          >
            {name}
          </button>
        {/each}
      </div>
    </header>

    <nav class="flex flex-wrap gap-1 border-b border-border pb-2" role="tablist" aria-label="Component groups">
      {#each groups as g}
        <button
          type="button"
          role="tab"
          id="tab-{g.id}"
          aria-selected={group === g.id}
          aria-controls="panel-{g.id}"
          class="rounded-md px-3 py-1.5 text-sm"
          class:bg-muted={group === g.id}
          onclick={() => (group = g.id)}
        >
          {g.label}
        </button>
      {/each}
    </nav>

    {#if group === 'buttons'}
      <section id="panel-buttons" role="tabpanel" aria-labelledby="tab-buttons" class="flex flex-col gap-4">
        <h2 class="text-base font-semibold">Buttons</h2>
        <div class="flex flex-wrap items-center gap-3">
          <Button>Default</Button>
          <Button variant="secondary">Secondary</Button>
          <Button variant="outline">Outline</Button>
          <Button variant="ghost">Ghost</Button>
          <Button variant="destructive">Destructive</Button>
          <Button variant="link">Link</Button>
          <Button disabled>Disabled</Button>
        </div>
        <div class="flex flex-wrap items-center gap-3">
          <Button size="xs">Extra small</Button>
          <Button size="sm">Small</Button>
          <Button>Default</Button>
          <Button size="lg">Large</Button>
          <Button size="icon" aria-label="Icon">★</Button>
        </div>
        <Separator />
        <h2 class="text-base font-semibold">Badges</h2>
        <div class="flex flex-wrap items-center gap-3">
          <Badge>Default</Badge>
          <Badge variant="secondary">Secondary</Badge>
          <Badge variant="outline">Outline</Badge>
          <Badge variant="ghost">Ghost</Badge>
          <Badge variant="destructive">Destructive</Badge>
        </div>
      </section>
    {:else if group === 'fields'}
      <section id="panel-fields" role="tabpanel" aria-labelledby="tab-fields" class="flex flex-col gap-4">
        <h2 class="text-base font-semibold">Fields</h2>
        <div class="grid max-w-md gap-3">
          <Input placeholder="An input" />
          <Input placeholder="Invalid" aria-invalid="true" />
          <Input placeholder="Disabled" disabled />
          <Textarea placeholder="A textarea" rows={3} />
          <div class="flex items-center gap-6">
            <label class="flex items-center gap-2 text-sm"><Switch /> Off</label>
            <label class="flex items-center gap-2 text-sm"><Switch checked /> On</label>
            <Toggle pressed>Pressed</Toggle>
            <Toggle variant="outline">Outline</Toggle>
          </div>
          <InputGroup.Root>
            <InputGroup.Input placeholder="Search the vault…" />
            <InputGroup.Addon align="inline-end">
              <InputGroup.Button>⌘K</InputGroup.Button>
            </InputGroup.Addon>
          </InputGroup.Root>
        </div>
      </section>
    {:else if group === 'dropdowns'}
      <section id="panel-dropdowns" role="tabpanel" aria-labelledby="tab-dropdowns" class="flex flex-col gap-6">
        <h2 class="text-base font-semibold">Dropdowns</h2>
        <div class="flex flex-wrap items-start gap-6">
          <div class="grid w-64 gap-2">
            <span class="text-xs font-medium text-muted-foreground">OptionSelect</span>
            <OptionSelect label="Vault" value={picked} options={vaults} onChange={(v) => (picked = v)} />
          </div>

          <div class="grid w-56 gap-2">
            <span class="text-xs font-medium text-muted-foreground">Select</span>
            <Select.Root type="single" bind:value={chosen} items={vaults.map(({ value, label }) => ({ value, label }))}>
              <Select.Trigger aria-label="Choose a vault">
                <Select.Value placeholder="Choose…" />
              </Select.Trigger>
              <Select.Content>
                <Select.Group>
                  <Select.GroupHeading>Vaults</Select.GroupHeading>
                  {#each vaults as vault (vault.value)}
                    <Select.Item value={vault.value} label={vault.label} disabled={vault.disabled}>
                      {vault.label}
                    </Select.Item>
                  {/each}
                </Select.Group>
              </Select.Content>
            </Select.Root>
          </div>

          <div class="grid w-64 gap-2">
            <span class="text-xs font-medium text-muted-foreground">Popover</span>
            <Popover.Root>
              <Popover.Trigger class="h-8 rounded-md border border-border px-3 text-left text-sm">
                Open popover
              </Popover.Trigger>
              <Popover.Content>
                <Popover.Header>
                  <Popover.Title>Popover title</Popover.Title>
                  <Popover.Description>A short description of what this is.</Popover.Description>
                </Popover.Header>
              </Popover.Content>
            </Popover.Root>
          </div>
        </div>

        <div class="grid gap-2">
          <span class="text-xs font-medium text-muted-foreground">Command</span>
          <Command.Root class="h-56 max-w-sm border border-border">
            <Command.Input placeholder="Type a command…" />
            <Command.List>
              <Command.Empty>No results.</Command.Empty>
              <Command.Group heading="Vault">
                <Command.Item>New page</Command.Item>
                <Command.Item>New view</Command.Item>
                <Command.Item>Search</Command.Item>
              </Command.Group>
            </Command.List>
          </Command.Root>
        </div>

        <div class="grid gap-2">
          <span class="text-xs font-medium text-muted-foreground">Collapsible</span>
          <Collapsible.Root class="max-w-sm rounded-md border border-border p-3 text-sm">
            <Collapsible.Trigger>Show details</Collapsible.Trigger>
            <Collapsible.Content>
              <p class="pt-2 text-muted-foreground">Hidden until the trigger is pressed.</p>
            </Collapsible.Content>
          </Collapsible.Root>
        </div>

        <div class="grid gap-2">
          <span class="text-xs font-medium text-muted-foreground">Toggle group</span>
          <ToggleGroup.Root type="single" variant="outline" value="center">
            <ToggleGroup.Item value="left">Left</ToggleGroup.Item>
            <ToggleGroup.Item value="center">Center</ToggleGroup.Item>
            <ToggleGroup.Item value="right">Right</ToggleGroup.Item>
          </ToggleGroup.Root>
        </div>

        <div class="grid w-56 gap-2 pb-48">
          <span class="text-xs font-medium text-muted-foreground">Select, list open</span>
          <Select.Root type="single" bind:value={chosen} open items={vaults.map(({ value, label }) => ({ value, label }))}>
            <Select.Trigger aria-label="Choose a vault, open">
              <Select.Value placeholder="Choose…" />
            </Select.Trigger>
            <Select.Content>
              <Select.Group>
                <Select.GroupHeading>Vaults</Select.GroupHeading>
                {#each vaults as vault (vault.value)}
                  <Select.Item value={vault.value} label={vault.label} disabled={vault.disabled}>
                    {vault.label}
                  </Select.Item>
                {/each}
              </Select.Group>
            </Select.Content>
          </Select.Root>
        </div>
      </section>
    {:else if group === 'feedback'}
      <section id="panel-feedback" role="tabpanel" aria-labelledby="tab-feedback" class="flex flex-col gap-4">
        <h2 class="text-base font-semibold">Feedback</h2>
        <div class="grid max-w-md gap-3">
          <Progress value={25} />
          <Progress value={70} />
          <div class="flex items-center gap-3 text-sm text-muted-foreground">
            <Spinner /> Loading…
          </div>
        </div>
        <h2 class="text-base font-semibold">Context window</h2>
        <div class="flex flex-wrap items-start gap-4">
          <div class="w-[min(20rem,100%)] overflow-hidden rounded-xl border border-border bg-background shadow-lg">
            <ContextSummary usage={demoUsage} />
          </div>
          <div class="w-[min(20rem,100%)] overflow-hidden rounded-xl border border-border bg-background shadow-lg">
            <ContextSummary usage={demoUsageFull} />
          </div>
        </div>
      </section>
    {:else if group === 'dialog'}
      <section id="panel-dialog" role="tabpanel" aria-labelledby="tab-dialog" class="flex flex-col gap-4">
        <h2 class="text-base font-semibold">Dialog</h2>
        <div class="flex flex-wrap items-center gap-3">
          <Dialog.Root>
            <Dialog.Trigger class="rounded-md border border-border px-3 py-1.5 text-sm">Open dialog</Dialog.Trigger>
            <Dialog.Content>
              <Dialog.Header>
                <Dialog.Title>Dialog title</Dialog.Title>
                <Dialog.Description>The line under the title, in the muted color.</Dialog.Description>
              </Dialog.Header>
              <Input placeholder="A field inside the dialog" />
              <Dialog.Footer>
                <Button variant="outline">Cancel</Button>
                <Button>Save</Button>
              </Dialog.Footer>
            </Dialog.Content>
          </Dialog.Root>
        </div>

        <!-- The shared widget classes the app's own dialogs use. -->
        <div class="dialog-modal mx-0">
          <div class="header"><span class="title">Shared dialog widgets</span></div>
          <div class="body">
            <div class="field">
              <label class="field-label" for="widget-name">Name</label>
              <input id="widget-name" value="A value" />
            </div>
            <p class="hint">A hint under the fields.</p>
            <p class="error-msg">An error message.</p>
          </div>
          <div class="dialog-footer">
            <div class="shortcuts"><span><kbd>esc</kbd> to close</span></div>
            <div class="actions">
              <button type="button" class="secondary-btn">Cancel</button>
              <button type="button" class="primary-btn">Save</button>
            </div>
          </div>
        </div>

        <!-- A destructive confirmation: red text, not a saturated red fill. -->
        <div class="dialog-modal mx-0 max-w-md">
          <div class="header"><span class="title">Delete page?</span></div>
          <div class="body">
            <p class="m-0">
              “Lisbon trip” and its 3 backlinks will move to the vault's trash. You can restore it from there.
            </p>
          </div>
          <div class="dialog-footer">
            <div class="shortcuts"><span><kbd>esc</kbd> to close</span></div>
            <div class="actions">
              <button type="button" class="secondary-btn">Cancel</button>
              <button type="button" class="danger-btn">Delete</button>
            </div>
          </div>
        </div>
      </section>
    {:else if group === 'conflict'}
      <section id="panel-conflict" role="tabpanel" aria-labelledby="tab-conflict" class="flex flex-col gap-4">
        <h2 class="text-base font-semibold">Conflict diff</h2>
        <p class="text-sm text-muted-foreground">
          A text conflict of a stopped sync (<code>ConflictDiff</code>, in the Sync conflicts dialog): each disputed
          place is accepted, rejected or kept on both sides; decided places can be undone.
        </p>
        <div class="dialog-modal mx-0" style="max-width: 860px">
          <div class="header"><span class="title">Sync conflicts</span></div>
          <div class="body">
            <ConflictDiff conflict={sampleConflict} onresolve={(text) => (conflictResult = text)} />
            <ConflictDiff conflict={sampleConflict} disabled onresolve={() => {}} />
          </div>
        </div>
        {#if conflictResult}
          <pre class="rounded-md border border-border p-3 text-xs whitespace-pre-wrap">{conflictResult}</pre>
        {/if}
      </section>
    {:else if group === 'temporary'}
      <section id="panel-temporary" role="tabpanel" aria-labelledby="tab-temporary" class="flex flex-col gap-4">
        <h2 class="text-base font-semibold">Temporary objects</h2>
        <p class="text-sm text-muted-foreground">
          An object an agent made to show a detailed answer: it is drawn on <code>--temporary-bg</code> under a bar
          (<code>TemporaryBar</code>), listed in the sidebar's section (<code>TemporarySection</code>) and, when not
          saved, in the quit prompt (<code>TemporaryQuitList</code>).
        </p>
        <div class="overflow-hidden rounded-md border border-border" style="max-width: 860px">
          <TemporaryBar objectType="Note" onSave={() => (temporaryAction = 'Save to Vault')} onDiscard={() => (temporaryAction = 'Discard')} />
          <div class="p-6 text-sm" style="background: var(--temporary-bg); color: var(--fg)">
            <h3 class="mb-2 text-lg font-semibold">Q4 report</h3>
            <p>The page under the bar takes the temporary background, in the editor and in a viewer.</p>
          </div>
        </div>
        <div class="overflow-hidden rounded-md border border-border" style="max-width: 860px">
          <TemporaryBar objectType="Database" saving onSave={() => {}} onDiscard={() => {}} />
        </div>
        <div class="overflow-hidden rounded-md border border-border" style="max-width: 360px">
          <TemporaryBar objectType="Canvas" onSave={() => {}} onDiscard={() => {}} />
        </div>
        <h2 class="text-base font-semibold">Sidebar section</h2>
        <div class="rounded-md border border-border" style="width: 260px; background: var(--sidebar-bg)">
          <TemporarySection
            objects={sampleTemporary}
            activeUuid="t2"
            onOpen={(uuid) => (temporaryAction = `Open ${uuid}`)}
            onSave={(uuid) => (temporaryAction = `Save ${uuid}`)}
            onDiscard={(uuid) => (temporaryAction = `Discard ${uuid}`)}
          />
          <div class="p-3 text-sm text-muted-foreground">The tree follows here.</div>
        </div>
        <h2 class="text-base font-semibold">Quit prompt list</h2>
        <div style="max-width: 400px">
          <TemporaryQuitList
            objects={quitRows}
            onSave={(row) => (quitRows = quitRows.map((r) => (r.uuid === row.uuid ? { ...r, saved: true, error: null } : r)))}
          />
        </div>
        {#if temporaryAction}
          <pre class="rounded-md border border-border p-3 text-xs">{temporaryAction}</pre>
        {/if}
      </section>
    {:else if group === 'history'}
      <section id="panel-history" role="tabpanel" aria-labelledby="tab-history" class="flex flex-col gap-6">
        <div class="flex flex-col gap-2">
          <h2 class="text-base font-semibold">Uncommitted objects</h2>
          <p class="text-muted-foreground text-sm">
            The vault history lists changed objects with their type, title and what changed. Buttons wrap under the
            text on a narrow screen.
          </p>
          <ul class="m-0 max-w-3xl p-0">
            <ObjectRow kind="Note" title="Berlin trip" note="edited, renamed">
              <Button variant="outline" size="sm"><icons.Eye size={14} /> View diff</Button>
              <Button variant="outline" size="sm"><icons.Undo2 size={14} /> Discard changes</Button>
            </ObjectRow>
            <ObjectRow kind="Attachment" title="photo.png" note="created">
              <Button variant="outline" size="sm"><icons.Undo2 size={14} /> Discard changes</Button>
            </ObjectRow>
            <ObjectRow kind="Note" title="A draft that is already in the trash" note="created, trashed" />
            <ObjectRow kind="File" title="cerbo.toml" note="modified" path />
          </ul>
        </div>
        <div class="flex flex-col gap-2">
          <h2 class="text-base font-semibold">Objects of a commit</h2>
          <ul class="m-0 max-w-3xl p-0">
            <ObjectRow kind="Database" title="Tasks" note="created" onOpen={() => {}}>
              <Button variant="outline" size="sm"><icons.Eye size={14} /> Preview</Button>
            </ObjectRow>
            <ObjectRow kind="Note" title="A note that no longer exists" note="edited">
              <Button variant="outline" size="sm"><icons.Eye size={14} /> Preview</Button>
            </ObjectRow>
          </ul>
        </div>
        <div class="flex flex-col gap-2">
          <h2 class="text-base font-semibold">Trash</h2>
          <ul class="m-0 max-w-3xl p-0">
            <ObjectRow kind="Note" title="Old idea" note="deleted 5 min ago">
              <Button variant="outline" size="sm"><icons.RotateCcw size={14} /> Restore</Button>
            </ObjectRow>
            <ObjectRow kind="Note" title="Old idea" note="deleted 4 days ago">
              <span class="text-muted-foreground text-xs">older copy</span>
            </ObjectRow>
          </ul>
          <div class="flex gap-2">
            <Button variant="outline" size="sm"><icons.Trash2 size={14} /> Empty trash</Button>
            <Button variant="destructive" size="sm">Empty trash</Button>
          </div>
          <p class="text-muted-foreground text-sm">
            Discard changes and Empty trash ask first, in the dialog of the Dialog tab with a destructive primary
            button.
          </p>
        </div>
      </section>
    {:else if group === 'brand'}
      <section id="panel-brand" role="tabpanel" aria-labelledby="tab-brand" class="flex flex-col gap-6">
        <h2 class="text-base font-semibold">Logo</h2>
        <div class="flex flex-wrap items-end gap-8">
          <figure class="flex flex-col items-center gap-2 text-xs text-muted-foreground">
            <img src={logo} alt="Cerbo logo" class="h-32 w-32" />
            <figcaption>logo.svg</figcaption>
          </figure>
          <figure class="flex flex-col items-center gap-2 text-xs text-muted-foreground">
            <img src={favicon} alt="Cerbo favicon" class="h-12 w-12" />
            <figcaption>favicon.svg</figcaption>
          </figure>
          <figure class="flex flex-col items-center gap-2 text-xs text-muted-foreground">
            <img src={appIcon} alt="Cerbo app icon" class="h-16 w-16 rounded-lg" />
            <figcaption>icon.png</figcaption>
          </figure>
          <figure class="flex flex-col items-center gap-2 text-xs text-muted-foreground">
            <img src={smallIcon} alt="Cerbo small icon" class="h-8 w-8" />
            <figcaption>32x32.png</figcaption>
          </figure>
        </div>
        <p class="text-xs text-muted-foreground">
          The mark is drawn once in <code>src-tauri/icons/logo.svg</code>; the favicon and the platform icons are generated from it.
        </p>

        <Separator />

        <h2 class="text-base font-semibold">Product image</h2>
        <figure class="flex flex-col gap-2 text-xs text-muted-foreground">
          <img src={productShot} alt="Cerbo desktop window" class="w-full rounded-lg border border-border" />
          <figcaption>docs/images/cerbo-desktop.png</figcaption>
        </figure>
      </section>
    {:else if group === 'icons'}
      <section id="panel-icons" role="tabpanel" aria-labelledby="tab-icons" class="flex flex-col gap-4">
        <h2 class="text-base font-semibold">Icons</h2>
        <div class="flex items-center gap-3">
          <Input placeholder="Filter icons…" bind:value={iconFilter} class="max-w-xs" />
          <span class="text-xs text-muted-foreground">{matchingIcons.length} icons</span>
        </div>
        <div class="grid grid-cols-[repeat(auto-fill,minmax(6.5rem,1fr))] gap-2">
          {#each matchingIcons.slice(0, ICON_LIMIT) as [name, Icon]}
            <div class="flex flex-col items-center gap-1.5 rounded-md border border-border p-3 text-xs text-muted-foreground">
              <Icon size={20} />
              <span class="w-full truncate text-center" title={name}>{name}</span>
            </div>
          {/each}
        </div>
        {#if matchingIcons.length > ICON_LIMIT}
          <p class="text-xs text-muted-foreground">
            Showing {ICON_LIMIT} of {matchingIcons.length} - filter to narrow the list.
          </p>
        {/if}
      </section>
    {/if}
  </div>
</div>
