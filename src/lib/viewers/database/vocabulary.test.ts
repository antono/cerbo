import { describe, expect, it } from 'vitest';
import { termName, vocabularyOf } from './vocabulary';

describe('vocabulary of the ontologies', () => {
  it('names a term by its prefixed name, or by its IRI without a prefix', () => {
    expect(termName({ iri: 'https://schema.org/Place', name: 'schema:Place' })).toBe('schema:Place');
    expect(termName({ iri: 'https://example.org/v#Thing', name: 'Thing' })).toBe('<https://example.org/v#Thing>');
    expect(termName({ iri: 'https://example.org/v#Thing', name: 'https://example.org/v#Thing' })).toBe(
      '<https://example.org/v#Thing>',
    );
  });

  it('lists classes and properties sorted, once each, with the label as a hint', () => {
    const term = (iri: string, name: string, label?: string) => ({ iri, name, label, parents: [] });
    const v = vocabularyOf([
      { classes: [term('https://h/GPU', 'hw:GPU', 'Graphics card'), term('https://h/CPU', 'hw:CPU')], properties: [term('https://h/gpu', 'hw:gpu')] },
      { classes: [term('https://h/GPU', 'hw:GPU')], properties: [] },
    ]);
    expect(v.classes).toEqual([
      { value: 'hw:CPU', label: 'hw:CPU', hint: undefined },
      { value: 'hw:GPU', label: 'hw:GPU', hint: 'Graphics card' },
    ]);
    expect(v.properties.map((p) => p.value)).toEqual(['hw:gpu']);
  });
});
