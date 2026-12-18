/**
 * Model and effort choices of agents (change `add-agent-model-choice`):
 * what the session header and the settings offer.
 */
import type { AgentChoice, AgentChoiceKind, AgentOptionsInfo, ChoiceValue, SessionState } from './types';

/**
 * The value of a settings choice that keeps the agent's own default (not
 * empty: a select treats an empty value as none chosen).
 */
export const AGENT_DEFAULT = ':agent-default';
export const AGENT_DEFAULT_LABEL = "Agent's default";

export const KIND_LABEL: Record<AgentChoiceKind, string> = { model: 'Model', effort: 'Effort' };

/** An option of a choice list: the value and what the person reads. */
export interface ChoiceOption {
  value: string;
  label: string;
  hint?: string;
}

/** The choice of `kind`, if the agent offers one. */
export function choiceOf(choices: readonly AgentChoice[] | null | undefined, kind: AgentChoiceKind): AgentChoice | null {
  return choices?.find((c) => c.kind === kind) ?? null;
}

function option(v: ChoiceValue): ChoiceOption {
  // A model's id is shown under its name when they differ, so both can be searched.
  const hint = v.description ?? (v.name !== v.value ? v.value : undefined);
  return { value: v.value, label: v.name, hint };
}

/** The options of a session choice; the current value is listed even if the agent omits it. */
export function sessionOptions(choice: AgentChoice): ChoiceOption[] {
  const options = choice.values.map(option);
  if (choice.current && !options.some((o) => o.value === choice.current)) {
    options.unshift({ value: choice.current, label: choice.current });
  }
  return options;
}

/**
 * The options of a settings choice: the agent's default first, then what the
 * agent offered; a stored default it no longer lists stays visible.
 */
export function settingsOptions(info: AgentOptionsInfo | null, kind: AgentChoiceKind): ChoiceOption[] {
  const options: ChoiceOption[] = [{ value: AGENT_DEFAULT, label: AGENT_DEFAULT_LABEL }];
  const choice = choiceOf(info?.choices, kind);
  for (const v of choice?.values ?? []) {
    if (v.value !== AGENT_DEFAULT) options.push(option(v));
  }
  const stored = info?.defaults[kind];
  if (stored && !options.some((o) => o.value === stored)) {
    options.push({ value: stored, label: stored, hint: 'Not offered by the agent now' });
  }
  return options;
}

/** The stored default of `kind`, or the agent's default. */
export function storedDefault(info: AgentOptionsInfo | null, kind: AgentChoiceKind): string {
  return info?.defaults[kind] ?? AGENT_DEFAULT;
}

/** A settings value as stored: none for the agent's default. */
export function toStored(value: string | undefined): string | undefined {
  return value && value !== AGENT_DEFAULT ? value : undefined;
}

/** Whether a session in `state` can change its choices (the agent runs). */
export function canChoose(state: SessionState | null): boolean {
  return state === 'idle' || state === 'working';
}

/** The options whose label, id or hint contain `query`, case-insensitive. */
export function filterOptions(options: readonly ChoiceOption[], query: string): ChoiceOption[] {
  const q = query.trim().toLowerCase();
  if (!q) return [...options];
  return options.filter((o) => [o.label, o.value, o.hint ?? ''].some((t) => t.toLowerCase().includes(q)));
}
