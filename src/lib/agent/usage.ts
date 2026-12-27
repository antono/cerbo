/**
 * What the context pill shows (change `agent-context-pill`): pure, so it is
 * tested without the panel.
 */

import type { UsageReport } from './types';

export type UsageLevel = 'ok' | 'filling' | 'full';

export interface PillView {
  /** "37%", or the tokens ("74k") when the window's size is unknown. */
  text: string;
  /** 0..100 when the size is known. */
  percent: number | null;
  level: UsageLevel;
  /** The pill's tooltip and accessible name. */
  title: string;
}

/** 137 → "137", 74000 → "74k", 1250000 → "1.3M". */
export function tokens(n: number): string {
  if (n < 1000) return String(n);
  if (n < 10_000) return `${(n / 1000).toFixed(1).replace(/\.0$/, '')}k`;
  if (n < 1_000_000) return `${Math.round(n / 1000)}k`;
  return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, '')}M`;
}

export function pillView(u: UsageReport): PillView {
  if (!u.size) {
    return { text: tokens(u.used), percent: null, level: 'ok', title: `Context: ${tokens(u.used)} tokens` };
  }
  const percent = Math.min(100, Math.round((u.used / u.size) * 100));
  const level: UsageLevel = percent >= 90 ? 'full' : percent >= 70 ? 'filling' : 'ok';
  return { text: `${percent}%`, percent, level, title: `Context: ${tokens(u.used)} of ${tokens(u.size)} tokens` };
}

export interface SummaryRow {
  label: string;
  value: string;
}

/** The rows under the window's use: what the session spent and its cost. */
export function summaryRows(u: UsageReport): SummaryRow[] {
  const rows: SummaryRow[] = [];
  if (u.spent !== undefined) rows.push({ label: 'Spent in this session', value: tokens(u.spent) });
  if (u.cost_micro_usd !== undefined) rows.push({ label: 'Cost', value: `$${(u.cost_micro_usd / 1_000_000).toFixed(2)}` });
  return rows;
}

/** A part's colour family (design tokens `--ctx-*`). */
export type PartTone = 'indigo' | 'violet' | 'sky' | 'emerald' | 'amber' | 'pink';

const KNOWN_TONES: Record<string, PartTone> = {
  'system prompt': 'indigo',
  system: 'indigo',
  tools: 'violet',
  'tool definitions': 'violet',
  conversation: 'sky',
  messages: 'sky',
  chat: 'sky',
  files: 'emerald',
  reasoning: 'amber',
  thinking: 'amber',
  media: 'pink',
};

const TONE_CYCLE: PartTone[] = ['indigo', 'violet', 'sky', 'emerald', 'amber', 'pink'];

/** The same label always gets the same colour; the known ones get their own hue. */
export function partTone(label: string): PartTone {
  const known = KNOWN_TONES[label.trim().toLowerCase()];
  if (known) return known;
  let hash = 0;
  for (const ch of label) hash = (hash * 31 + ch.codePointAt(0)!) | 0;
  return TONE_CYCLE[Math.abs(hash) % TONE_CYCLE.length];
}

export interface PartRow {
  label: string;
  tokens: string;
  /** The unformatted token count, for the bars. */
  count: number;
  /** Share of what the parts add up to, in whole percent. */
  share: number;
  tone: PartTone;
}

/** The parts, biggest first, with their share of what they add up to. */
export function partRows(u: UsageReport): PartRow[] {
  const parts = u.parts ?? [];
  const total = parts.reduce((a, p) => a + p.tokens, 0);
  return [...parts]
    .sort((a, b) => b.tokens - a.tokens)
    .map((p) => ({
      label: p.label,
      tokens: tokens(p.tokens),
      count: p.tokens,
      share: total ? Math.round((p.tokens / total) * 100) : 0,
      tone: partTone(p.label),
    }));
}

export interface BarSegment {
  key: string;
  label: string;
  /** Width weight of the window/share bar, in percent of the whole. */
  share: number;
  tone: PartTone | 'used' | 'other' | 'free';
  tokens: string;
}

/**
 * The proportional bar across the window: each part in its colour, what the
 * parts miss of the used tokens as "Other", and the window's free room. Without
 * a size the bar spans what is in use. Without parts one segment shows the use.
 */
export function barSegments(u: UsageReport): BarSegment[] {
  const parts = partRows(u);
  const partsSum = (u.parts ?? []).reduce((a, p) => a + Math.max(0, p.tokens), 0);
  const size = u.size && u.size > 0 ? u.size : 0;
  const used = Math.max(0, u.used);
  const filled = Math.max(used, partsSum);
  const total = size || filled;
  if (!total) return [];

  const segments: BarSegment[] = [];
  if (parts.length) {
    for (const part of parts) {
      if (part.count <= 0) continue;
      segments.push({
        key: `part:${part.label}`,
        label: part.label,
        share: (part.count / total) * 100,
        tone: part.tone,
        tokens: part.tokens,
      });
    }
    const other = filled - partsSum;
    if (other > 0) {
      segments.push({ key: 'other', label: 'Other', share: (other / total) * 100, tone: 'other', tokens: tokens(other) });
    }
  } else if (filled > 0) {
    segments.push({ key: 'used', label: 'In use', share: (filled / total) * 100, tone: 'used', tokens: tokens(filled) });
  }
  if (size) {
    const free = Math.max(0, size - filled);
    if (free > 0) {
      segments.push({ key: 'free', label: 'Free', share: (free / total) * 100, tone: 'free', tokens: tokens(free) });
    }
  }
  return segments;
}
