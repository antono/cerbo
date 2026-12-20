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

/** The rows of the summary under the pill. */
export function summaryRows(u: UsageReport): SummaryRow[] {
  const rows: SummaryRow[] = [
    { label: 'In the window', value: u.size ? `${tokens(u.used)} of ${tokens(u.size)}` : tokens(u.used) },
  ];
  if (u.spent !== undefined) rows.push({ label: 'Spent in this session', value: tokens(u.spent) });
  if (u.cost_micro_usd !== undefined) rows.push({ label: 'Cost', value: `$${(u.cost_micro_usd / 1_000_000).toFixed(2)}` });
  return rows;
}

/** The parts, biggest first, with their share of what they add up to. */
export function partRows(u: UsageReport): { label: string; tokens: string; share: number }[] {
  const parts = u.parts ?? [];
  const total = parts.reduce((a, p) => a + p.tokens, 0);
  return [...parts]
    .sort((a, b) => b.tokens - a.tokens)
    .map((p) => ({ label: p.label, tokens: tokens(p.tokens), share: total ? Math.round((p.tokens / total) * 100) : 0 }));
}
