import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { currentType, fileHeading, isDiffable, objectTypes, typeLabel, typePlural } from './object-types';

describe('object types', () => {
  it('the unit tests use the table core defines', () => {
    // Core's own test lists the table row by row; the fixture in
    // `src/test-setup.ts` must say the same.
    const source = readFileSync(new URL('../../core/src/object.rs', import.meta.url), 'utf8');
    const test = source.slice(source.indexOf('fn the_type_table_lists_every_type_with_its_label_and_diff_flag'));
    const rows = [...test.slice(0, test.indexOf(']\n')).matchAll(/\("(\w+)", "([^"]+)", "([^"]+)", (true|false)\)/g)].map(
      (m) => ({ type: m[1], label: m[2], plural: m[3], diffable: m[4] === 'true' }),
    );
    expect(rows.length).toBe(6);
    expect(objectTypes()).toEqual(rows);
  });

  it('says which types diff and what they are called', () => {
    expect(isDiffable('Note')).toBe(true);
    expect(isDiffable('Database')).toBe(true);
    expect(isDiffable('Attachment')).toBe(false);
    expect(isDiffable('Unknown')).toBe(false);
    expect(typeLabel('Memory')).toBe('Agent memory');
    expect(typePlural('Ontology')).toBe('Ontologies');
    expect(typeLabel('Custom')).toBe('Custom');
  });

  it('reads the older names as a note', () => {
    expect(currentType('Product')).toBe('Note');
    expect(currentType('Source')).toBe('Note');
    expect(typeLabel('Product')).toBe('Note');
    expect(isDiffable('Source')).toBe(true);
  });

  it('heads a database table by its name', () => {
    expect(fileHeading('tables/Tasks.csv')).toBe('Tasks');
    expect(fileHeading('schema.toml')).toBe('schema.toml');
    expect(fileHeading('page.md')).toBe('page.md');
  });
});
