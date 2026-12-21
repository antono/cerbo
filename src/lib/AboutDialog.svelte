<script lang="ts">
  /**
   * About Cerbo: the version and the commit it was built from, the build and
   * runtime it runs on, the daemon connection and where Cerbo keeps its
   * settings and cache. "Copy" puts all of it on the clipboard as text for a
   * bug report.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Check, Copy } from 'lucide-svelte';
  import cerboIcon from '../favicon.svg';
  import { errorText } from './git-status';
  import { aboutRows, aboutText, versionLine, type AboutInfo } from './vault-info';

  let { onClose }: { onClose: () => void } = $props();

  let info = $state<AboutInfo | null>(null);
  let error = $state('');
  let copied = $state(false);

  async function copy() {
    if (!info) return;
    try {
      await navigator.clipboard.writeText(aboutText(info));
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (e) {
      error = `Copy failed: ${errorText(e)}`;
    }
  }

  onMount(() => {
    invoke<AboutInfo>('app_about')
      .then((answer) => (info = answer))
      .catch((e) => (error = errorText(e)));
    function handleWindowKeydown(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div class="dialog-modal" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" aria-label="About Cerbo" tabindex="-1" data-testid="about-dialog">
    <div class="hero">
      <img src={cerboIcon} alt="" class="logo" />
      <div>
        <div class="name">Cerbo</div>
        <div class="version" data-testid="about-version-line">{info ? versionLine(info) : '…'}</div>
      </div>
    </div>

    <div class="body">
      {#if info}
        <dl class="rows">
          {#each aboutRows(info) as [label, value] (label)}
            <dt>{label}</dt>
            <dd data-testid="about-{label.toLowerCase().replace(/\s+/g, '-')}">{value}</dd>
          {/each}
        </dl>
      {:else if !error}
        <p class="hint">Loading…</p>
      {/if}
      {#if error}
        <div class="error-msg" role="alert">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <button type="button" class="secondary-btn" onclick={copy} disabled={!info} data-testid="about-copy">
        {#if copied}<Check size={14} /> Copied{:else}<Copy size={14} /> Copy info{/if}
      </button>
      <button type="button" class="primary-btn" onclick={onClose}>Close</button>
    </div>
  </div>
</div>

<style>
  .hero {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 1.25rem 1.5rem;
    border-bottom: 1px solid var(--border);
    background: var(--sidebar-bg);
    border-radius: var(--radius-lg, 12px) var(--radius-lg, 12px) 0 0;
  }
  .logo {
    width: 48px;
    height: 48px;
  }
  .name {
    font-size: 1.25rem;
    font-weight: 700;
    color: var(--fg);
  }
  .version {
    font-size: 0.85rem;
    color: var(--muted-foreground);
    font-family: ui-monospace, monospace;
    user-select: text;
  }
  .rows {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.35rem 1rem;
    margin: 0;
    font-size: 0.85rem;
  }
  dt {
    color: var(--muted-foreground);
  }
  dd {
    margin: 0;
    color: var(--fg);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .secondary-btn,
  .primary-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
  }
</style>
