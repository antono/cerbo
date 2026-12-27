<script lang="ts">
  /** The Settings row that picks the agent of new sessions. */
  import { AGENT_LABELS } from './status';
  import type { AgentInfo, AgentKind } from './types';
  import Select from '#lib/components/OptionSelect.svelte';

  let {
    agents,
    selected,
    onPick,
  }: {
    agents: AgentInfo[] | null;
    selected: AgentKind | null;
    onPick: (agent: AgentKind) => void;
  } = $props();

  const KINDS: AgentKind[] = ['opencode', 'claude', 'agilo', 'codex', 'antigravity'];
  /** The agents this daemon knows: all five, or only Agilo on Android. */
  let kinds = $derived(agents ? KINDS.filter((k) => agents.some((a) => a.agent === k)) : KINDS);

  function available(kind: AgentKind): boolean {
    return agents?.find((a) => a.agent === kind)?.available ?? false;
  }
</script>

<div class="row">
  <span class="label">Agent</span>
  <div class="picker">
    <Select
      id="agent-picker"
      label="Agent"
      testid="agent-picker"
      size="sm"
      placeholder="No agent"
      disabled={!agents}
      value={selected}
      options={kinds.map((kind) => ({
        value: kind,
        label: AGENT_LABELS[kind],
        hint: available(kind) ? undefined : 'Not found',
        disabled: !available(kind),
      }))}
      onChange={(v) => onPick(v as AgentKind)}
    />
  </div>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.4rem 0.75rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.75rem;
  }

  .label {
    color: var(--muted-foreground);
    flex-shrink: 0;
  }

  .picker {
    flex: 1;
    min-width: 0;
  }
</style>
