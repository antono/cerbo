/**
 * Mirror of the agent-session part of the daemon protocol, field for field.
 * The source of truth is `core/src/rpc/mod.rs` (PROTOCOL_VERSION 4): the wire
 * uses snake_case, so these types do too. Optional Rust fields (`Option`,
 * skipped when none) are optional here. Change both files together.
 */
import type { AttachmentInfo } from './attachments';
import type { OpenState } from './open-state';

export type AgentKind = "opencode" | "claude" | "agilo" | "codex" | "antigravity";

export interface AgentInfo {
  agent: AgentKind;
  available: boolean;
  reason?: string;
  path?: string;
  version?: string;
  logged_in?: boolean;
}

/** What an `AgentChoice` chooses: ACP config option category `model` or `thought_level`. */
export type AgentChoiceKind = "model" | "effort";

export interface ChoiceValue {
  value: string;
  name: string;
  description?: string;
}

/** A model or effort choice an agent offers (change `add-agent-model-choice`). */
export interface AgentChoice {
  /** The agent's config option id, what `session_option_set` names. */
  id: string;
  kind: AgentChoiceKind;
  current?: string;
  values: ChoiceValue[];
}

/** An agent's defaults for new sessions; absent: the agent's own. */
export interface AgentDefaults {
  model?: string;
  effort?: string;
}

/** What `agent_options` answers. */
export interface AgentOptionsInfo {
  choices: AgentChoice[];
  defaults: AgentDefaults;
  /** False before the agent's first session: `choices` is empty. */
  known: boolean;
}

export type SessionState = "starting" | "idle" | "working" | "ended" | "failed";

/**
 * What a message carries as context: an object (a page or any other), or a
 * passage quoted from one or from the agent chat.
 */
export interface PageRef {
  /** The object's UUID; the agent receives it as `cerbo://<vault>/<uuid>`. Empty for a quote from the chat. */
  path: string;
  title: string;
  /** The selected passage; the agent gets it and its source, not the whole object. */
  quote?: string;
  /** The person's comment on the quote; the agent gets it with the quote. */
  comment?: string;
}

export interface SessionInfo {
  id: string;
  /** Vault id. */
  vault: string;
  agent: AgentKind;
  title: string;
  state: SessionState;
  /** RFC 3339. */
  created_at: string;
  /** RFC 3339. */
  updated_at: string;
  resumable: boolean;
  sandboxed: boolean;
  warning?: string;
  /** The model and effort choices of a live session. */
  choices?: AgentChoice[];
}

export type ApprovalOutcome = "approved" | "rejected" | "timed_out" | "cancelled";

/** A pending approval: a vault change or, with `action: "tool"`, an agent tool. */
export interface ApprovalInfo {
  id: number;
  vault: string;
  vault_name: string;
  agent: string;
  /** `create`, `edit`, `rename`, `move`, `trash`, `link` or `tool`. */
  action: string;
  /** For `tool`: the session that asks. */
  session?: string;
  /** For `tool`: the agent's title for the call. */
  tool_title?: string;
  /** For `tool`: `read`, `edit`, `execute`, `fetch`, ... */
  tool_kind?: string;
  page?: string;
  summary: string;
  diff?: string;
  /** Unix seconds. */
  requested: number;
  /** Unix seconds. */
  deadline: number;
}

export type ResumeHow = "load" | "transcript";

export type SessionEventBody =
  | { type: "user_message"; text: string; context: PageRef[]; attachments?: AttachmentInfo[] }
  | { type: "agent_text"; text: string }
  | { type: "agent_thought"; text: string }
  | {
      type: "tool_call";
      id: string;
      title: string;
      kind: string;
      status: string;
      input_summary?: string;
    }
  | { type: "tool_update"; id: string; status: string; output_summary?: string; title?: string; input_summary?: string }
  | { type: "approval_requested"; approval: ApprovalInfo }
  | { type: "approval_resolved"; approval_id: number; outcome: ApprovalOutcome }
  /**
   * `files`: each text file the write changed, with its text around it (spec
   * `object-types`). `before` / `after`: `page.md`'s texts in feeds written
   * before `files` (change `agent-change-diff`).
   */
  | { type: "page_changed"; path: string; files?: { path: string; before: string; after: string }[]; before?: string; after?: string }
  | { type: "turn_ended"; stop_reason: string }
  | { type: "state"; state: SessionState; reason?: string; stderr_tail?: string }
  | { type: "resumed"; how: ResumeHow }
  | { type: "options"; choices: AgentChoice[] }
  | { type: "error"; message: string }
  | ({ type: "usage" } & UsageReport);

/** How full the context window is, as the agent reports it (change `agent-context-pill`). */
export interface UsageReport {
  /** Tokens in the window now. */
  used: number;
  /** The window's size, when the agent knows it. */
  size?: number;
  /** The session's cost in millionths of a US dollar. */
  cost_micro_usd?: number;
  /** Tokens spent in the session. */
  spent?: number;
  parts?: { label: string; tokens: number }[];
  /** The parts (and `used`, without the API's count) are estimates. */
  estimated?: boolean;
}

export interface SessionEvent {
  /** From 1, one more per event within a session. */
  seq: number;
  /** RFC 3339. */
  at: string;
  body: SessionEventBody;
}

/** The daemon event that carries a session event (`{"kind":"session",...}`). */
export interface SessionDaemonEvent {
  kind: "session";
  vault: string;
  session: string;
  event: SessionEvent;
}

/**
 * The daemon event sent to a connection that fell behind (`{"kind":"resync"}`):
 * events were dropped for it, so it reads the state again (`session_list`,
 * `session_events` after the last `seq` it holds, `approval_list`).
 */
export interface ResyncDaemonEvent {
  kind: "resync";
}

/** Calls, as `{method, params}`; the answer type is noted per call. */
export type AgentCall =
  | { method: "agent_list"; params: Record<string, never> } // AgentInfo[]
  // SessionInfo, at once, in the `starting` state: `idle` or `failed` follows as a `state` event
  | { method: "session_create"; params: { vault: string; agent: AgentKind; resume_from?: string } }
  | { method: "session_send"; params: { session: string; text: string; context: PageRef[]; open?: OpenState } } // null
  | { method: "session_cancel"; params: { session: string } } // null
  | { method: "session_option_set"; params: { session: string; option: string; value: string } } // AgentChoice[]
  | { method: "agent_options"; params: { agent: AgentKind } } // AgentOptionsInfo
  | { method: "agent_defaults_set"; params: { agent: AgentKind; model?: string; effort?: string } } // AgentOptionsInfo
  | { method: "session_end"; params: { session: string } } // null
  | { method: "session_list"; params: { vault?: string } } // SessionInfo[]
  | { method: "session_delete"; params: { session: string } } // null
  | { method: "session_events"; params: { session: string; after_seq?: number; limit: number } }; // SessionEvent[]
