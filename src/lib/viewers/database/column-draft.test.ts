import { describe, expect, it } from 'vitest';
import { addColumnEdits, draftOf, draftOptions, optionProblem, optionRows, updateColumnEdit } from './column-draft';

const row = (value: string, iri = '', orig: string | null = null, key = 0) => ({ key, orig, value, iri });

describe('options of a column', () => {
  it('start from the column and mark renames', () => {
    const rows = optionRows([{ value: 'RTX4090', iri: 'hw:RTX4090' }, { value: 'low' }]);
    expect(rows.map((r) => [r.orig, r.value, r.iri])).toEqual([
      ['RTX4090', 'RTX4090', 'hw:RTX4090'],
      ['low', 'low', ''],
    ]);
    rows[0].value = 'RTX 4090';
    expect(draftOptions(rows)).toEqual({
      options: [{ value: 'RTX 4090', iri: 'hw:RTX4090' }, { value: 'low' }],
      renames: [{ from: 'RTX4090', to: 'RTX 4090' }],
    });
  });

  it('ignore blank rows, trim values and name a duplicate', () => {
    expect(draftOptions([row('  low '), row('   '), row('high')]).options).toEqual([{ value: 'low' }, { value: 'high' }]);
    expect(optionProblem([row('low'), row(' low')])).toBe('duplicate option "low"');
    expect(optionProblem([row('low'), row('')])).toBeNull();
    expect(optionProblem([row('', 'hw:X')])).toBe('an option needs a value');
  });
});

describe('column edits', () => {
  it('update a column with the attributes of its type and clear the others', () => {
    const d = { ...draftOf({ name: 'GPU', type: 'enum' }), type: 'number', unit: ' GiB ', multiple: true, class: 'hw:GPU', options: [{ value: 'x' }] };
    expect(updateColumnEdit('Hardware', 'GPU', d)).toEqual({
      kind: 'updateColumn',
      table: 'Hardware',
      column: 'GPU',
      type: 'number',
      ref: undefined,
      multiple: false,
      unit: 'GiB',
      unitIri: '',
      property: '',
      class: '',
      options: [],
    });
  });

  it('keep multiple, class and options of an enum', () => {
    const d = { ...draftOf({ name: 'Tags', type: 'enum' }), multiple: true, class: 'hw:GPU', property: 'hw:gpu', options: [{ value: 'a', iri: 'hw:A' }] };
    expect(updateColumnEdit('T', 'Tags', d)).toMatchObject({ multiple: true, class: 'hw:GPU', property: 'hw:gpu', options: [{ value: 'a', iri: 'hw:A' }] });
  });

  it('add a plain column with one edit and an annotated one with two', () => {
    expect(addColumnEdits('T', draftOf({ name: 'Pages', type: 'number' }))).toEqual([
      { kind: 'addColumn', table: 'T', name: 'Pages', type: 'number', ref: undefined },
    ]);
    const edits = addColumnEdits('T', { ...draftOf({ name: 'VRAM', type: 'number' }), unit: 'GiB' });
    expect(edits.map((e) => e.kind)).toEqual(['addColumn', 'updateColumn']);
  });

  it('point a ref column at its table', () => {
    const d = { ...draftOf({ name: 'author', type: 'ref' }), ref: 'authors' };
    expect(addColumnEdits('books', d)[0]).toMatchObject({ type: 'ref', ref: 'authors' });
  });
});
