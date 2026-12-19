<script lang="ts">
  /**
   * The settings of Agilo, the built-in agent (spec `agilo-agent`, change
   * `improve-agilo-setup`): the OpenAI-compatible API it talks to. Shown in
   * place of a sign-in hint when Agilo is not set up, and in the panel
   * settings to change them. A stored key shows masked with a trash button;
   * a new key is checked by the app before it is saved, and an OpenRouter key
   * saves on its own once pasted.
   */
  import { onDestroy, onMount, tick } from 'svelte';
  import { Check, Trash2 } from 'lucide-svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import {
    AUTO_SAVE_DELAY_MS,
    OPENROUTER_KEYS_URL,
    AGILO_DEFAULT_BASE_URL,
    autoSaveKey,
    initialProvider,
    isOpenRouter,
    keyPlaceholder,
    openRouterForm,
    storedKeyFits,
    type AgiloForm,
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
  let saving = $state(false);
  let error = $state<string | null>(null);
  let saved = $state(false);
  /** The trash was tapped: ask once before the key goes. */
  let confirmRemove = $state(false);
  let typingTimer: ReturnType<typeof setTimeout> | null = null;

  /** A key for the chosen provider is stored: shown masked, no key field. */
  let keyStored = $derived(storedKeyFits(settings, provider));

  const PROVIDERS: { id: AgiloProvider; label: string }[] = [
    { id: 'openrouter', label: 'OpenRouter' },
    { id: 'other', label: 'Other API' },
  ];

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

  onDestroy(() => {
    if (typingTimer) clearTimeout(typingTimer);
  });

  function choose(next: AgiloProvider) {
    provider = next;
    error = null;
    confirmRemove = false;
  }

  function message(e: unknown): string {
    return typeof e === 'string' ? e : ((e as { message?: string })?.message ?? String(e));
  }

  function formFor(key: string, clearKey: boolean): AgiloForm {
    return provider === 'openrouter' ? openRouterForm(settings, key, clearKey) : { baseUrl, model, apiKey: key, clearKey };
  }

  async function store(form: AgiloForm) {
    saving = true;
    saved = false;
    try {
      settings = await saveAgiloSettings(form);
      apiKey = '';
      saved = true;
      await onSaved?.(settings);
    } catch (e) {
      error = message(e);
    } finally {
      saving = false;
    }
  }

  async function save(event?: SubmitEvent) {
    event?.preventDefault();
    if (saving) return;
    if (typingTimer) clearTimeout(typingTimer);
    const form = formFor(apiKey, false);
    error = agiloFormError(form, keyStored);
    saved = false;
    if (error) return;
    await store(form);
  }

  /** OpenRouter: a pasted key is checked and saved at once. */
  async function onPaste() {
    if (provider !== 'openrouter') return;
    await tick();
    if (autoSaveKey(provider, apiKey)) await save();
  }

  /** OpenRouter: a typed key is checked once typing stops. */
  function onKeyInput() {
    error = null;
    if (typingTimer) clearTimeout(typingTimer);
    if (!autoSaveKey(provider, apiKey)) return;
    typingTimer = setTimeout(() => {
      typingTimer = null;
      void save();
    }, AUTO_SAVE_DELAY_MS);
  }

  async function removeKey() {
    confirmRemove = false;
    error = null;
    const form = formFor('', true);
    if (provider === 'other') {
      // The stored API stays, without its key (a local server needs none).
      form.baseUrl = settings?.base_url ?? baseUrl;
      form.model = settings?.model ?? model;
    }
    await store(form);
    saved = false;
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

  <div class="providers" role="radiogroup" aria-label="Provider">
    {#each PROVIDERS as p (p.id)}
      <button
        type="button"
        role="radio"
        class="provider"
        aria-checked={provider === p.id}
        data-testid="agilo-provider-{p.id}"
        onclick={() => choose(p.id)}
      >
        {#if provider === p.id}<Check size={14} aria-hidden="true" />{/if}
        <span>{p.label}</span>
      </button>
    {/each}
  </div>

  {#if provider === 'openrouter'}
    {#if !keyStored}
      <p class="note">
        Paste an API key from
        <a href={OPENROUTER_KEYS_URL} data-testid="agilo-openrouter-keys" onclick={(e) => { e.preventDefault(); openUrl(OPENROUTER_KEYS_URL).catch(() => {}); }}>openrouter.ai/keys</a>.
        Agilo starts on OpenRouter's automatic model; pick another under "Model and effort".
      </p>
    {/if}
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

  {#if keyStored}
    <div class="field">
      <span>API key</span>
      <div class="stored-key">
        <code data-testid="agilo-key-hint">{settings?.key_hint ?? '••••'}</code>
        {#if confirmRemove}
          <span class="confirm" role="group" aria-label="Remove the stored key?">
            <span>Remove the key?</span>
            <button type="button" class="link danger" data-testid="agilo-key-remove-confirm" onclick={removeKey} disabled={saving}>Remove</button>
            <button type="button" class="link" data-testid="agilo-key-remove-cancel" onclick={() => (confirmRemove = false)}>Keep</button>
          </span>
        {:else}
          <button
            type="button"
            class="icon-btn"
            data-testid="agilo-key-remove"
            title="Remove the stored key"
            aria-label="Remove the stored key"
            onclick={() => (confirmRemove = true)}
            disabled={saving}
          >
            <Trash2 size={14} />
          </button>
        {/if}
      </div>
    </div>
  {:else}
    <label class="field">
      <span>API key</span>
      <input
        type="password"
        data-testid="agilo-api-key"
        bind:value={apiKey}
        placeholder={provider === 'openrouter' ? 'sk-or-…' : keyPlaceholder(settings)}
        autocomplete="off"
        disabled={saving}
        onpaste={onPaste}
        oninput={onKeyInput}
      />
    </label>
  {/if}
  <p class="note">The key is stored on this computer only, readable by you alone. A new key is checked with the API first, without using tokens.</p>

  {#if saving}<p class="ok" role="status" data-testid="agilo-checking">{apiKey.trim() ? 'Checking the key…' : 'Saving…'}</p>{/if}
  {#if error}<p class="error" role="alert" data-testid="agilo-error">{error}</p>{/if}
  {#if saved && !saving}<p class="ok" role="status" data-testid="agilo-saved">Saved. New sessions use these settings.</p>{/if}

  {#if !(provider === 'openrouter' && keyStored)}
    <button class="btn" type="submit" data-testid="agilo-save" disabled={saving}>{saving ? 'Saving…' : 'Save'}</button>
  {/if}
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
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.3rem;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted-foreground);
    font: inherit;
    cursor: pointer;
  }

  /* The chosen provider is filled, the other only outlined. */
  .provider[aria-checked='true'] {
    border-color: var(--primary);
    background: var(--primary);
    color: var(--primary-foreground);
    font-weight: 600;
  }

  .provider:focus-visible {
    outline: 2px solid var(--ring, var(--primary));
    outline-offset: 1px;
  }

  .stored-key {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
    padding: 0.3rem 0.3rem 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .stored-key code {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    flex-shrink: 0;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted-foreground);
    cursor: pointer;
  }

  .icon-btn:hover,
  .icon-btn:focus-visible {
    background: var(--accent-hover);
    color: var(--destructive, #dc2626);
    outline: none;
  }

  .confirm {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    flex-shrink: 0;
  }

  .link {
    padding: 0.2rem 0.3rem;
    border: none;
    background: transparent;
    color: var(--fg);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .link.danger {
    color: var(--destructive, #dc2626);
    font-weight: 600;
  }

  .note a {
    color: inherit;
    text-decoration: underline;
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
