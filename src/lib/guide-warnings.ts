// Guide-file warnings (spec `vault-guide-files`): a change that could not
// update `README.md` or `AGENTS.md` because its Cerbo markers are broken still
// succeeds, and the backend sends the messages, each naming the file, on this
// event so the window can show them.

/** The Tauri event carrying a change's guide-file warnings (`string[]`). */
export const GUIDE_WARNING_EVENT = 'guide-warning';

/** The text shown for one event's warnings; empty when there are none. */
export function guideWarningMessage(warnings: unknown): string {
  if (!Array.isArray(warnings)) return '';
  return warnings
    .filter((w): w is string => typeof w === 'string' && w.trim() !== '')
    .map((w) => `Warning: ${w}`)
    .join('\n');
}
