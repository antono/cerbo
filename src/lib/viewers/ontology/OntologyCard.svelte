<script lang="ts">
  /**
   * The card of a selected class or property (spec `ontology-viewer`, "Card
   * of a class or property"): label, name, IRI, description, parents,
   * subclasses, properties, and the vault's pages annotated with the class.
   */
  import { Copy, FileText } from 'lucide-svelte';
  import { app, openCerboObject, setError } from '../../stores.svelte';
  import type { Card, Ref } from './ontology';

  let { card, onSelect }: { card: Card; onSelect: (iri: string) => void } = $props();

  let copied = $state(false);
  const pageTitle = (uuid: string) => app.pages.find((p) => p.uuid === uuid)?.title ?? uuid;
  const kindLabel = $derived(card.kind === 'class' ? 'Class' : card.kind === 'property' ? 'Property' : 'Not in this vocabulary');

  async function copyIri() {
    try {
      await navigator.clipboard.writeText(card.iri);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (e) {
      setError(String(e));
    }
  }
</script>

{#snippet refs(list: Ref[], testid: string)}
  <ul class="refs" data-testid={testid}>
    {#each list as ref (ref.iri)}
      <li>
        <button class="ref" class:external={ref.external} data-iri={ref.iri} title={ref.iri} onclick={() => onSelect(ref.iri)}>
          {ref.name}
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

<article class="card" data-testid="ontology-card" data-iri={card.iri} data-kind={card.kind}>
  <div class="kind">{kindLabel}</div>
  <h2 data-testid="ontology-card-title">{card.label ?? card.name}</h2>
  <div class="name">{card.name}</div>
  <div class="iri-row">
    <code class="iri" title={card.iri}>{card.iri}</code>
    <button class="icon-btn" data-testid="ontology-copy-iri" title="Copy IRI" aria-label="Copy IRI" onclick={copyIri}>
      <Copy size={14} />
    </button>
    {#if copied}<span class="copied" role="status">Copied</span>{/if}
  </div>
  {#if card.comment}
    <p class="comment" data-testid="ontology-card-comment">{card.comment}</p>
  {/if}

  {#if card.parents.length > 0}
    <section>
      <h3>{card.kind === 'property' ? 'Parent properties' : 'Parents'}</h3>
      {@render refs(card.parents, 'ontology-card-parents')}
    </section>
  {/if}
  {#if card.children.length > 0}
    <section>
      <h3>{card.kind === 'property' ? 'Subproperties' : 'Subclasses'}</h3>
      {@render refs(card.children, 'ontology-card-children')}
    </section>
  {/if}
  {#if card.kind === 'property'}
    {#if card.domain.length > 0}
      <section>
        <h3>Domain</h3>
        {@render refs(card.domain, 'ontology-card-domain')}
      </section>
    {/if}
    {#if card.range.length > 0}
      <section>
        <h3>Range</h3>
        {@render refs(card.range, 'ontology-card-range')}
      </section>
    {/if}
  {:else if card.properties.length > 0}
    <section>
      <h3>Properties</h3>
      <ul class="props" data-testid="ontology-card-properties">
        {#each card.properties as prop (prop.iri)}
          <li>
            <button class="ref" data-iri={prop.iri} onclick={() => onSelect(prop.iri)}>{prop.name}</button>
            {#if prop.range.length > 0}
              <span class="arrow">→</span>
              {#each prop.range as r, i (r.iri)}
                {#if i > 0}<span class="sep">,</span>{/if}
                <button class="ref" class:external={r.external} data-iri={r.iri} onclick={() => onSelect(r.iri)}>{r.name}</button>
              {/each}
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
  {#if card.kind !== 'property'}
    <section>
      <h3>Pages using it</h3>
      {#if card.pages.length === 0}
        <p class="none" data-testid="ontology-card-no-pages">No page of this vault is annotated with it.</p>
      {:else}
        <ul class="pages" data-testid="ontology-card-pages">
          {#each card.pages as uuid (uuid)}
            <li>
              <button class="page" data-uuid={uuid} onclick={() => void openCerboObject(uuid)}>
                <FileText size={14} />
                <span>{pageTitle(uuid)}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</article>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 1rem 1.25rem;
    min-width: 0;
  }
  .kind {
    font-size: 0.7rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted-foreground);
  }
  h2 {
    margin: 0;
    font-size: 1.2rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .name {
    font-family: ui-monospace, monospace;
    font-size: 0.85rem;
    color: var(--muted-foreground);
    overflow-wrap: anywhere;
  }
  .iri-row {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
  }
  .iri {
    font-size: 0.75rem;
    color: var(--muted-foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .copied {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }
  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
  }
  .comment {
    margin: 0.35rem 0 0;
    font-size: 0.9rem;
    line-height: 1.45;
    white-space: pre-line;
  }
  section {
    margin-top: 0.6rem;
  }
  h3 {
    margin: 0 0 0.25rem;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted-foreground);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }
  .refs {
    flex-direction: row;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
  .props li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.3rem;
  }
  .ref {
    padding: 0.1rem 0.45rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: 0.85rem;
    cursor: pointer;
    min-height: 28px;
  }
  .ref.external {
    color: var(--muted-foreground);
    border-style: dashed;
  }
  .ref:hover,
  .page:hover {
    background: var(--accent-hover);
  }
  .arrow,
  .sep {
    color: var(--muted-foreground);
    font-size: 0.85rem;
  }
  .page {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    width: 100%;
    min-height: 32px;
    padding: 0.2rem 0.4rem;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: 0.9rem;
    text-align: left;
    cursor: pointer;
  }
  .none {
    margin: 0;
    font-size: 0.85rem;
    color: var(--muted-foreground);
  }
  @media (pointer: coarse) {
    .ref,
    .page,
    .icon-btn {
      min-height: var(--tap-target);
    }
    .icon-btn {
      width: var(--tap-target);
    }
  }
</style>
