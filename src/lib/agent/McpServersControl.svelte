<script lang="ts">
  /**
   * The MCP servers of this computer's setup for the chosen agent, each with
   * the vault's switch (change `agent-mcp-switches`). Kept in the vault's
   * `mcp.toml`; a server it does not name is off. A switch applies to
   * sessions started after it.
   */
  import { Switch } from '#lib/components/ui/switch/index.js';
  import { mcpSourceLabel, mcpSummary, type McpServer } from './mcp';
  import type { AgentKind } from './types';

  let {
    agent,
    load,
    save,
  }: {
    agent: AgentKind;
    load: (agent: AgentKind) => Promise<McpServer[]>;
    save: (agent: AgentKind, name: string, enabled: boolean) => Promise<McpServer[]>;
  } = $props();

  let servers = $state<McpServer[] | null>(null);
  let error = $state<string | null>(null);
  let changed = $state(false);

  $effect(() => {
    const kind = agent;
    servers = null;
    error = null;
    changed = false;
    load(kind)
      .then((list) => {
        if (kind === agent) servers = list;
      })
      .catch((e) => (error = errorText(e)));
  });

  function errorText(e: unknown): string {
    return typeof e === 'string' ? e : ((e as { message?: string })?.message ?? String(e));
  }

  async function set(name: string, enabled: boolean) {
    error = null;
    try {
      servers = await save(agent, name, enabled);
      changed = true;
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<div class="mcp" data-testid="agent-mcp">
  <p class="heading">MCP servers <span class="summary" data-testid="agent-mcp-summary">{servers ? mcpSummary(servers) : ''}</span></p>
  {#if servers === null && !error}
    <p class="note">Loading…</p>
  {:else if servers && servers.length === 0}
    <p class="note" data-testid="agent-mcp-empty">This computer’s {agent === 'opencode' ? 'OpenCode' : 'Claude Code'} setup has no MCP servers. Cerbo’s own is always there.</p>
  {:else if servers}
    <ul class="list" data-testid="agent-mcp-list">
      {#each servers as s (s.name)}
        <li data-testid="agent-mcp-server" data-name={s.name} data-enabled={s.enabled}>
          <span class="name" title={s.name}>{s.name}</span>
          <span class="source">{mcpSourceLabel(s.source)} · {s.transport}</span>
          <Switch
            size="sm"
            bind:checked={() => s.enabled, (v) => set(s.name, v)}
            aria-label="Give the agent {s.name}"
            data-testid="agent-mcp-switch"
          />
        </li>
      {/each}
    </ul>
    <p class="note">{changed ? 'Saved in the vault. New sessions get these.' : 'Kept in the vault’s mcp.toml. New sessions get the ones that are on.'}</p>
  {/if}
  {#if error}<p class="error" role="alert" data-testid="agent-mcp-error">{error}</p>{/if}
</div>

<style>
  .mcp {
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

  .heading {
    font-weight: 600;
  }

  .summary,
  .note,
  .source {
    color: var(--muted-foreground);
    font-weight: normal;
  }

  .summary {
    margin-left: 0.35rem;
  }

  .list {
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .list li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.25rem;
    padding: 0.15rem 0.5rem;
  }

  .list li + li {
    border-top: 1px solid var(--border);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono, monospace);
  }

  .source {
    flex-shrink: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error {
    color: var(--destructive, #dc2626);
    overflow-wrap: anywhere;
  }
</style>
