/**
 * The classes and properties of the vault's ontologies, for the pickers of a
 * column's meaning (spec `database-editing`, "Column meaning in the column
 * dialog"). A name is stored as its prefixed name, or as `<IRI>` when the
 * vocabulary has no prefix for it.
 */
import { invoke } from '@tauri-apps/api/core';
import { app } from '../../stores.svelte';
import type { OntologyData, VocabTerm } from '../ontology/ontology';

/** One term to choose: the value stored and what the person reads. */
export interface TermOption {
  value: string;
  label: string;
  hint?: string;
}

export interface Vocabulary {
  classes: TermOption[];
  properties: TermOption[];
}

const PREFIXED = /^[A-Za-z_][\w.-]*:[^/]/;

/** The name a term is stored under: `schema:Place`, or `<IRI>` without a prefix. */
export function termName(term: Pick<VocabTerm, 'iri' | 'name'>): string {
  return PREFIXED.test(term.name) ? term.name : `<${term.iri}>`;
}

function options(terms: readonly VocabTerm[]): TermOption[] {
  const byValue = new Map<string, TermOption>();
  for (const t of terms) {
    const value = termName(t);
    if (byValue.has(value)) continue;
    const label = t.label && t.label !== t.name ? t.label : undefined;
    byValue.set(value, { value, label: value, hint: label });
  }
  return [...byValue.values()].sort((a, b) => a.value.localeCompare(b.value));
}

/** The vocabulary of the given ontologies. */
export function vocabularyOf(ontologies: readonly Pick<OntologyData, 'classes' | 'properties'>[]): Vocabulary {
  return {
    classes: options(ontologies.flatMap((o) => o.classes)),
    properties: options(ontologies.flatMap((o) => o.properties)),
  };
}

/** Read every Ontology object of the open vault; one that cannot be read is left out. */
export async function loadVocabulary(): Promise<Vocabulary> {
  const uuids = app.vaultObjects.filter((o) => o.objectType === 'Ontology').map((o) => o.uuid);
  const read = await Promise.all(
    uuids.map((uuid) => invoke<OntologyData>('ontology_read', { uuid }).catch(() => null)),
  );
  return vocabularyOf(read.filter((o): o is OntologyData => o !== null));
}
