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

/** Lowercase, accent-free alphanumeric words of a text. */
function searchWords(text: string): string[] {
  return text
    .normalize('NFKD')
    .replace(/\p{M}+/gu, '')
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);
}

type Searchable = {
  tokens: string[];
  compact: string;
  label: string;
  value: string;
  hint: string;
};

function searchable(o: ChoiceOption): Searchable {
  const fields = [o.label, o.value, o.hint ?? ''];
  const tokens = fields.flatMap(searchWords);
  const lower = fields.map((f) => f.normalize('NFKD').replace(/\p{M}+/gu, '').toLowerCase());
  return { tokens, compact: tokens.join(''), label: lower[0], value: lower[1], hint: lower[2] };
}

function isSubsequence(needle: string, haystack: string): boolean {
  let i = 0;
  for (const ch of haystack) {
    if (ch === needle[i]) i += 1;
    if (i === needle.length) return true;
  }
  return false;
}

/**
 * How tightly one query token matches an option:
 * 4 an exact word, 3 the start of a word, 2 inside a word (or joined words,
 * so `gpt5` finds `gpt-5`), 1 a fuzzy subsequence (a typo like `deepsek`), 0 none.
 */
function tokenScore(token: string, s: Searchable): number {
  let best = 0;
  for (const word of s.tokens) {
    if (word === token) return 4;
    if (word.startsWith(token)) best = Math.max(best, 3);
    else if (word.includes(token)) best = Math.max(best, 2);
  }
  if (best === 0 && s.compact.includes(token)) best = 2;
  if (best === 0 && token.length >= 2 && isSubsequence(token, s.compact)) best = 1;
  return best;
}

/**
 * Filter choices by a flexible search: every word of `query` must match some
 * part of the option (label, id or hint), in any order, ignoring case and
 * punctuation. Words match exact names, prefixes (`deeps` → `deepseek`),
 * substrings (`router` → `openrouter`) or a fuzzy subsequence for typos.
 * For each query word the tightest match found among the options wins, so
 * `go deepseek` and `deeps go` both find DeepSeek in OpenCode Go first (and
 * an exact word `go` does not drag in every `google` model).
 */
export function filterOptions(options: readonly ChoiceOption[], query: string): ChoiceOption[] {
  const q = query.trim();
  if (!q) return [...options];
  const lower = q.normalize('NFKD').replace(/\p{M}+/gu, '').toLowerCase();
  const words = searchWords(q);
  if (words.length === 0) {
    return options.filter((o) => [o.label, o.value, o.hint ?? ''].some((t) => t.toLowerCase().includes(lower)));
  }
  const items = options.map((option, index) => ({ option, index, s: searchable(option) }));
  const best = words.map((word) => Math.max(0, ...items.map(({ s }) => tokenScore(word, s))));
  if (best.some((score) => score === 0)) return [];
  const compactQuery = words.join('');
  const scored: { option: ChoiceOption; score: number; index: number }[] = [];
  for (const item of items) {
    let score = 0;
    let ok = true;
    for (let i = 0; i < words.length; i += 1) {
      const one = tokenScore(words[i], item.s);
      if (one < best[i]) {
        ok = false;
        break;
      }
      score += one;
    }
    if (!ok) continue;
    if (item.s.label === lower || item.s.value === lower) score += 10;
    else if (item.s.label.startsWith(lower) || item.s.value.startsWith(lower)) score += 3;
    if (item.s.compact.includes(compactQuery)) score += 1;
    scored.push({ option: item.option, score, index: item.index });
  }
  scored.sort((a, b) => b.score - a.score || a.index - b.index);
  return scored.map(({ option }) => option);
}
