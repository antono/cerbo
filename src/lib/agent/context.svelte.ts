/**
 * The context the next agent message carries (change `add-agent-chat-context`):
 * what the person added from the tree, a selection or `@`. Shared, so the tree
 * and the selection menu can add to it while the Agent tab is hidden.
 */
import { RIGHT_PANELS } from '../right-panels';
import { selectRightPanelTab, showPanelNow } from '../stores.svelte';
import { addContext, contextKey } from './composer';
import type { PageRef } from './types';

/** Whether this build has the Agent panel (not on a phone build: no cerboid there). */
export const AGENT_CONTEXT_AVAILABLE = RIGHT_PANELS.some((p) => p.id === 'agent');

class AgentContext {
  items = $state<PageRef[]>([]);
  /** Bumped when the composer should take the focus. */
  focusRequest = $state(0);
  /** The quote the comment dialog is open for, or null. */
  commenting = $state<PageRef | null>(null);

  /** Open the comment dialog for `quote`. */
  comment(quote: PageRef): void {
    this.commenting = quote;
  }

  /** Add `ref` (once), show the Agent tab and focus the composer. */
  add(ref: PageRef): void {
    this.items = addContext(this.items, ref);
    selectRightPanelTab('agent');
    showPanelNow('right');
    this.focusRequest++;
  }

  /** Add entries without showing anything (the queue handing context back). */
  restore(refs: readonly PageRef[]): void {
    let next = this.items;
    for (const ref of refs) next = addContext(next, ref);
    this.items = next;
  }

  remove(key: string): void {
    this.items = this.items.filter((r) => contextKey(r) !== key);
  }

  clear(): void {
    this.items = [];
  }
}

export const agentContext = new AgentContext();
