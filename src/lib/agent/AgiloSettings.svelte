<script lang="ts">
  /**
   * The settings of Agilo, the built-in agent (spec `agilo-agent`): the
   * OpenAI-compatible API it talks to. Shown in place of a sign-in hint when
   * Agilo is not set up, and in the panel settings to change them.
   */
  import { onMount } from 'svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import {
    OPENROUTER_KEYS_URL,
    AGILO_DEFAULT_BASE_URL,
    initialProvider,
    isOpenRouter,
    keyPlaceholder,
    openRouterForm,
    type AgiloProvider,
    loadAgiloSettings,
    saveAgiloSettings,
    agiloFormError,
    type AgiloSettingsView,
  } from './agilo';

  let {
    compact = false,
    onSaved,
  }: {
    /** In the panel settings: a smaller heading. */
    compact?: boolean;
    onSaved?: (settings: AgiloSettingsView) => void | Promise<void>;
  } = $props();

  let settings = $state<AgiloSettingsView | null>(null);
  let provider = $state<AgiloProvider>('openrouter');
  let baseUrl = $state(AGILO_DEFAULT_BASE_URL);
  let model = $state('');
  let apiKey = $state('');
  let clearKey = $state(false);
  let saving = $state(false);
  let error = $state<string | null>(null);
  let saved = $state(false);

  onMount(async () => {
    try {
      settings = await loadAgiloSettings();
      provider = initialProvider(settings);
      baseUrl = isOpenRouter(settings.base_url) ? AGILO_DEFAULT_BASE_URL : settings.base_url;
      model = isOpenRouter(settings.base_url) ? '' : settings.model;
    } catch (e) {
      error = String(e);
    }
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const form = provider === 'openrouter' ? openRouterForm(settings, apiKey, clearKey) : { baseUrl, model, apiKey, clearKey };
    // A key stored for another API is not an OpenRouter key.
    const keyFits = settings?.has_key === true && isOpenRouter(settings.base_url) === (provider === 'openrouter');
    error = agiloFormError(form, keyFits);
    saved = false;
    if (error) return;
    saving = true;
    try {
      settings = await saveAgiloSettings(form);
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

<form class="agilo" class:compact data-testid="agilo-settings" onsubmit={save} novalidate>
  {#if compact}
    <p class="heading">Agilo</p>
  {:else}
    <p class="title">Set up Agilo</p>
    <p class="intro">
      Agilo is the agent built into Cerbo. The quickest start is an OpenRouter key; it also works with any OpenAI-compatible
      API: OpenAI, a company gateway or a local server such as Ollama.
    </p>
  {/if}

  <div class="providers" role="group" aria-label="Provider">
    <button type="button" class="provider" aria-pressed={provider === 'openrouter'} data-testid="agilo-provider-openrouter" onclick={() => (provider = 'openrouter')}>
      OpenRouter
    </button>
    <button type="button" class="provider" aria-pressed={provider === 'other'} data-testid="agilo-provider-other" onclick={() => (provider = 'other')}>
      Other API
    </button>
  </div>

  {#if provider === 'openrouter'}
    <p class="note">
      Paste an API key from
      <a href={OPENROUTER_KEYS_URL} data-testid="agilo-openrouter-keys" onclick={(e) => { e.preventDefault(); openUrl(OPENROUTER_KEYS_URL).catch(() => {}); }}>openrouter.ai/keys</a>.
      Agilo starts on OpenRouter's automatic model; pick another under "Model and effort".
    </p>
  {:else}
  <label class="field">
    <span>Base URL</span>
    <input
      type="url"
      data-testid="agilo-base-url"
      bind:value={baseUrl}
      placeholder={AGILO_DEFAULT_BASE_URL}
      autocomplete="off"
      spellcheck="false"
    />
  </label>
  <label class="field">
    <span>Model</span>
    <input type="text" data-testid="agilo-model" bind:value={model} placeholder="gpt-4.1-mini" autocomplete="off" spellcheck="false" />
  </label>
  {/if}
  <label class="field">
    <span>API key</span>
    <input
      type="password"
      data-testid="agilo-api-key"
      bind:value={apiKey}
      placeholder={provider === 'openrouter' && !(settings?.has_key && isOpenRouter(settings.base_url)) ? 'sk-or-…' : keyPlaceholder(settings)}
      autocomplete="off"
      disabled={clearKey}
    />
  </label>
  {#if settings?.has_key}
    <label class="check">
      <input type="checkbox" data-testid="agilo-clear-key" bind:checked={clearKey} />
      <span>Remove the stored key</span>
    </label>
  {/if}
  <p class="note">The key is stored on this computer only, readable by you alone.</p>

  {#if error}<p class="error" role="alert" data-testid="agilo-error">{error}</p>{/if}
  {#if saved && compact}<p class="ok" role="status" data-testid="agilo-saved">Saved. New sessions use these settings.</p>{/if}

  <button class="btn" type="submit" data-testid="agilo-save" disabled={saving}>{saving ? 'Saving…' : 'Save'}</button>
</form>

<style>
  .agilo {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.5rem;
    width: 100%;
    font-size: 0.8125rem;
  }

  .agilo.compact {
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

  .providers {
    display: flex;
    gap: 0.25rem;
  }

  .provider {
    flex: 1 1 0;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    cursor: pointer;
  }

  .provider[aria-pressed='true'] {
    background: var(--accent);
    font-weight: 600;
  }

  .note a {
    color: inherit;
    text-decoration: underline;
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
