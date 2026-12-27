/**
 * The Agent tab's state: the connection to the daemon, the agents, the
 * sessions of the open vault and the event list of each loaded session. The
 * feed is built from the event list (`buildSessionView`), so everything here
 * is bookkeeping around that pure function.
 *
 * The store lives as long as the window, not as long as the panel: a request
 * for approval that arrives while the panel is hidden must still mark the tab.
 * `+layout.svelte` starts it with `initAgentStore`.
 */

import { parseMcpServers, type McpServer } from './mcp';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { app, loadPages, loadVaultObjects } from '../stores.svelte';
import { openState } from './open-state';
import {
  AGENT_CONNECTION_EVENT,
  AGENT_EVENT,
  applyApprovalEvent,
  isLive,
  pendingForVault,
  pickActiveSession,
  touchSession,
  type AgentDaemonEvent,
  type ConnectionPayload,
} from './events';
import { buildSessionView, mergeEvents, type SessionView } from './feed';
import { releaseAttachments, toMessageFile, type Attachment } from './attachments';
import { dropQueue, enqueue, moveQueue, mustQueue, requeue, unqueue, type MessageQueues, type QueuedMessage } from './queue';
import { NO_HOST_ACCESS, parseHostAccess, type HostAccess } from './host';
import { parsePermission, type AgentPermission } from './permission';
import { deriveAgentStatus, panelView, pickAgent, type Connection } from './status';
import { canChoose, toStored } from './choices';
import type { AgentChoice, AgentDefaults, AgentInfo, AgentKind, AgentOptionsInfo, ApprovalInfo, PageRef, SessionEvent, SessionInfo, SessionState } from './types';

/** Events asked per `session_events` call. */
const PAGE_SIZE = 500;
/** Live events are applied in batches this far apart, so a fast stream renders once per batch. */
const BATCH_MS = 40;
const AGENT_KEY = 'cerbo.agent.selected';

/** A failed command, with the daemon's code when it came from the daemon. */
export class AgentError extends Error {
  constructor(
    message: string,
    readonly code: string,
  ) {
    super(message);
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    if (e && typeof e === 'object' && 'message' in e) {
      const err = e as { message: string; code?: string };
      throw new AgentError(err.message, err.code ?? 'failed');
    }
    throw new AgentError(String(e), 'failed');
  }
}

function savedAgent(): AgentKind | null {
  try {
    const v = localStorage.getItem(AGENT_KEY);
    return v === 'opencode' || v === 'claude' || v === 'agilo' || v === 'codex' || v === 'antigravity' ? v : null;
  } catch {
    return null;
  }
}

function saveAgent(kind: AgentKind): void {
  try {
    localStorage.setItem(AGENT_KEY, kind);
  } catch {
    // A private window or blocked storage: the choice just is not remembered.
  }
}

/** The daemon's answer to a session of a signed-out agent (`<Agent> is not signed in: …`). */
const SIGN_IN_ERROR = /\bis not signed in\b/;

export class AgentStore {
  connection = $state.raw<Connection>({ state: 'connecting' });
  /** Null until the first `agent_list` answer. */
  agents = $state.raw<AgentInfo[] | null>(null);
  selected = $state.raw<AgentKind | null>(savedAgent());
  sessions = $state.raw<SessionInfo[]>([]);
  activeId = $state.raw<string | null>(null);
  /** Events by session id; only sessions that were opened or are live. */
  eventsBySession = $state.raw<Record<string, SessionEvent[]>>({});
  /** Approvals waiting, of every vault. */
  pending = $state.raw<ApprovalInfo[]>([]);
  permission = $state.raw<AgentPermission>('read');
  /** Host access of the open vault: files outside it. Off until the registry says otherwise. */
  host = $state.raw<HostAccess>(NO_HOST_ACCESS);
  /** A warning from the last allowed path (a very wide entry), shown until the next action. */
  hostWarning = $state.raw<string | null>(null);
  /** The last failure to show in the panel, cleared by the next action. */
  error = $state.raw<string | null>(null);
  /** A session is being created or loaded. */
  busy = $state.raw(false);
  /** The agent of a new session the daemon is still creating, or null. */
  creating = $state.raw<AgentKind | null>(null);
  loadingEvents = $state.raw(false);
  /** Messages written while their session's agent was busy, waiting their turn. */
  queued = $state.raw<MessageQueues>({});

  activeInfo = $derived(this.sessions.find((s) => s.id === this.activeId) ?? null);
  view = $derived.by<SessionView>(() => buildSessionView(this.eventsBySession[this.activeId ?? ''] ?? []));
  /** The messages waiting in the shown session, oldest first. */
  activeQueue = $derived<readonly QueuedMessage[]>(this.queued[this.activeId ?? ''] ?? []);
  /** The agent's state: the list's word when the session is over, else the feed's last, else the list's. */
  sessionState = $derived.by(() => {
    const listed = this.activeInfo?.state ?? null;
    if (listed === 'ended' || listed === 'failed') return listed;
    return this.view.state ?? listed;
  });
  /** The model and effort choices of the shown session, while its agent runs. */
  activeChoices = $derived.by<AgentChoice[]>(() => {
    if (!canChoose(this.sessionState)) return [];
    return this.view.choices ?? this.activeInfo?.choices ?? [];
  });
  /** Ids of approvals still waiting on the daemon: only these may show buttons. */
  pendingIds = $derived(new Set(this.pending.map((a) => a.id)));
  /** A turn runs: the composer offers Cancel instead of Send. */
  working = $derived(this.sessionState === 'working');
  /** The agent is still starting (creating a session answers before it is ready). */
  starting = $derived(this.sessionState === 'starting');
  /** A new session is being created or its agent is still starting. */
  initializing = $derived(this.creating !== null || this.starting);
  vaultPending = $derived(pendingForVault(this.pending, app.activeVaultId));
  panelView = $derived(panelView({ connection: this.connection.state, agents: this.agents, selected: this.selected }));
  /** The agent a new session starts with. */
  agent = $derived(this.agents ? pickAgent(this.agents, this.selected) : null);
  /** The agent the panel is initializing, or the active session's agent. */
  initializingAgent = $derived<AgentKind | null>(this.creating ?? this.activeInfo?.agent ?? this.agent);

  #started = false;
  #unlisten: UnlistenFn[] = [];
  #queue: AgentDaemonEvent[] = [];
  #timer: ReturnType<typeof setTimeout> | null = null;
  #vault: string | null = null;
  /** Bumped whenever the vault changes, so a late answer for the old vault is dropped. */
  #epoch = 0;
  #nextQueued = 1;
  /** Sessions whose queued message is being sent. */
  #draining = new Set<string>();
  /**
   * Sessions a queued message was sent to whose turn has not shown a state
   * yet: their feed may still say `idle`, which must not send the next one.
   */
  #awaitingTurn = new Set<string>();

  /** Start listening. Safe to call again. */
  async init(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    this.#unlisten.push(
      await listen<AgentDaemonEvent>(AGENT_EVENT, (e) => this.#enqueue(e.payload)),
      await listen<ConnectionPayload>(AGENT_CONNECTION_EVENT, (e) => this.#setConnection(e.payload)),
    );
    try {
      this.#setConnection(await call<ConnectionPayload>('daemon_status'));
    } catch (e) {
      this.#setConnection({ state: 'unavailable', message: String(e) });
    }
  }

  dispose(): void {
    this.#unlisten.forEach((stop) => stop());
    this.#unlisten = [];
    this.#started = false;
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
  }

  syncStatus(): void {
    app.agentStatus = deriveAgentStatus({
      connection: this.connection.state,
      pendingApprovals: this.vaultPending.length,
      sessionState: this.sessionState,
    });
  }

  // ── Connection ─────────────────────────────────────────────────────────────

  #setConnection(payload: ConnectionPayload): void {
    const was = this.connection.state;
    this.connection = { state: payload.state, message: payload.message, notice: payload.notice };
    this.syncStatus();
    if (payload.state === 'connected' && was !== 'connected') void this.#onConnected();
  }

  /** Ask the desktop to try the daemon again now (the Retry button). */
  async retry(): Promise<void> {
    this.error = null;
    try {
      this.#setConnection(await call<ConnectionPayload>('daemon_retry'));
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** The daemon is reachable: load what the panel shows, and catch up on what was missed. */
  async #onConnected(): Promise<void> {
    await this.refreshAgents();
    await this.resync();
  }

  /**
   * Catch up after a reconnect or a `resync` event: the session list, the
   * approvals waiting, and the events of the open session after the last one
   * held. The shown session stays shown while it is still listed.
   */
  async resync(): Promise<void> {
    const vault = this.#vault;
    if (!vault || vault !== app.activeVaultId || this.connection.state !== 'connected') {
      await this.#loadPending();
      await this.setVault(app.activeVaultId, true);
      return;
    }
    const epoch = this.#epoch;
    await this.#loadPending();
    try {
      const sessions = await call<SessionInfo[]>('session_list', { vault });
      if (epoch !== this.#epoch) return;
      this.sessions = sessions;
      const id = this.activeId;
      if (id && sessions.some((s) => s.id === id)) {
        const held = this.eventsBySession[id];
        await this.#loadEvents(id, held?.length ? lastContiguous(held) : 0);
      } else {
        const pick = pickActiveSession(sessions);
        this.activeId = pick;
        if (pick) await this.openSession(pick);
      }
    } catch (e) {
      if (epoch === this.#epoch) this.error = errorText(e);
    }
    this.syncStatus();
  }

  async refreshAgents(): Promise<void> {
    try {
      const agents = await call<AgentInfo[]>('agent_list');
      this.agents = agents;
      const pick = pickAgent(agents, this.selected);
      if (pick !== this.selected) this.selected = pick;
      // Signed in now: an earlier "not signed in" no longer holds.
      const chosen = agents.find((a) => a.agent === pick);
      if (chosen && chosen.logged_in !== false && this.error && SIGN_IN_ERROR.test(this.error)) this.error = null;
    } catch (e) {
      this.error = errorText(e);
    }
  }

  async #loadPending(): Promise<void> {
    try {
      this.pending = await call<ApprovalInfo[]>('approval_list', { vault: null });
      this.syncStatus();
    } catch (e) {
      this.error = errorText(e);
    }
  }

  // ── Vault and sessions ─────────────────────────────────────────────────────

  /** The open vault changed (or the daemon came back): load its sessions and permission. */
  async setVault(vault: string | null, force = false): Promise<void> {
    if (!force && vault === this.#vault) return;
    this.#vault = vault;
    const epoch = ++this.#epoch;
    this.sessions = [];
    this.activeId = null;
    this.creating = null;
    this.busy = false;
    this.eventsBySession = {};
    this.queued = {};
    this.#awaitingTurn.clear();
    this.permission = 'read';
    this.host = NO_HOST_ACCESS;
    this.hostWarning = null;
    this.syncStatus();
    if (!vault) return;
    await this.loadPermission(vault, epoch);
    await this.loadHost(vault, epoch);
    if (this.connection.state !== 'connected') return;
    try {
      const sessions = await call<SessionInfo[]>('session_list', { vault });
      if (epoch !== this.#epoch) return;
      this.sessions = sessions;
      const id = pickActiveSession(sessions);
      if (id) await this.openSession(id);
    } catch (e) {
      if (epoch === this.#epoch) this.error = errorText(e);
    }
    this.syncStatus();
  }

  async loadPermission(vault = this.#vault, epoch = this.#epoch): Promise<void> {
    if (!vault) return;
    try {
      const level = await call<string>('vault_agent_permission_get', { vaultId: vault });
      if (epoch === this.#epoch) this.permission = parsePermission(level);
    } catch (e) {
      if (epoch === this.#epoch) this.error = errorText(e);
    }
  }

  async loadHost(vault = this.#vault, epoch = this.#epoch): Promise<void> {
    if (!vault) return;
    try {
      const host = parseHostAccess(await call('vault_agent_host_get', { vaultId: vault }));
      if (epoch === this.#epoch) this.host = host;
    } catch (e) {
      if (epoch === this.#epoch) this.error = errorText(e);
    }
  }

  async refreshSessions(): Promise<void> {
    const vault = this.#vault;
    if (!vault) return;
    try {
      const sessions = await call<SessionInfo[]>('session_list', { vault });
      if (vault === this.#vault) this.sessions = sessions;
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** Show a session, loading its stored feed when it is not held yet. */
  async openSession(id: string): Promise<void> {
    this.error = null;
    this.activeId = id;
    this.syncStatus();
    const held = this.eventsBySession[id];
    await this.#loadEvents(id, held?.length ? lastContiguous(held) : 0);
    this.syncStatus();
  }

  /** Fetch the events of `id` after `after`, page by page, and merge them. */
  async #loadEvents(id: string, after: number): Promise<void> {
    this.loadingEvents = true;
    try {
      let cursor = after;
      for (;;) {
        const page = await call<SessionEvent[]>('session_events', {
          session: id,
          afterSeq: cursor > 0 ? cursor : null,
          limit: PAGE_SIZE,
        });
        this.#merge(id, page);
        if (page.length < PAGE_SIZE) break;
        cursor = page[page.length - 1].seq;
      }
    } catch (e) {
      this.error = errorText(e);
    } finally {
      this.loadingEvents = false;
    }
  }

  #merge(id: string, incoming: SessionEvent[]): void {
    const held = this.eventsBySession[id] ?? [];
    const { events, gap } = mergeEvents(held, incoming);
    if (events !== held) this.eventsBySession = { ...this.eventsBySession, [id]: events };
    if (gap) void this.#loadEvents(id, lastContiguous(events));
  }

  /** Start a new session with the chosen agent; the old live one is ended. */
  async newSession(agent: AgentKind | null = this.agent, resumeFrom?: string): Promise<SessionInfo | null> {
    const vault = this.#vault;
    if (!vault || !agent || this.creating) return null;
    const previous = this.activeInfo;
    const previousId = this.activeId;
    this.error = null;
    this.busy = true;
    // Show the new chat at once, before the daemon's slow session_create
    // answer; the old session stays in `sessions` so a failure can restore it.
    this.creating = agent;
    this.activeId = null;
    this.syncStatus();
    try {
      const info = await call<SessionInfo>('session_create', { vault, agent, resumeFrom: resumeFrom ?? null });
      if (vault !== this.#vault) return null;
      this.sessions = [info, ...this.sessions.filter((s) => s.id !== info.id)];
      this.eventsBySession = { ...this.eventsBySession, [info.id]: [] };
      this.activeId = info.id;
      this.creating = null;
      if (previous && previous.id !== info.id && isLive(previous.state)) {
        void call('session_end', { session: previous.id }).catch((e) => (this.error = errorText(e)));
      }
      await this.#loadEvents(info.id, 0);
      return info;
    } catch (e) {
      if (vault === this.#vault) {
        this.error = errorText(e);
        if (!this.activeId) {
          this.activeId = previousId && this.sessions.some((s) => s.id === previousId)
            ? previousId
            : pickActiveSession(this.sessions);
        }
      }
      return null;
    } finally {
      if (vault === this.#vault) {
        this.creating = null;
        this.busy = false;
        this.syncStatus();
      }
    }
  }

  /**
   * Change a model or effort choice of the shown session. The choice is also
   * kept as the agent's default, so a new session starts with it.
   */
  async setSessionOption(option: string, value: string): Promise<void> {
    const id = this.activeId;
    if (!id) return;
    this.error = null;
    try {
      await call<AgentChoice[]>('session_option_set', { session: id, option, value });
      const choice = this.activeChoices.find((c) => c.id === option);
      const agent = this.activeInfo?.agent ?? this.agent;
      if (choice && agent && (choice.kind === 'model' || choice.kind === 'effort')) {
        const info = await this.agentOptions(agent);
        await this.setAgentDefaults(agent, { ...info.defaults, [choice.kind]: value });
      }
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** An agent's choices and defaults, for the settings. */
  async agentOptions(agent: AgentKind): Promise<AgentOptionsInfo> {
    return call<AgentOptionsInfo>('agent_options', { agent });
  }

  /** The MCP servers of this computer's setup for `agent`, with the vault's switches. */
  async mcpServers(agent: AgentKind): Promise<McpServer[]> {
    const vault = this.#vault;
    if (!vault) return [];
    return parseMcpServers(await call('vault_agent_mcp_list', { vaultId: vault, agent }));
  }

  /** Switch an MCP server on or off in the vault's `mcp.toml`. */
  async setMcpServer(agent: AgentKind, name: string, enabled: boolean): Promise<McpServer[]> {
    const vault = this.#vault;
    if (!vault) return [];
    return parseMcpServers(await call('vault_agent_mcp_set', { vaultId: vault, agent, name, enabled }));
  }

  /** Store an agent's defaults for its new sessions. */
  async setAgentDefaults(agent: AgentKind, defaults: AgentDefaults): Promise<AgentOptionsInfo> {
    return call<AgentOptionsInfo>('agent_defaults_set', {
      agent,
      model: toStored(defaults.model) ?? null,
      effort: toStored(defaults.effort) ?? null,
    });
  }

  async chooseAgent(agent: AgentKind): Promise<void> {
    this.selected = agent;
    saveAgent(agent);
    if (this.activeInfo && this.activeInfo.agent === agent && isLive(this.activeInfo.state)) return;
    // A signed-out agent shows its set-up instead; a session would only fail
    // with "not signed in" (change `improve-agilo-setup`, D5).
    if (this.agents?.find((a) => a.agent === agent)?.logged_in === false) {
      if (this.error && SIGN_IN_ERROR.test(this.error)) this.error = null;
      return;
    }
    await this.newSession(agent);
  }

  async deleteSession(id: string): Promise<void> {
    try {
      await call('session_delete', { session: id });
      this.sessions = this.sessions.filter((s) => s.id !== id);
      const { [id]: _gone, ...rest } = this.eventsBySession;
      this.eventsBySession = rest;
      this.queued = dropQueue(this.queued, id);
      if (this.activeId === id) this.activeId = pickActiveSession(this.sessions);
    } catch (e) {
      this.error = errorText(e);
    }
    this.syncStatus();
  }

  // ── Messages ───────────────────────────────────────────────────────────────

  /**
   * Send a message now, or, while the shown session's agent works or starts
   * (or older messages still wait), queue it to go out when the turn ends.
   */
  async submit(text: string, context: PageRef[], attachments: Attachment[] = []): Promise<boolean> {
    if (this.creating) return false;
    const id = this.activeId;
    const sending = id !== null && (this.#draining.has(id) || this.#awaitingTurn.has(id));
    if (id && (sending || mustQueue(this.sessionState, this.activeQueue.length))) {
      this.error = null;
      this.queued = enqueue(this.queued, id, { id: this.#nextQueued++, text, context, attachments });
      this.#drainReady();
      return true;
    }
    let target: string | null = null;
    const sent = await this.send(
      text,
      context,
      (session) => {
        target = session;
        this.#awaitingTurn.add(session);
      },
      attachments,
    );
    if (!sent && target) this.#awaitingTurn.delete(target);
    return sent;
  }

  /** Take a waiting message off the shown session's queue. */
  unqueue(id: number): void {
    if (this.activeId) this.queued = unqueue(this.queued, this.activeId, id);
  }

  /** The state of session `id`: the shown one's as the panel sees it, else the list's. */
  #stateOf(id: string): SessionState | null {
    if (id === this.activeId) return this.sessionState;
    return this.sessions.find((s) => s.id === id)?.state ?? null;
  }

  /** Send the next queued message of every session whose agent is free. */
  #drainReady(): void {
    for (const [id, messages] of Object.entries(this.queued)) {
      if (!messages.length || this.#draining.has(id) || this.#awaitingTurn.has(id)) continue;
      const state = this.#stateOf(id);
      // An ended session resumes on the next message, but only the shown one:
      // `send` starts it from the panel's session.
      const ready = state === 'idle' || (id === this.activeId && (state === 'ended' || state === 'failed'));
      if (ready) void this.#drain(id);
    }
  }

  async #drain(id: string): Promise<void> {
    const next = this.queued[id]?.[0];
    if (!next) return;
    this.#draining.add(id);
    this.queued = unqueue(this.queued, id, next.id);
    try {
      if (this.#stateOf(id) === 'idle') {
        this.#awaitingTurn.add(id);
        if (await this.#sendTo(id, next.text, next.context, next.attachments)) return;
        this.#awaitingTurn.delete(id);
        this.queued = requeue(this.queued, id, next);
        return;
      }
      let target = id;
      const sent = await this.send(
        next.text,
        next.context,
        (resumed) => {
          target = resumed;
          this.queued = moveQueue(this.queued, id, resumed);
          this.#awaitingTurn.add(resumed);
        },
        next.attachments,
      );
      if (!sent) {
        this.#awaitingTurn.delete(target);
        this.queued = requeue(this.queued, target, next);
      }
    } finally {
      this.#draining.delete(id);
    }
  }

  async #sendTo(id: string, text: string, context: PageRef[], attachments: readonly Attachment[] = []): Promise<boolean> {
    try {
      // What is open is taken now, when the message goes (a queued one too).
      const open = openState({
        currentUuid: app.currentUuid,
        viewer: app.viewer,
        pages: app.pages,
        objects: app.vaultObjects,
        views: app.views,
        activeViewId: app.activeViewId,
        temporary: app.temporary,
      });
      // The bytes become base64 only now, when the message goes.
      const files = await Promise.all(attachments.map(toMessageFile));
      await call('session_send', { session: id, text, context, open, ...(files.length > 0 ? { attachments: files } : {}) });
      releaseAttachments(attachments);
      return true;
    } catch (e) {
      this.error = errorText(e);
      return false;
    }
  }

  /**
   * Send a message. Without a live session one starts first (resuming the
   * shown one when it is resumable). `beforeSend` learns the session the
   * message goes to just before it is sent.
   */
  async send(text: string, context: PageRef[], beforeSend?: (session: string) => void, attachments: readonly Attachment[] = []): Promise<boolean> {
    this.error = null;
    let info = this.activeInfo;
    if (!info || !isLive(info.state)) {
      info = await this.newSession(this.agent, info?.resumable ? info.id : undefined);
      if (!info) return false;
      if (!(await this.#untilStarted(info.id))) return false;
    }
    beforeSend?.(info.id);
    return this.#sendTo(info.id, text, context, attachments);
  }

  /**
   * Creating a session answers while its agent is still starting, and the
   * daemon refuses a message until it is ready: wait for `idle` (the message
   * stays in the composer meanwhile). The list is read again now and then in
   * case a state event was missed.
   */
  async #untilStarted(id: string, timeoutMs = 60_000): Promise<boolean> {
    const stateOf = () => this.sessions.find((s) => s.id === id)?.state ?? null;
    const view = () => (this.activeId === id ? this.sessionState : stateOf());
    const deadline = Date.now() + timeoutMs;
    let polled = Date.now();
    while (view() === 'starting') {
      if (Date.now() > deadline) {
        this.error = 'the agent did not start in time';
        return false;
      }
      if (Date.now() - polled > 2000) {
        polled = Date.now();
        await this.refreshSessions();
      }
      await new Promise((r) => setTimeout(r, 50));
    }
    const state = view();
    if (state === 'failed' || state === 'ended') {
      this.error = this.error ?? (state === 'failed' ? 'the agent failed to start' : 'the session ended');
      return false;
    }
    return true;
  }

  /**
   * Stop the running turn. The messages waiting behind it are taken off the
   * queue and returned, for the composer to show again.
   */
  async cancel(): Promise<QueuedMessage[]> {
    const id = this.activeId;
    if (!id) return [];
    const held = [...(this.queued[id] ?? [])];
    this.queued = dropQueue(this.queued, id);
    try {
      await call('session_cancel', { session: id });
    } catch (e) {
      this.error = errorText(e);
    }
    return held;
  }

  async answerApproval(approval: number, approve: boolean): Promise<void> {
    this.error = null;
    try {
      await call('approval_answer', { approval, approve });
    } catch (e) {
      this.error = errorText(e);
    }
  }

  async setPermission(level: AgentPermission): Promise<void> {
    const vault = this.#vault;
    if (!vault) return;
    this.error = null;
    try {
      this.permission = parsePermission(await call<string>('vault_agent_permission_set', { vaultId: vault, level }));
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** Run a host access command of the open vault and take the setting it answers. */
  async #hostCommand(command: string, args: Record<string, unknown>): Promise<void> {
    const vault = this.#vault;
    if (!vault) return;
    this.error = null;
    this.hostWarning = null;
    try {
      const answer = await call<Record<string, unknown>>(command, { vaultId: vault, ...args });
      this.host = parseHostAccess(answer);
      const warning = answer?.warning;
      this.hostWarning = typeof warning === 'string' ? warning : null;
    } catch (e) {
      this.error = errorText(e);
    }
  }

  setHostEnabled(enabled: boolean): Promise<void> {
    return this.#hostCommand('vault_agent_host_set_enabled', { enabled });
  }

  addHostPath(path: string, write: boolean): Promise<void> {
    return this.#hostCommand('vault_agent_host_path_add', { path, write });
  }

  removeHostPath(path: string): Promise<void> {
    return this.#hostCommand('vault_agent_host_path_remove', { path });
  }

  // ── Live events ────────────────────────────────────────────────────────────

  #enqueue(event: AgentDaemonEvent): void {
    if (event.kind === 'resync') {
      void this.resync();
      return;
    }
    // Events of other parts of the window travel on the same Tauri event.
    if (event.kind !== 'session' && event.kind !== 'approval_requested' && event.kind !== 'approval_resolved') return;
    // Approvals are tracked at once: the tab mark must not wait for a batch.
    this.pending = applyApprovalEvent(this.pending, event);
    this.#queue.push(event);
    this.syncStatus();
    if (!this.#timer) this.#timer = setTimeout(() => this.#flush(), BATCH_MS);
  }

  #flush(): void {
    this.#timer = null;
    const batch = this.#queue;
    this.#queue = [];
    const bySession = new Map<string, SessionEvent[]>();
    let unknownSession = false;
    const changedPages = new Set<string>();

    for (const event of batch) {
      if (event.kind !== 'session') continue;
      if (event.vault !== this.#vault) continue;
      const { session } = event;
      if (this.eventsBySession[session] || session === this.activeId) {
        bySession.set(session, [...(bySession.get(session) ?? []), event.event]);
      }
      if (!this.sessions.some((s) => s.id === session)) unknownSession = true;
      const body = event.event.body;
      if (body.type === 'state') {
        this.#awaitingTurn.delete(session);
        this.sessions = touchSession(this.sessions, session, { state: body.state, at: event.event.at });
      } else {
        this.sessions = touchSession(this.sessions, session, { at: event.event.at });
      }
      if (body.type === 'page_changed') changedPages.add(body.path);
    }

    for (const [session, events] of bySession) this.#merge(session, events);
    if (unknownSession) void this.refreshSessions();
    for (const path of changedPages) void this.#refreshChangedPage(path);
    this.syncStatus();
    this.#drainReady();
  }

  /** The agent changed a page: show the new text if it is open and clean, and list a new page. */
  async #refreshChangedPage(path: string): Promise<void> {
    if (!app.pages.some((p) => p.uuid === path)) {
      await Promise.all([loadPages(), loadVaultObjects()]);
    }
    if (app.currentUuid !== path || app.pageUnsaved) return;
    try {
      const content = await invoke<string>('page_read', { uuid: path });
      // Look again: the person may have typed while the file was read.
      if (app.currentUuid === path && !app.pageUnsaved && content !== app.currentContent) {
        app.currentContent = content;
      }
    } catch (e) {
      console.error('Failed to refresh the page the agent changed:', e);
    }
  }
}

/** The highest `seq` such that every event from the first held one to it is held. */
function lastContiguous(events: readonly SessionEvent[]): number {
  let last = events[0]?.seq ?? 0;
  for (const e of events) {
    if (e.seq > last + 1) break;
    last = e.seq;
  }
  return last;
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export const agentStore = new AgentStore();

/** Start the store with the window; call once. */
export function initAgentStore(): void {
  void agentStore.init();
}
