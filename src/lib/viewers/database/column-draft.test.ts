import { describe, expect, it } from 'vitest';
import { addColumnEdits, draftOf, draftOptions, optionProblem, optionRows, renameSteps, updateColumnEdit, warningsFor } from './column-draft';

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

describe('option renames', () => {
  /** Apply the steps to the options the way core does, refusing a name that is taken. */
  const run = (steps: { from: string; to: string }[], start: string[]) => {
    const now = [...start];
    for (const { from, to } of steps) {
      expect(now).toContain(from);
      expect(now).not.toContain(to);
      now[now.indexOf(from)] = to;
    }
    return now;
  };

  it('keep independent renames as they are', () => {
    expect(renameSteps([{ from: 'a', to: 'x' }], ['a', 'b'])).toEqual([{ from: 'a', to: 'x' }]);
  });

  it('wait for the name a rename moves onto to be free', () => {
    const steps = renameSteps([{ from: 'a', to: 'b' }, { from: 'b', to: 'c' }], ['a', 'b']);
    expect(run(steps, ['a', 'b'])).toEqual(['b', 'c']);
  });

  it('swap two options through a temporary name', () => {
    const steps = renameSteps([{ from: 'A', to: 'B' }, { from: 'B', to: 'A' }], ['A', 'B']);
    expect(steps).toHaveLength(3);
    expect(run(steps, ['A', 'B'])).toEqual(['B', 'A']);
  });
});

describe('warnings of one column', () => {
  const warnings = [
    'table "books" column "GPU" property: unknown prefix "zz" in "zz:gpu"',
    'table "books" column "GPU" option "RTX" iri: unknown prefix "yy" in "yy:rtx"',
    'table "books" class: unknown prefix "xx" in "xx:Book"',
    'table "books" column "Other" class: unknown prefix "ww" in "ww:C"',
  ];
  it('are picked by table and column', () => {
    expect(warningsFor(warnings, 'books', 'GPU')).toEqual([
      'property: unknown prefix "zz" in "zz:gpu"',
      'option "RTX" iri: unknown prefix "yy" in "yy:rtx"',
    ]);
    expect(warningsFor(warnings, 'books')).toEqual(['class: unknown prefix "xx" in "xx:Book"']);
    expect(warningsFor(undefined, 'books', 'GPU')).toEqual([]);
  });
});
