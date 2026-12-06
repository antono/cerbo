/**
 * Pure helpers behind the app-drawn title bar (frameless window).
 * Kept free of Tauri and Svelte imports so they run under vitest.
 */

/** The exit confirmation shared by `Ctrl+Q` and the close button (spec `application-lifecycle`). */
export const QUIT_PROMPT = {
  title: 'Quit Application?',
  message: 'Are you sure you want to quit?',
  confirmLabel: 'Quit',
  /** While the open vault's changes are committed before exit. */
  committing: 'Committing the vault’s uncommitted changes…',
} as const;

/**
 * The exit prompt when the commit at exit failed (spec
 * `application-lifecycle`, "Exit commit fails"): the error, and "Quit anyway"
 * or "Cancel"; the changes stay uncommitted either way. When no answer came
 * in time (`uncertain`), the commit may still complete, and the prompt says
 * so instead of claiming the changes are not committed.
 */
export const EXIT_COMMIT_FAILED = {
  title: 'Changes not committed',
  uncertainTitle: 'Commit not confirmed',
  message: (error: string, uncertain = false): string =>
    uncertain
      ? `Cerbo could not confirm the commit of the vault’s changes: ${error.trim().replace(/\.$/, '')}. Cancel to see the vault’s git status before quitting.`
      : `Cerbo could not commit the vault’s changes: ${error.trim().replace(/\.$/, '')}. They stay uncommitted in the vault.`,
  confirmLabel: 'Quit anyway',
} as const;

export interface ExitPromptState {
  showExitPrompt: boolean;
}

/**
 * Open the "Quit Application?" confirmation, exactly like `Ctrl+Q`:
 * close any other dialog first, then raise the exit prompt.
 */
export function requestQuit(state: ExitPromptState, closeDialogs: () => void): void {
  closeDialogs();
  state.showExitPrompt = true;
}

/** "Vault · Page" title parts; empty names are dropped. */
export function titleParts(vaultName: string | null | undefined, pageTitle: string | null | undefined): string[] {
  return [vaultName, pageTitle].map((part) => part?.trim() ?? '').filter((part) => part.length > 0);
}
