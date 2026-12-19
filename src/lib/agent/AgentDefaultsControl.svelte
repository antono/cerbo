<script lang="ts">
  /**
   * The default model and effort of an agent's new sessions, in the panel
   * settings (change `add-agent-model-choice`). The choices are those the
   * agent offered in its last session (Agilo's come from its API); before a
   * first session only the agent's own default is offered.
   */
  import OptionSelect from '#lib/components/OptionSelect.svelte';
  import ModelChoice from './ModelChoice.svelte';
  import { settingsOptions, storedDefault } from './choices';
  import type { AgentDefaults, AgentKind, AgentOptionsInfo } from './types';

  let {
    agent,
    reload = 0,
    load,
    save,
  }: {
    agent: AgentKind;
    /** Bumped when the agent's set-up changed (Agilo's API), to list again. */
    reload?: number;
    load: (agent: AgentKind) => Promise<AgentOptionsInfo>;
    save: (agent: AgentKind, defaults: AgentDefaults) => Promise<AgentOptionsInfo>;
  } = $props();

  let info = $state<AgentOptionsInfo | null>(null);
  let error = $state<string | null>(null);
  let saved = $state(false);

  $effect(() => {
    const kind = agent;
    void reload;
    info = null;
    error = null;
    saved = false;
    load(kind)
      .then((i) => {
        if (kind === agent) info = i;
      })
      .catch((e) => (error = errorText(e)));
  });

  function errorText(e: unknown): string {
    return typeof e === 'string' ? e : ((e as { message?: string })?.message ?? String(e));
  }

  async function set(change: AgentDefaults) {
    if (!info) return;
    saved = false;
    error = null;
    try {
      info = await save(agent, { ...info.defaults, ...change });
      saved = true;
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<div class="defaults" data-testid="agent-defaults">
  <p class="heading">Model and effort of new sessions</p>
  {#if info}
    <label class="field">
      <span>Model</span>
      <ModelChoice
        label="Model"
        testid="default-model"
        value={storedDefault(info, 'model')}
        options={settingsOptions(info, 'model')}
        onChange={(v) => set({ model: v })}
      />
    </label>
    <label class="field">
      <span>Effort</span>
      <OptionSelect
        size="sm"
        label="Effort"
        testid="default-effort"
        value={storedDefault(info, 'effort')}
        options={settingsOptions(info, 'effort')}
        onChange={(v) => set({ effort: v })}
      />
    </label>
    {#if !info.known}
      <p class="note" data-testid="agent-defaults-unknown">The agent's models and effort levels are listed after its first session.</p>
    {/if}
    {#if saved}<p class="note" role="status" data-testid="agent-defaults-saved">Saved. New sessions start with these.</p>{/if}
  {:else if !error}
    <p class="note">Loading…</p>
  {/if}
  {#if error}<p class="error" role="alert" data-testid="agent-defaults-error">{error}</p>{/if}
</div>

<style>
  .defaults {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.75rem;
  }

  p {
    margin: 0;
  }

  .heading,
  .note {
    color: var(--muted-foreground);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .field span {
    font-weight: 600;
  }

  .error {
    color: var(--destructive, #dc2626);
    overflow-wrap: anywhere;
  }
</style>
