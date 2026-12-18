<script lang="ts">
  /**
   * Right-click in a note's text or on selected text in the agent chat
   * (change `add-agent-chat-context`): Add selection to chat context and
   * Comment… over a selection, Add page to chat context anywhere in a note.
   * In the chat without a selection the native menu is left alone.
   */
  import { FilePlus, MessageSquarePlus, MessageSquareQuote } from 'lucide-svelte';
  import RowMenu, { type RowMenuItem } from '../RowMenu.svelte';
  import { app } from '../stores.svelte';
  import { quoteRef } from './composer';
  import { AGENT_CONTEXT_AVAILABLE, agentContext } from './context.svelte';
  import { quoteSourceOf, selectedPassage } from './selection';

  let menu = $state<{ x: number; y: number; items: RowMenuItem[] } | null>(null);

  function titleOf(uuid: string): string {
    return app.pages.find((p) => p.uuid === uuid)?.title ?? uuid;
  }

  function onContextMenu(e: MouseEvent) {
    if (!AGENT_CONTEXT_AVAILABLE || !(e.target instanceof Element)) return;
    const found = quoteSourceOf(e.target);
    if (!found) return;
    const { path } = found.source;
    const items: RowMenuItem[] = [];
    const passage = selectedPassage(e.target, window.getSelection());
    const ref = passage && quoteRef(passage.text, { path, title: path ? titleOf(path) : 'Agent chat' });
    if (ref) {
      items.push(
        { id: 'selection.add-to-chat', label: 'Add selection to chat context', icon: MessageSquarePlus, onSelect: () => agentContext.add(ref) },
        { id: 'selection.comment', label: 'Comment…', icon: MessageSquareQuote, onSelect: () => agentContext.comment(ref) },
      );
    }
    if (found.source.kind === 'page') {
      items.push({ id: 'page.add-to-chat', label: 'Add page to chat context', icon: FilePlus, onSelect: () => agentContext.add({ path, title: titleOf(path) }) });
    }
    if (items.length === 0) return;
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, items };
  }
</script>

<svelte:document oncontextmenu={onContextMenu} />

{#if menu}
  <RowMenu x={menu.x} y={menu.y} items={menu.items} label="Agent context" onClose={() => (menu = null)} />
{/if}
