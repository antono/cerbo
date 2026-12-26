<script lang="ts">
  import { fade, fly } from 'svelte/transition';
  import { isMac } from './hotkeys';
  import { HELP_ACTIONS, HELP_NAVIGATION, actionById, hotkeyKeys } from './actions';

  let { onClose }: { onClose: () => void } = $props();

  interface Shortcut {
    keys: string[];
    desc: string;
    sep?: string;
  }

  /** Help rows for registry actions, so the help lists what the hotkeys do. */
  function fromRegistry(ids: readonly string[]): Shortcut[] {
    return ids.map((id) => {
      const action = actionById(id);
      if (!action.hotkey) throw new Error(`Action ${id} has no hotkey`);
      const desc = action.helpLabel ?? (typeof action.label === 'string' ? action.label : id);
      return { keys: hotkeyKeys(action.hotkey, isMac), desc };
    });
  }

  const mod = isMac ? '⌘' : 'Ctrl';

  const shortcutGroups: { title: string; shortcuts: Shortcut[] }[] = [
    {
      title: 'App actions',
      shortcuts: [
        ...fromRegistry(HELP_ACTIONS),
        { keys: ['Esc'], desc: 'Close active dialog or modal' },
      ],
    },
    {
      title: 'Navigation',
      shortcuts: [
        ...fromRegistry(HELP_NAVIGATION),
        { keys: ['Tab'], desc: 'Cycle pages in sidebar' },
      ],
    },
    {
      title: 'Sidebar tree',
      shortcuts: [
        { keys: ['j', '↓'], sep: 'or', desc: 'Next row' },
        { keys: ['k', '↑'], sep: 'or', desc: 'Previous row' },
        { keys: ['h', '←'], sep: 'or', desc: 'Collapse folder, or go to its parent' },
        { keys: ['l', '→'], sep: 'or', desc: 'Expand folder, or step into it' },
        { keys: ['Enter'], desc: 'Open object / toggle folder' },
        { keys: ['Alt', '↑'], desc: 'Move row up (also Alt k)' },
        { keys: ['Alt', '↓'], desc: 'Move row down (also Alt j)' },
        { keys: ['m'], desc: 'Move object / rename folder' },
        { keys: ['r'], desc: 'Rename object or folder' },
        { keys: ['Del', 'Backspace'], sep: 'or', desc: 'Delete object (in a view: remove the row)' },
      ],
    },
    {
      title: 'Preview mode',
      shortcuts: [
        { keys: ['j', '↓'], sep: 'or', desc: 'Scroll down' },
        { keys: ['k', '↑'], sep: 'or', desc: 'Scroll up' },
        { keys: ['i'], desc: `Start writing (also ${mod} I, or a double click)` },
        ...fromRegistry(['page.rename', 'page.move', 'page.delete']),
      ],
    },
    {
      title: 'Write mode',
      shortcuts: [
        { keys: [mod, 'B'], desc: 'Bold' },
        { keys: [mod, 'I'], desc: 'Italic' },
        { keys: ['Esc'], desc: 'Back to preview' },
      ],
    },
  ];
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div 
  class="modal-backdrop" 
  onclick={(e) => e.target === e.currentTarget && onClose()}
  transition:fade={{ duration: 150 }}
>
  <div 
    class="modal-content" 
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    transition:fly={{ y: 20, duration: 200 }}
  >
    <header class="modal-header">
      <h2>Keyboard Shortcuts</h2>
      <button class="close-btn" onclick={onClose} title="Close (Esc)" aria-label="Close"><kbd class="close-kbd">Esc</kbd></button>
    </header>

    <div class="shortcuts-layout">
      {#each shortcutGroups as group (group.title)}
        <section class="shortcut-group" aria-label={group.title}>
          <h3>{group.title}</h3>
          <div class="shortcuts-grid">
             {#each group.shortcuts as { keys, desc, sep } (desc)}
              <div class="shortcut-row">
                <div class="keys">
                  {#each keys as key, i (i)}
                    <kbd>{key}</kbd>
                    {#if i < keys.length - 1}
                      <span class="plus">{sep || '+'}</span>
                    {/if}
                  {/each}
                </div>
                <div class="desc">{desc}</div>
              </div>
            {/each}
          </div>
        </section>
      {/each}
    </div>

    <footer class="modal-footer">
      <p>Press <kbd>Esc</kbd> to close</p>
    </footer>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    bottom: 0;
    background: rgba(0, 0, 0, 0.4);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
    backdrop-filter: blur(2px);
  }

  .modal-content {
    background: var(--bg);
    width: 100%;
    max-width: 1350px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    box-shadow: 0 20px 25px -5px rgb(0 0 0 / 0.1), 0 8px 10px -6px rgb(0 0 0 / 0.1);
    overflow: hidden;
  }

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 1rem 1.25rem;
    border-bottom: 1px solid var(--border);
  }

  .modal-header h2 {
    margin: 0;
    font-size: 1.1rem;
    font-weight: 600;
  }

  .close-btn {
    background: none;
    border: none;
    cursor: pointer;
    color: var(--muted-foreground);
    padding: 0.25rem;
    border-radius: var(--radius);
  }

  .close-btn:hover {
    background: var(--accent-hover);
    color: var(--fg);
  }

  /* "Esc" instead of a ✕: the toolbar's quit button is the only ✕ in the
     window (spec `desktop-window-chrome`, "Close button inside the app"). */
  .close-kbd {
    font-family: inherit;
    font-size: 0.7rem;
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--border);
    border-radius: 0.25rem;
  }

  .shortcuts-layout {
    padding: 1rem 0;
    max-height: 60vh;
    overflow-y: auto;
    display: grid;
    gap: 1rem;
  }

  .shortcut-group {
    padding: 0 0.25rem;
  }

  .shortcut-group h3 {
    margin: 0 0 0.5rem;
    padding: 0 1rem;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted-foreground);
  }

  .shortcuts-grid {
    display: grid;
    gap: 0.125rem;
  }

  .shortcut-row {
    display: flex;
    align-items: center;
    padding: 0.6rem 1.25rem;
    gap: 1.5rem;
  }

  .shortcut-row:hover {
    background: var(--accent-hover);
  }

  .keys {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    min-width: 100px;
    justify-content: flex-end;
  }

  .plus {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }

  kbd {
    display: inline-block;
    padding: 0.2rem 0.4rem;
    font-size: 0.75rem;
    font-family: inherit;
    line-height: 1;
    color: var(--fg);
    background: var(--accent);
    border: 1px solid var(--border);
    border-radius: 4px;
    box-shadow: 0 1px 0 var(--border);
    min-width: 1.5rem;
    text-align: center;
  }

  .desc {
    font-size: 0.9rem;
    color: var(--fg);
  }

  .modal-footer {
    padding: 0.75rem 1.25rem;
    background: var(--accent);
    border-top: 1px solid var(--border);
    text-align: center;
  }

  .modal-footer p {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }

  @media (min-width: 720px) {
    .shortcuts-layout {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 1.25rem;
    }

    .shortcut-group {
      min-width: 0;
    }
  }
</style>
