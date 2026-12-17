<script lang="ts">
  /**
   * The settings of Volo, the built-in agent (spec `volo-agent`): the
   * OpenAI-compatible API it talks to. Shown in place of a sign-in hint when
   * Volo is not set up, and in the panel settings to change them.
   */
  import { onMount } from 'svelte';
  import {
    VOLO_DEFAULT_BASE_URL,
    keyPlaceholder,
    loadVoloSettings,
    saveVoloSettings,
    voloFormError,
    type VoloSettingsView,
  } from './volo';

  let {
    compact = false,
    onSaved,
  }: {
    /** In the panel settings: a smaller heading. */
    compact?: boolean;
    onSaved?: (settings: VoloSettingsView) => void | Promise<void>;
  } = $props();

  let settings = $state<VoloSettingsView | null>(null);
  let baseUrl = $state(VOLO_DEFAULT_BASE_URL);
  let model = $state('');
  let apiKey = $state('');
  let clearKey = $state(false);
  let saving = $state(false);
  let error = $state<string | null>(null);
  let saved = $state(false);

  onMount(async () => {
    try {
      settings = await loadVoloSettings();
      baseUrl = settings.base_url;
      model = settings.model;
    } catch (e) {
      error = String(e);
    }
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const form = { baseUrl, model, apiKey, clearKey };
    error = voloFormError(form);
    saved = false;
    if (error) return;
    saving = true;
    try {
      settings = await saveVoloSettings(form);
      apiKey = '';
      clearKey = false;
      saved = true;
      await onSaved?.(settings);
    } catch (e) {
      error = typeof e === 'string' ? e : ((e as { message?: string })?.message ?? String(e));
    } finally {
      saving = false;
    }
  }
</script>

<form class="volo" class:compact data-testid="volo-settings" onsubmit={save} novalidate>
  {#if compact}
    <p class="heading">Volo</p>
  {:else}
    <p class="title">Set up Volo</p>
    <p class="intro">
      Volo is the agent built into Cerbo. It works with any OpenAI-compatible API: OpenAI, OpenRouter, a company gateway or a
      local server such as Ollama.
    </p>
  {/if}

  <label class="field">
    <span>Base URL</span>
    <input
      type="url"
      data-testid="volo-base-url"
      bind:value={baseUrl}
      placeholder={VOLO_DEFAULT_BASE_URL}
      autocomplete="off"
      spellcheck="false"
    />
  </label>
  <label class="field">
    <span>Model</span>
    <input type="text" data-testid="volo-model" bind:value={model} placeholder="gpt-4.1-mini" autocomplete="off" spellcheck="false" />
  </label>
  <label class="field">
    <span>API key</span>
    <input
      type="password"
      data-testid="volo-api-key"
      bind:value={apiKey}
      placeholder={keyPlaceholder(settings)}
      autocomplete="off"
      disabled={clearKey}
    />
  </label>
  {#if settings?.has_key}
    <label class="check">
      <input type="checkbox" data-testid="volo-clear-key" bind:checked={clearKey} />
      <span>Remove the stored key</span>
    </label>
  {/if}
  <p class="note">The key is stored on this computer only, readable by you alone.</p>

  {#if error}<p class="error" role="alert" data-testid="volo-error">{error}</p>{/if}
  {#if saved && compact}<p class="ok" role="status" data-testid="volo-saved">Saved. New sessions use these settings.</p>{/if}

  <button class="btn" type="submit" data-testid="volo-save" disabled={saving}>{saving ? 'Saving…' : 'Save'}</button>
</form>

<style>
  .volo {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.5rem;
    width: 100%;
    font-size: 0.8125rem;
  }

  .volo.compact {
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.75rem;
  }

  p {
    margin: 0;
  }

  .title {
    font-weight: 700;
  }

  .heading {
    color: var(--muted-foreground);
  }

  .intro,
  .note {
    color: var(--muted-foreground);
  }

  .note {
    font-size: 0.75rem;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .field span {
    font-weight: 600;
  }

  input[type='url'],
  input[type='text'],
  input[type='password'] {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    padding: 0.35rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
  }

  input:focus-visible {
    outline: 2px solid var(--ring, var(--border));
    outline-offset: 1px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .error {
    color: var(--destructive, #dc2626);
    overflow-wrap: anywhere;
  }

  .ok {
    color: var(--muted-foreground);
  }

  .btn {
    align-self: flex-start;
    padding: 0.3rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--fg);
    font-size: 0.8rem;
    cursor: pointer;
  }

  .btn:hover,
  .btn:focus-visible {
    background: var(--accent-hover);
    outline: none;
  }

  .btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
</style>
