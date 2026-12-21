/**
 * The back/forward history (spec `navigation-history`): the uuids of the
 * objects opened in the main area, pages and viewer objects alike, and the
 * index of the current one.
 */
export interface NavHistory {
  steps: string[];
  index: number;
}

/**
 * Add `uuid` as the new current step: the steps ahead of the current one are
 * dropped, and opening the current step again adds nothing.
 */
export function pushStep(history: NavHistory, uuid: string): NavHistory {
  const steps = history.steps.slice(0, history.index + 1);
  if (steps[steps.length - 1] === uuid) return { steps, index: steps.length - 1 };
  steps.push(uuid);
  return { steps, index: steps.length - 1 };
}

/**
 * The index of the nearest step in direction `dir` (-1 back, +1 forward)
 * whose object `opens` says can still be opened, or null when there is none.
 */
export function nextStep(history: NavHistory, dir: -1 | 1, opens: (uuid: string) => boolean): number | null {
  for (let i = history.index + dir; i >= 0 && i < history.steps.length; i += dir) {
    if (opens(history.steps[i])) return i;
  }
  return null;
}
