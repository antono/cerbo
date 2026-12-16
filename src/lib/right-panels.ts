/**
 * The registry of right panel sub-panels (change `add-right-panel-tabs`,
 * spec `desktop-right-panel`, design D1). The tab strip, the hotkeys and the
 * command palette entries are all generated from `RIGHT_PANELS`, so a new
 * sub-panel is one entry here plus its component in the host.
 *
 * Pure: no Svelte components here (the host maps ids to components), so
 * vitest runs it without a DOM.
 */

import { Bot, History, List, Paperclip, TextQuote } from 'lucide-svelte';
import type { Hotkey } from './actions';
import { IS_MOBILE } from './platform';

export type RightPanelId = 'attachments' | 'links' | 'outline' | 'agent' | 'history';

/** What the Agent tab's status mark shows (spec "Tab badges"). */
export type AgentStatus = 'connected' | 'working' | 'approval' | 'disconnected';

export interface RightPanelDef {
  id: RightPanelId;
  /** Tab name: tooltip, accessible name and "Show <label>" command. */
  label: string;
  icon: typeof List;
  /** Layout-independent: `Ctrl+Alt+1` (`Cmd+Alt+1` on Mac) and so on. */
  hotkey: Hotkey;
  /** Which badge the tab carries, if any. */
  badge?: 'count' | 'status';
  /** Left out of a mobile build (`IS_MOBILE`). */
  desktopOnly?: boolean;
}

/** Every sub-panel of any build, in tab order: left to right in the strip. */
const PANEL_REGISTRY: readonly RightPanelDef[] = [
  { id: 'attachments', label: 'Attachments', icon: Paperclip, hotkey: { mod: true, alt: true, code: 'Digit1' }, badge: 'count' },
  { id: 'links', label: 'Links', icon: List, hotkey: { mod: true, alt: true, code: 'Digit2' } },
  { id: 'outline', label: 'Outline', icon: TextQuote, hotkey: { mod: true, alt: true, code: 'Digit3' } },
  // The agent runs in cerboid, a separate program a phone cannot start.
  { id: 'agent', label: 'Agent', icon: Bot, hotkey: { mod: true, alt: true, code: 'Digit4' }, badge: 'status', desktopOnly: true },
  // Last, so the older tabs keep their hotkeys.
  { id: 'history', label: 'History', icon: History, hotkey: { mod: true, alt: true, code: 'Digit5' } },
];

/** The sub-panels this build shows; `mobile` is for tests. */
export function rightPanelsFor(mobile: boolean): readonly RightPanelDef[] {
  return PANEL_REGISTRY.filter((p) => !(mobile && p.desktopOnly));
}

/** The tabs of this build, in order. */
export const RIGHT_PANELS: readonly RightPanelDef[] = rightPanelsFor(IS_MOBILE);

/** The tab shown when nothing valid is saved. */
export const DEFAULT_RIGHT_PANEL: RightPanelId = 'links';

export function rightPanelById(id: RightPanelId): RightPanelDef {
  const panel = RIGHT_PANELS.find((p) => p.id === id);
  if (!panel) throw new Error(`Unknown right panel: ${id}`);
  return panel;
}

/** A saved or incoming value as a tab id; anything unknown is Links. */
export function parseRightPanel(value: unknown): RightPanelId {
  return RIGHT_PANELS.find((p) => p.id === value)?.id ?? DEFAULT_RIGHT_PANEL;
}

/** What a tab badge shows. */
export type TabBadge =
  | { kind: 'count'; value: number; label: string }
  | { kind: 'status'; status: AgentStatus; label: string };

export const AGENT_STATUS_LABELS: Record<AgentStatus, string> = {
  connected: 'Agent connected',
  working: 'Agent working',
  approval: 'Agent waiting for approval',
  disconnected: 'Agent not connected',
};

/** The badge of tab `id`, or null: attachments show a count above zero, the agent its status. */
export function tabBadge(id: RightPanelId, state: { attachmentCount: number; agentStatus: AgentStatus }): TabBadge | null {
  const def = rightPanelById(id);
  if (def.badge === 'count') {
    const n = state.attachmentCount;
    return n > 0 ? { kind: 'count', value: n, label: `${n} ${n === 1 ? 'attachment' : 'attachments'}` } : null;
  }
  if (def.badge === 'status') {
    return { kind: 'status', status: state.agentStatus, label: AGENT_STATUS_LABELS[state.agentStatus] };
  }
  return null;
}

/** The count as drawn in the badge: `99+` instead of a wide number. */
export function badgeText(value: number): string {
  return value > 99 ? '99+' : String(value);
}

/** What a tab's hotkey or command does (spec "Tab hotkeys and commands"). */
export type TabShortcutOutcome = 'show' | 'select' | 'hide';

/**
 * Hidden panel: show it with the tab selected. Shown with another tab: select
 * the tab. Shown with this tab already selected: hide the panel.
 */
export function tabShortcutOutcome(
  id: RightPanelId,
  state: { panelShown: boolean; selected: RightPanelId },
): TabShortcutOutcome {
  if (!state.panelShown) return 'show';
  return state.selected === id ? 'hide' : 'select';
}

/** Every tab: what a page shows. */
export const ALL_RIGHT_PANELS: readonly RightPanelId[] = RIGHT_PANELS.map((p) => p.id);

/**
 * The tabs of an object whose kind names none (an attachment in its viewer):
 * what works for any object, by its UUID.
 */
export const DEFAULT_OBJECT_PANELS: readonly RightPanelId[] = ['links', 'agent', 'history'];

/** The registry entries of `ids`, in strip order; unknown ids are dropped. */
export function panelsOf(ids: readonly RightPanelId[]): RightPanelDef[] {
  return RIGHT_PANELS.filter((p) => ids.includes(p.id));
}

/**
 * The tab drawn as selected: the remembered one when this object has it,
 * else the Agent tab, else the object's first tab. The remembered tab is kept
 * for the next object that has it.
 */
export function shownTab(selected: RightPanelId, ids: readonly RightPanelId[]): RightPanelId {
  if (ids.includes(selected)) return selected;
  if (ids.includes('agent')) return 'agent';
  return panelsOf(ids)[0]?.id ?? selected;
}

/** The next tab in the strip for ArrowLeft/ArrowRight/Home/End, or null for other keys. */
export function tabForKey(
  key: string,
  current: RightPanelId,
  ids: readonly RightPanelId[] = ALL_RIGHT_PANELS,
): RightPanelId | null {
  const strip = panelsOf(ids);
  const n = strip.length;
  if (n === 0) return null;
  const i = Math.max(0, strip.findIndex((p) => p.id === current));
  switch (key) {
    case 'ArrowRight':
      return strip[(i + 1) % n].id;
    case 'ArrowLeft':
      return strip[(i - 1 + n) % n].id;
    case 'Home':
      return strip[0].id;
    case 'End':
      return strip[n - 1].id;
    default:
      return null;
  }
}
