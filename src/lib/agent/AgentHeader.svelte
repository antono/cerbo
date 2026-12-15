<script lang="ts">
  /** The tab header: the agent, connection state, New session, Sessions and Settings (where the agent is picked). */
  import { History, Plus, Settings } from 'lucide-svelte';
  import { AGENT_LABELS, type ConnectionState } from './status';
  import type { AgentKind } from './types';

  let {
    selected,
    connection,
    notice,
    sessionsOpen,
    settingsOpen = false,
    settingsHint = '',
    onNew,
    onToggleSessions,
    onToggleSettings,
  }: {
    selected: AgentKind | null;
    connection: ConnectionState;
    /** A short note about the connection, such as a restart after an update. */
    notice?: string;
    sessionsOpen: boolean;
    settingsOpen?: boolean;
    /** What the settings are now, for the button's tooltip. */
    settingsHint?: string;
    onNew: () => void;
    onToggleSessions: () => void;
    onToggleSettings: () => void;
  } = $props();

  const CONNECTION_LABEL: Record<ConnectionState, string> = {
    connected: 'Connected',
    connecting: 'Connecting…',
    unavailable: 'Not connected',
  };
</script>

<div class="header" data-testid="agent-header">
  <span class="agent" data-testid="agent-current">{selected ? AGENT_LABELS[selected] : 'No agent'}</span>

  <span class="conn" data-testid="agent-connection" data-state={connection} role="status" title={notice}>
    <span class="dot" aria-hidden="true"></span>
    <span class="conn-label">{CONNECTION_LABEL[connection]}</span>
  </span>

  <button class="icon-btn" data-testid="agent-new-session" aria-label="New session" title="New session" onclick={onNew}>
    <Plus size={15} />
  </button>
  <button
    class="icon-btn"
    class:on={sessionsOpen}
    data-testid="agent-sessions-toggle"
    aria-label="Sessions"
    aria-expanded={sessionsOpen}
    title="Sessions"
    onclick={onToggleSessions}
  >
    <History size={15} />
  </button>
  <button
      class="icon-btn"
      class:on={settingsOpen}
      data-testid="agent-settings-toggle"
      aria-label="Agent settings"
      aria-expanded={settingsOpen}
      title={settingsHint ? `Agent settings · ${settingsHint}` : 'Agent settings'}
      onclick={onToggleSettings}
    >
      <Settings size={15} />
    </button>
</div>
{#if notice}
  <p class="notice" data-testid="agent-connection-notice" role="status">{notice}</p>
{/if}

<style>
  .header {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.4rem 0.75rem;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .agent {
    min-width: 0;
    flex: 1 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.75rem;
    font-weight: 600;
  }

  .notice {
    margin: 0;
    padding: 0.25rem 0.75rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.7rem;
    color: var(--muted-foreground);
  }

  .conn {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    flex-shrink: 0;
    font-size: 0.7rem;
    color: var(--muted-foreground);
  }

  .dot {
    width: 7px;
    height: 7px;
    box-sizing: border-box;
    border-radius: 50%;
    border: 1.5px solid var(--muted-foreground);
  }

  .conn[data-state='connected'] .dot {
    background: var(--primary);
    border-color: var(--primary);
  }

  .icon-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    flex-shrink: 0;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }

  .icon-btn:hover,
  .icon-btn:focus-visible,
  .icon-btn.on {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  @media (max-width: 320px) {
    .conn-label {
      display: none;
    }
  }
</style>
