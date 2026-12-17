<script lang="ts">
  /**
   * Right-click on selected text in a note or in the agent chat: a menu with
   * "Add to chat context" (change `add-agent-chat-context`). Without a
   * selection there the native menu is left alone.
   */
  import { MessageSquarePlus } from 'lucide-svelte';
  import RowMenu, { type RowMenuItem } from '../RowMenu.svelte';
  import { app } from '../stores.svelte';
  import { quoteRef } from './composer';
  import { AGENT_CONTEXT_AVAILABLE, agentContext } from './context.svelte';
  import { selectedPassage } from './selection';

  let menu = $state<{ x: number; y: number; items: RowMenuItem[] } | null>(null);

  function titleOf(uuid: string): string {
    return app.pages.find((p) => p.uuid === uuid)?.title ?? uuid;
  }

  function onContextMenu(e: MouseEvent) {
    if (!AGENT_CONTEXT_AVAILABLE) return;
    const passage = selectedPassage(e.target, window.getSelection());
    if (!passage) return;
    const { path } = passage.source;
    const ref = quoteRef(passage.text, { path, title: path ? titleOf(path) : 'Agent chat' });
    if (!ref) return;
    e.preventDefault();
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [{ id: 'selection.add-to-chat', label: 'Add to chat context', icon: MessageSquarePlus, onSelect: () => agentContext.add(ref) }],
    };
  }
</script>

<svelte:document oncontextmenu={onContextMenu} />

{#if menu}
  <RowMenu x={menu.x} y={menu.y} items={menu.items} label="Selection" onClose={() => (menu = null)} />
{/if}
