import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EDIT_APPROVAL, log } from './fixtures';
import type { AgentInfo, SessionEvent, SessionInfo } from './types';

// The Tauri bridge, scripted: `commands` answers `invoke`, `emit` plays what
// the desktop would forward from the daemon.
const commands: Record<string, (args: Record<string, unknown>) => unknown> = {};
const calls: { command: string; args: Record<string, unknown> }[] = [];
const listeners = new Map<string, (e: { payload: unknown }) => void>();

vi.mock('@tauri-apps/api/core', () => ({
  invoke: async (command: string, args: Record<string, unknown> = {}) => {
    calls.push({ command, args });
    const handler = commands[command];
    if (!handler) throw { code: 'failed', message: `unscripted command ${command}` };
    const result = handler(args);
    if (result instanceof Error) throw { code: 'failed', message: result.message };
    return result;
  },
}));
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, cb: (e: { payload: unknown }) => void) => {
    listeners.set(name, cb);
    return () => listeners.delete(name);
  },
}));
vi.mock('../stores.svelte', () => ({
  app: {
    activeVaultId: 'v1',
    agentStatus: 'disconnected',
    pages: [{ uuid: 'p-vendor', title: 'Vendor onboarding', virtualPath: null }],
    currentUuid: null as string | null,
    currentContent: '',
    pageUnsaved: false,
  },
  loadPages: vi.fn(async () => {}),
  loadVaultObjects: vi.fn(async () => {}),
}));

const { app } = await import('../stores.svelte');
const { AgentStore } = await import('./store.svelte');

const AGENTS: AgentInfo[] = [
  { agent: 'opencode', available: true, logged_in: true },
  { agent: 'claude', available: false, reason: 'not found' },
];
const session = (id: string, state: SessionInfo['state'] = 'idle'): SessionInfo => ({
  id,
  vault: 'v1',
  agent: 'opencode',
  title: id,
  state,
  created_at: '2026-11-18T10:00:00Z',
  updated_at: '2026-11-18T10:00:00Z',
  resumable: true,
  sandboxed: true,
});

function emit(name: string, payload: unknown) {
  listeners.get(name)!({ payload });
}
function live(sessionId: string, events: SessionEvent[]) {
  for (const event of events) emit('agent-event', { kind: 'session', vault: 'v1', session: sessionId, event });
}
async function settle() {
  await vi.advanceTimersByTimeAsync(100);
}

let store: InstanceType<typeof AgentStore>;

beforeEach(async () => {
  vi.useFakeTimers();
  calls.length = 0;
  listeners.clear();
  for (const k of Object.keys(commands)) delete commands[k];
  app.agentStatus = 'disconnected';
  app.currentUuid = null;
  app.pageUnsaved = false;
  commands.daemon_status = () => ({ state: 'connected' });
  commands.agent_list = () => AGENTS;
  commands.approval_list = () => [];
  commands.vault_agent_permission_get = () => 'approve';
  commands.vault_agent_host_get = () => ({ enabled: false, paths: [] });
  commands.session_list = () => [session('s1')];
  commands.session_events = () => log({ type: 'state', state: 'idle' });
  store = new AgentStore();
  await store.init();
  await settle();
});

afterEach(() => {
  store.dispose();
  vi.useRealTimers();
});

describe('AgentStore', () => {
  it('loads agents, the vault permission and the newest live session on connect', () => {
    expect(store.connection.state).toBe('connected');
    expect(store.agent).toBe('opencode');
    expect(store.permission).toBe('approve');
    expect(store.activeId).toBe('s1');
    expect(app.agentStatus).toBe('connected');
    expect(store.panelView).toBe('ready');
  });

  it('keeps a changed model as the default for new sessions', async () => {
    commands.session_list = () => [
      {
        ...session('s1'),
        choices: [
          { id: 'model', kind: 'model', current: 'a', values: [{ value: 'a', name: 'A' }, { value: 'b', name: 'B' }] },
        ],
      },
    ];
    emit('agent-event', { kind: 'resync' });
    await settle();
    commands.session_option_set = () => [];
    commands.agent_options = () => ({ choices: [], defaults: { effort: 'high' }, known: true });
    commands.agent_defaults_set = () => ({ choices: [], defaults: {}, known: true });

    await store.setSessionOption('model', 'b');

    const saved = calls.filter((c) => c.command === 'agent_defaults_set').at(-1);
    expect(saved?.args).toMatchObject({ agent: 'opencode', model: 'b', effort: 'high' });
  });

  it('shows the daemon-unavailable view and the hollow mark when the connection drops', () => {
    emit('agent-connection', { state: 'unavailable', message: 'no daemon' });
    expect(store.panelView).toBe('daemon_unavailable');
    expect(store.connection.message).toBe('no daemon');
    expect(app.agentStatus).toBe('disconnected');
  });

  it('reads the approvals, the sessions and the open feed again when the daemon says it dropped events', async () => {
    const count = (command: string) => calls.filter((c) => c.command === command).length;
    const before = { approvals: count('approval_list'), sessions: count('session_list'), events: count('session_events') };
    emit('agent-event', { kind: 'resync' });
    await settle();
    expect(count('approval_list')).toBe(before.approvals + 1);
    expect(count('session_list')).toBe(before.sessions + 1);
    expect(count('session_events')).toBe(before.events + 1);
    const last = calls.filter((c) => c.command === 'session_events').at(-1)!;
    expect(last.args.session).toBe('s1');
  });

  it('keeps the note the desktop gives after replacing an older daemon, until the next status', () => {
    const note = "Restarted Cerbo's background service after an update";
    emit('agent-connection', { state: 'connected', daemon_version: '0.1.0', notice: note });
    expect(store.connection.notice).toBe(note);
    emit('agent-connection', { state: 'unavailable', message: 'no daemon' });
    expect(store.connection.notice).toBeUndefined();
  });

  it('reloads after a reconnect', async () => {
    emit('agent-connection', { state: 'unavailable' });
    const before = calls.filter((c) => c.command === 'session_list').length;
    emit('agent-connection', { state: 'connected' });
    await settle();
    expect(store.connection.state).toBe('connected');
    expect(calls.filter((c) => c.command === 'session_list').length).toBe(before + 1);
  });

  it('builds the feed from live events, batching a stream', async () => {
    live('s1', [
      { seq: 2, at: '2026-11-18T10:01:00Z', body: { type: 'user_message', text: 'hi', context: [] } },
      { seq: 3, at: '2026-11-18T10:01:01Z', body: { type: 'state', state: 'working' } },
      { seq: 4, at: '2026-11-18T10:01:02Z', body: { type: 'agent_text', text: 'Hel' } },
      { seq: 5, at: '2026-11-18T10:01:02Z', body: { type: 'agent_text', text: 'lo' } },
    ]);
    await settle();
    expect(store.view.items.map((i) => i.kind)).toEqual(['user', 'agent']);
    expect(store.view.items[1]).toMatchObject({ text: 'Hello' });
    expect(store.working).toBe(true);
    expect(app.agentStatus).toBe('working');
  });

  it('marks the tab at once when an approval arrives, and clears it when answered', () => {
    emit('agent-event', { kind: 'approval_requested', approval: EDIT_APPROVAL });
    expect(app.agentStatus).toBe('approval');
    emit('agent-event', { kind: 'approval_resolved', vault: 'v1', approval: 137, outcome: 'approved' });
    expect(app.agentStatus).toBe('connected');
  });

  it("does not mark the tab for another vault's approval", () => {
    emit('agent-event', { kind: 'approval_requested', approval: { ...EDIT_APPROVAL, vault: 'v2' } });
    expect(app.agentStatus).toBe('connected');
  });

  it('answers an approval through the daemon', async () => {
    commands.approval_answer = () => null;
    await store.answerApproval(137, true);
    expect(calls.at(-1)).toEqual({ command: 'approval_answer', args: { approval: 137, approve: true } });
  });

  it('fetches the missing events when a live one skips ahead', async () => {
    live('s1', [{ seq: 4, at: 'x', body: { type: 'agent_text', text: 'c' } }]);
    await settle();
    const fetches = calls.filter((c) => c.command === 'session_events');
    expect(fetches.at(-1)!.args.afterSeq).toBe(1);
  });

  it('starts a session on the first message when none is live', async () => {
    commands.session_list = () => [];
    store.dispose();
    store = new AgentStore();
    await store.init();
    await settle();
    expect(store.activeId).toBeNull();
    commands.session_create = (args) => ({ ...session('s2', 'starting'), agent: args.agent });
    commands.session_send = () => null;
    commands.session_events = () => [];
    const sent = store.send('hello', [{ path: 'p-vendor', title: 'Vendor onboarding' }]);
    await settle();
    // The daemon refuses a message while the agent starts: nothing is sent yet.
    expect(calls.some((c) => c.command === 'session_send')).toBe(false);
    live('s2', [{ seq: 1, at: 'x', body: { type: 'state', state: 'idle' } }]);
    await settle();
    await expect(sent).resolves.toBe(true);
    expect(calls.find((c) => c.command === 'session_create')!.args).toMatchObject({ vault: 'v1', agent: 'opencode' });
    expect(calls.at(-1)).toEqual({
      command: 'session_send',
      args: { session: 's2', text: 'hello', context: [{ path: 'p-vendor', title: 'Vendor onboarding' }], open: {} },
    });
  });

  it('shows the new chat immediately while the daemon is still creating the session', async () => {
    let resolveCreate: (info: SessionInfo) => void = () => {};
    commands.session_create = () => new Promise<SessionInfo>((resolve) => (resolveCreate = resolve));
    commands.session_events = () => [];
    commands.session_end = () => null;

    const pending = store.newSession();
    expect(store.creating).toBe('opencode');
    expect(store.activeId).toBeNull();
    expect(store.initializing).toBe(true);
    expect(store.busy).toBe(true);
    expect(store.view.items).toEqual([]);
    // A second click while creating starts nothing.
    await expect(store.newSession()).resolves.toBeNull();

    resolveCreate(session('s2', 'starting'));
    await pending;
    expect(store.creating).toBeNull();
    expect(store.activeId).toBe('s2');
    expect(store.starting).toBe(true);
    expect(store.initializing).toBe(true);
    expect(store.initializingAgent).toBe('opencode');
    expect(calls.some((c) => c.command === 'session_end' && c.args.session === 's1')).toBe(true);

    live('s2', [{ seq: 1, at: 'x', body: { type: 'state', state: 'idle' } }]);
    await settle();
    expect(store.starting).toBe(false);
    expect(store.initializing).toBe(false);
  });

  it('restores the previous chat and shows the error when creating a session fails', async () => {
    let rejectCreate: (e: Error) => void = () => {};
    commands.session_create = () => new Promise<SessionInfo>((_resolve, reject) => (rejectCreate = reject));
    const previousItems = store.view.items;
    const pending = store.newSession();
    expect(store.activeId).toBeNull();
    expect(store.creating).toBe('opencode');
    rejectCreate(new Error('the agent is unavailable'));
    await pending;
    expect(store.creating).toBeNull();
    expect(store.busy).toBe(false);
    expect(store.activeId).toBe('s1');
    expect(store.error).toContain('the agent is unavailable');
    expect(store.view.items).toEqual(previousItems);
  });

  it('changing the agent starts a new session and ends the old one', async () => {
    commands.session_create = (args) => ({ ...session('s2', 'idle'), agent: args.agent });
    commands.session_end = () => null;
    commands.session_events = () => [];
    await store.chooseAgent('claude');
    expect(store.activeId).toBe('s2');
    expect(calls.some((c) => c.command === 'session_end' && c.args.session === 's1')).toBe(true);
  });

  it('picking a signed-out agent starts no session and leaves no sign-in error', async () => {
    commands.agent_list = () => [...AGENTS, { agent: 'agilo', available: true, logged_in: false }];
    await store.refreshAgents();
    commands.session_create = () => new Error('Agilo is not signed in: set up Agilo in the agent panel');
    await store.chooseAgent('agilo');
    expect(calls.some((c) => c.command === 'session_create')).toBe(false);
    expect(store.error).toBeNull();
    expect(store.panelView).toBe('not_logged_in');
  });

  it('clears a sign-in error once the agent list says the agent is signed in', async () => {
    commands.agent_list = () => [...AGENTS, { agent: 'agilo', available: true, logged_in: false }];
    await store.refreshAgents();
    await store.chooseAgent('agilo');
    store.error = 'Agilo is not signed in: set up Agilo in the agent panel';
    commands.agent_list = () => [...AGENTS, { agent: 'agilo', available: true, logged_in: true }];
    await store.refreshAgents();
    expect(store.error).toBeNull();
    expect(store.panelView).toBe('ready');
  });

  it('keeps other errors when the agent list is refreshed', async () => {
    store.error = 'the vault is locked';
    await store.refreshAgents();
    expect(store.error).toBe('the vault is locked');
  });

  it('queues messages while the agent works and sends one per turn when it is free', async () => {
    commands.session_send = () => null;
    const sends = () => calls.filter((c) => c.command === 'session_send').map((c) => c.args.text);
    live('s1', [{ seq: 2, at: 'x', body: { type: 'state', state: 'working' } }]);
    await settle();
    await expect(store.submit('first', [])).resolves.toBe(true);
    await expect(store.submit('second', [])).resolves.toBe(true);
    expect(sends()).toEqual([]);
    expect(store.activeQueue.map((q) => q.text)).toEqual(['first', 'second']);

    live('s1', [{ seq: 3, at: 'x', body: { type: 'state', state: 'idle' } }]);
    await settle();
    expect(sends()).toEqual(['first']);
    expect(store.activeQueue.map((q) => q.text)).toEqual(['second']);
    // The echo of the message comes before the turn's state: still one at a time.
    live('s1', [{ seq: 4, at: 'x', body: { type: 'user_message', text: 'first', context: [] } }]);
    await settle();
    expect(sends()).toEqual(['first']);

    live('s1', [
      { seq: 5, at: 'x', body: { type: 'state', state: 'working' } },
      { seq: 6, at: 'x', body: { type: 'state', state: 'idle' } },
    ]);
    await settle();
    expect(sends()).toEqual(['first', 'second']);
    expect(store.activeQueue).toEqual([]);
  });

  it('a message written right after a send waits for that turn', async () => {
    commands.session_send = () => null;
    await store.submit('one', []);
    await store.submit('two', []);
    expect(calls.filter((c) => c.command === 'session_send').map((c) => c.args.text)).toEqual(['one']);
    expect(store.activeQueue.map((q) => q.text)).toEqual(['two']);
  });

  it('sends the files of a message as base64, and keeps those of a waiting one', async () => {
    const shot = { id: 1, name: 'shot.png', mimeType: 'image/png', size: 4, blob: new Blob([new Uint8Array([137, 80, 78, 71])]) };
    commands.session_send = () => null;
    commands.session_cancel = () => null;
    await expect(store.submit('', [], [shot])).resolves.toBe(true);
    await settle();
    expect(calls.find((c) => c.command === 'session_send')!.args).toMatchObject({
      session: 's1',
      text: '',
      attachments: [{ name: 'shot.png', mime_type: 'image/png', data: 'iVBORw==' }],
    });
    // The turn of that message runs: the next one waits with its file.
    await store.submit('next', [], [{ ...shot, id: 2 }]);
    expect(calls.filter((c) => c.command === 'session_send')).toHaveLength(1);
    const held = await store.cancel();
    expect(held.map((q) => q.attachments?.map((a) => a.id))).toEqual([[2]]);
  });

  it('drops a queued message on request, and returns the queue on cancel', async () => {
    commands.session_cancel = () => null;
    live('s1', [{ seq: 2, at: 'x', body: { type: 'state', state: 'working' } }]);
    await settle();
    await store.submit('a', []);
    await store.submit('b', []);
    await store.submit('c', []);
    store.unqueue(store.activeQueue[1].id);
    expect(store.activeQueue.map((q) => q.text)).toEqual(['a', 'c']);
    const held = await store.cancel();
    expect(held.map((q) => q.text)).toEqual(['a', 'c']);
    expect(store.activeQueue).toEqual([]);
    expect(calls.at(-1)).toEqual({ command: 'session_cancel', args: { session: 's1' } });
  });

  it('keeps a queued message whose send failed at the head of the queue', async () => {
    commands.session_send = () => new Error('the daemon is gone');
    live('s1', [{ seq: 2, at: 'x', body: { type: 'state', state: 'working' } }]);
    await settle();
    await store.submit('kept', []);
    live('s1', [{ seq: 3, at: 'x', body: { type: 'state', state: 'idle' } }]);
    await settle();
    expect(store.error).toBe('the daemon is gone');
    expect(store.activeQueue.map((q) => q.text)).toEqual(['kept']);
  });

  it('shows a failed send as an error', async () => {
    commands.session_send = () => new Error('the session ended');
    await expect(store.send('hello', [])).resolves.toBe(false);
    expect(store.error).toBe('the session ended');
  });

  it('refreshes the open page when the agent changed it and it is clean', async () => {
    app.currentUuid = 'p-vendor';
    app.currentContent = 'old';
    commands.page_read = () => 'new';
    live('s1', [{ seq: 2, at: 'x', body: { type: 'page_changed', path: 'p-vendor' } }]);
    await settle();
    expect(app.currentContent).toBe('new');
  });

  it('leaves the open page alone while it has unsaved edits', async () => {
    app.currentUuid = 'p-vendor';
    app.currentContent = 'old';
    app.pageUnsaved = true;
    commands.page_read = () => 'new';
    live('s1', [{ seq: 2, at: 'x', body: { type: 'page_changed', path: 'p-vendor' } }]);
    await settle();
    expect(app.currentContent).toBe('old');
  });

  it('sets the permission through the registry call', async () => {
    commands.vault_agent_permission_set = (args) => args.level;
    await store.setPermission('auto');
    expect(store.permission).toBe('auto');
    expect(calls.at(-1)).toEqual({ command: 'vault_agent_permission_set', args: { vaultId: 'v1', level: 'auto' } });
  });

  it('loads host access with the vault and keeps it off when the registry cannot say', async () => {
    expect(store.host).toEqual({ enabled: false, paths: [] });
    commands.vault_agent_host_get = () => ({ enabled: true, paths: [{ path: '/data/out', write: true }] });
    await store.loadHost();
    expect(store.host).toEqual({ enabled: true, paths: [{ path: '/data/out', write: true }] });
    commands.vault_agent_host_get = () => 'garbage';
    await store.loadHost();
    expect(store.host).toEqual({ enabled: false, paths: [] });
  });

  it('turns host access on, adds and removes a path through the registry calls', async () => {
    commands.vault_agent_host_set_enabled = (args) => ({ enabled: args.enabled, paths: [] });
    await store.setHostEnabled(true);
    expect(store.host.enabled).toBe(true);
    expect(calls.at(-1)).toEqual({ command: 'vault_agent_host_set_enabled', args: { vaultId: 'v1', enabled: true } });

    commands.vault_agent_host_path_add = (args) => ({
      enabled: true,
      paths: [{ path: args.path, write: args.write }],
      warning: 'covers your whole home folder',
    });
    await store.addHostPath('/home/me', true);
    expect(store.host.paths).toEqual([{ path: '/home/me', write: true }]);
    expect(store.hostWarning).toMatch(/home folder/);
    expect(calls.at(-1)).toEqual({ command: 'vault_agent_host_path_add', args: { vaultId: 'v1', path: '/home/me', write: true } });

    commands.vault_agent_host_path_remove = () => ({ enabled: true, paths: [] });
    await store.removeHostPath('/home/me');
    expect(store.host.paths).toEqual([]);
    expect(store.hostWarning).toBeNull();
  });

  it('shows a refused path as the panel error and leaves the list alone', async () => {
    commands.vault_agent_host_path_add = () => {
      throw 'cannot allow /home/me/.ssh: it holds credentials';
    };
    await store.addHostPath('/home/me/.ssh', false);
    expect(store.error).toMatch(/credentials/);
    expect(store.host).toEqual({ enabled: false, paths: [] });
  });

  it('keeps the open session on reconnect and refetches only after its last seq', async () => {
    emit('agent-connection', { state: 'unavailable' });
    commands.session_events = (args) => (args.afterSeq === 1 ? log({ type: 'state', state: 'idle' }).map((e) => ({ ...e, seq: 2 })) : []);
    const before = calls.filter((c) => c.command === 'session_events').length;
    emit('agent-connection', { state: 'connected' });
    await settle();
    expect(store.activeId).toBe('s1');
    const fetches = calls.filter((c) => c.command === 'session_events').slice(before);
    expect(fetches.map((c) => c.args.afterSeq)).toEqual([1]);
    expect(store.view.lastSeq).toBe(2);
  });

  it('resyncs on a resync event: events after the last seq and the approval list', async () => {
    commands.approval_list = () => [EDIT_APPROVAL];
    calls.length = 0;
    emit('agent-event', { kind: 'resync' });
    await settle();
    expect(calls.some((c) => c.command === 'approval_list')).toBe(true);
    expect(calls.find((c) => c.command === 'session_events')!.args.afterSeq).toBe(1);
    expect(store.activeId).toBe('s1');
    expect(store.pendingIds.has(137)).toBe(true);
  });

  it('prefers the listed state when the session ended, even if the feed says working', async () => {
    live('s1', [{ seq: 2, at: 'x', body: { type: 'state', state: 'working' } }]);
    await settle();
    expect(store.working).toBe(true);
    commands.session_list = () => [session('s1', 'ended')];
    await store.refreshSessions();
    expect(store.sessionState).toBe('ended');
    expect(store.working).toBe(false);
  });
});
