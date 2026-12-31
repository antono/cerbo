<script lang="ts">
  /**
   * The Agent sub-panel (change `add-agent-panel`, spec `desktop-agent-panel`):
   * a chat with an agent working in the open vault. The state lives in
   * `agentStore` (started by the layout, so the tab mark works while this panel
   * is hidden); this component only arranges the parts.
   */
  import { untrack } from 'svelte';
  import { agentStore as store } from './agent/store.svelte';
  import AgentComposer from './agent/AgentComposer.svelte';
  import AgentFeed from './agent/AgentFeed.svelte';
  import AgentHeader from './agent/AgentHeader.svelte';
  import AgentPicker from './agent/AgentPicker.svelte';
  import EmptyState from './agent/EmptyState.svelte';
  import McpServersControl from './agent/McpServersControl.svelte';
  import HostAccessControl from './agent/HostAccessControl.svelte';
  import PermissionControl from './agent/PermissionControl.svelte';
  import { PERMISSION_LABELS } from './agent/permission';
  import SessionsList from './agent/SessionsList.svelte';
  import AgiloSettings from './agent/AgiloSettings.svelte';
  import AgentDefaultsControl from './agent/AgentDefaultsControl.svelte';
  import SessionChoices from './agent/SessionChoices.svelte';

  let { visible = true }: { visible?: boolean } = $props();

  let sessionsOpen = $state(false);
  /** Permission and host paths sit behind the Settings button. */
  let settingsOpen = $state(false);
  /** Bumped by each save of Agilo's settings: its model list may have changed. */
  let agiloSaves = $state(0);
  let settingsHint = $derived(
    `${PERMISSION_LABELS[store.permission]}${store.host.enabled ? `, ${store.host.paths.length} host path${store.host.paths.length === 1 ? '' : 's'}` : ''}`,
  );

  // Look again whenever the tab is opened: an agent may have been installed.
  $effect(() => {
    if (visible && store.connection.state === 'connected') untrack(() => void store.refreshAgents());
  });

  let info = $derived(store.activeInfo);
  let warning = $derived(info && (info.sandboxed === false || info.warning) ? (info.warning ?? 'The agent runs without a sandbox.') : null);

  async function openSession(id: string) {
    sessionsOpen = false;
    await store.openSession(id);
  }
</script>

<div class="agent-panel" data-testid="agent-panel" data-visible={visible} data-view={store.panelView}>
  <AgentHeader
    selected={store.agent}
    connection={store.connection.state}
    notice={store.connection.notice}
    {sessionsOpen}
    onNew={() => store.newSession()}
    onToggleSessions={() => (sessionsOpen = !sessionsOpen)}
    {settingsOpen}
    {settingsHint}
    onToggleSettings={() => (settingsOpen = !settingsOpen)}
  />

  {#if sessionsOpen}
    <SessionsList
      sessions={store.sessions}
      activeId={store.activeId}
      onOpen={openSession}
      onDelete={(id) => store.deleteSession(id)}
    />
  {/if}

  {#if settingsOpen}
    <div class="settings" data-testid="agent-settings">
      <AgentPicker agents={store.agents} selected={store.agent} onPick={(kind) => store.chooseAgent(kind)} />
      {#if store.agent === 'agilo' && store.panelView === 'ready'}
        <AgiloSettings
          compact
          onSaved={() => {
            agiloSaves += 1;
            return store.refreshAgents();
          }}
        />
      {/if}
      {#if store.panelView === 'ready'}
        <PermissionControl value={store.permission} onChange={(level) => store.setPermission(level)} />
        <HostAccessControl
          host={store.host}
          warning={store.hostWarning}
          onEnable={(enabled) => store.setHostEnabled(enabled)}
          onAdd={(path, write) => store.addHostPath(path, write)}
          onRemove={(path) => store.removeHostPath(path)}
        />
      {/if}
      {#if store.agent && store.agent !== 'agilo' && store.panelView === 'ready'}
        <McpServersControl
          agent={store.agent}
          load={(agent) => store.mcpServers(agent)}
          save={(agent, name, enabled) => store.setMcpServer(agent, name, enabled)}
        />
      {/if}
      {#if store.agent && store.panelView === 'ready'}
        <AgentDefaultsControl
          agent={store.agent}
          reload={agiloSaves}
          load={(agent) => store.agentOptions(agent)}
          save={(agent, defaults) => store.setAgentDefaults(agent, defaults)}
        />
      {/if}
    </div>
  {/if}

  {#if store.panelView === 'ready'}
    <SessionChoices choices={store.activeChoices} usage={store.view.usage} onSet={(option, value) => store.setSessionOption(option, value)} />
    {#if warning}
      <p class="warning" data-testid="agent-sandbox-warning" role="alert">{warning}</p>
    {/if}
    <AgentFeed
      items={store.view.items}
      working={store.working}
      pendingIds={store.connection.state === 'connected' ? store.pendingIds : null}
      loading={store.loadingEvents || store.busy}
      starting={store.initializing}
      startingAgent={store.initializingAgent}
      onAnswer={(id, ok) => store.answerApproval(id, ok)}
    />
    {#if store.error}
      <p class="error" data-testid="agent-error" role="alert">{store.error}</p>
    {/if}
    <AgentComposer
      working={store.working}
      disabled={store.creating !== null}
      queued={store.activeQueue}
      onSend={(text, context, attachments) => store.submit(text, context, attachments)}
      onCancel={() => store.cancel()}
      onUnqueue={(id) => store.unqueue(id)}
    />
  {:else}
    <EmptyState
      view={store.panelView}
      message={store.connection.message}
      agents={store.agents ?? []}
      selected={store.agent}
      onRetry={() => store.retry()}
      onRecheck={() => store.refreshAgents()}
    />
    {#if store.error && store.panelView !== 'daemon_unavailable'}
      <p class="error" data-testid="agent-error" role="alert">{store.error}</p>
    {/if}
  {/if}
</div>

<style>
  .agent-panel {
    height: 100%;
    display: flex;
    flex-direction: column;
    /* Scrolls only when its parts cannot shrink to fit: settings taller than a
       phone's screen with large system text. */
    overflow-x: hidden;
    overflow-y: auto;
  }

  .settings {
    flex-shrink: 0;
    max-height: 50%;
    overflow-y: auto;
    border-bottom: 1px solid var(--border);
    background: var(--accent);
  }

  .warning,
  .error {
    margin: 0;
    padding: 0.4rem 0.75rem;
    font-size: 0.75rem;
    flex-shrink: 0;
  }

  .warning {
    background: rgb(245 158 11 / 0.15);
    border-bottom: 1px solid #f59e0b;
    color: var(--fg);
  }

  .error {
    color: #ef4444;
    overflow-wrap: anywhere;
  }
</style>
