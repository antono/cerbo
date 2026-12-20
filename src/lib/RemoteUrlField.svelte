<script lang="ts">
  /**
   * A remote URL field with a small HTTPS / SSH switch (change
   * `add-ssh-remotes`, design D6; spec `vault-git`, "Git setup in Vault
   * info" and "Add a vault by cloning"). Typing or pasting a URL sets the
   * switch to its kind; flipping the switch rewrites the URL into the other
   * form (`https://host/owner/repo.git` ⇄ `git@host:owner/repo.git`). On a
   * phone, where only https remotes work, the switch is not shown.
   */
  import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
  import { convertRemote, remoteKind, remotePlaceholder, SSH_SUPPORTED, type RemoteKind } from './remote-url';

  let {
    value = $bindable(''),
    input = $bindable(null),
    id,
    disabled = false,
    invalid = false,
    testid,
    onkeydown,
  }: {
    value?: string;
    input?: HTMLInputElement | null;
    id?: string;
    disabled?: boolean;
    invalid?: boolean;
    /** The input's `data-testid`; the switch gets `<testid>-kind`. */
    testid: string;
    onkeydown?: (e: KeyboardEvent) => void;
  } = $props();

  // The kind the person chose for a URL that does not show one yet (empty).
  let chosen = $state<RemoteKind>('https');
  const kind = $derived<RemoteKind>(remoteKind(value) ?? chosen);

  function choose(next: string | undefined) {
    if (next !== 'https' && next !== 'ssh') return;
    chosen = next;
    value = convertRemote(value, next);
  }
</script>

<div class="remote-url-field">
  <input
    {id}
    class="url-input"
    type="text"
    inputmode="url"
    placeholder={remotePlaceholder(SSH_SUPPORTED ? kind : 'https')}
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    bind:value
    bind:this={input}
    {onkeydown}
    {disabled}
    aria-invalid={invalid}
    data-testid={testid}
  />
  {#if SSH_SUPPORTED}
    <ToggleGroup.Root
      type="single"
      variant="outline"
      size="sm"
      value={kind}
      onValueChange={choose}
      {disabled}
      aria-label="Remote type"
      data-testid="{testid}-kind"
    >
      <ToggleGroup.Item value="https" aria-label="HTTPS" data-testid="{testid}-kind-https">HTTPS</ToggleGroup.Item>
      <ToggleGroup.Item value="ssh" aria-label="SSH" data-testid="{testid}-kind-ssh">SSH</ToggleGroup.Item>
    </ToggleGroup.Root>
  {/if}
</div>

<style>
  .remote-url-field {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex: 1 1 auto;
    min-width: 0;
  }
  .url-input {
    flex: 1 1 auto;
    min-width: 0;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.85rem;
  }
  .url-input[aria-invalid='true'] {
    border-color: #ef4444;
  }
</style>
