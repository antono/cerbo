<script lang="ts">
  /**
   * The model and effort of the open session (change
   * `add-agent-model-choice`): shown under the header while the agent runs
   * and offers them. A change applies to this session and becomes the
   * default for the agent's new sessions.
   */
  import OptionSelect from '#lib/components/OptionSelect.svelte';
  import ContextPill from './ContextPill.svelte';
  import ModelChoice from './ModelChoice.svelte';
  import { choiceOf, sessionOptions } from './choices';
  import type { AgentChoice, UsageReport } from './types';

  let {
    choices,
    usage = null,
    onSet,
  }: {
    choices: AgentChoice[];
    /** How full the context window is; the pill shows once there is a report. */
    usage?: UsageReport | null;
    onSet: (option: string, value: string) => void;
  } = $props();

  let model = $derived(choiceOf(choices, 'model'));
  let effort = $derived(choiceOf(choices, 'effort'));
</script>

{#if model || effort || usage}
  <div class="choices" data-testid="session-choices">
    {#if model}
      <ModelChoice
        class="model"
        label="Model"
        testid="session-model"
        value={model.current ?? ''}
        options={sessionOptions(model)}
        onChange={(v) => onSet(model.id, v)}
      />
    {/if}
    {#if effort}
      <OptionSelect
        class="effort"
        size="sm"
        label="Effort"
        testid="session-effort"
        value={effort.current ?? null}
        options={sessionOptions(effort)}
        onChange={(v) => onSet(effort.id, v)}
      />
    {/if}
    {#if usage}
      {#if !model}<span class="spacer"></span>{/if}
      <ContextPill {usage} />
    {/if}
  </div>
{/if}

<style>
  .choices {
    display: flex;
    gap: 0.4rem;
    padding: 0.3rem 0.75rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.75rem;
  }

  .choices :global(.model) {
    flex: 1 1 auto;
  }

  .spacer {
    flex: 1 1 0;
  }

  .choices :global(.effort) {
    flex: 0 0 auto;
    width: auto;
    min-width: 6.5rem;
  }
</style>
