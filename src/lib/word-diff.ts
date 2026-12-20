/**
 * A word diff of two texts, for the view of what the agent changed in a page
 * (change `agent-change-diff`): runs of unchanged, removed and added text in
 * reading order. Spaces and line breaks count as words, so the runs joined
 * without their removed parts give the new text back exactly.
 */
import { diffWordsWithSpace } from 'diff';

export type DiffOp = 'same' | 'removed' | 'added';

export interface DiffRun {
  op: DiffOp;
  text: string;
}

export function wordDiff(before: string, after: string): DiffRun[] {
  const runs: DiffRun[] = [];
  for (const change of diffWordsWithSpace(before, after)) {
    const op: DiffOp = change.added ? 'added' : change.removed ? 'removed' : 'same';
    const last = runs[runs.length - 1];
    if (last && last.op === op) last.text += change.value;
    else if (change.value) runs.push({ op, text: change.value });
  }
  return runs;
}

/** How many runs were removed and added: "no changes" when both are 0. */
export function diffCounts(runs: readonly DiffRun[]): { removed: number; added: number } {
  return {
    removed: runs.filter((r) => r.op === 'removed').length,
    added: runs.filter((r) => r.op === 'added').length,
  };
}
