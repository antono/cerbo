import { describe, expect, it } from 'vitest';
import { systemLink } from './system-link';

const V = '00000000-0000-4000-8000-000000000137';
const P = '11111111-1111-4111-8111-111111111111';

describe('systemLink', () => {
  it('opens an object of a named vault', () => {
    expect(systemLink(`cerbo://${V}/${P.toUpperCase()}`)).toEqual({ kind: 'object', vault: V, uuid: P });
  });

  it('opens an object of the open vault for the empty authority', () => {
    expect(systemLink(`cerbo:///${P}`)).toEqual({ kind: 'object', vault: null, uuid: P });
  });

  it('opens the vocabulary of a term', () => {
    expect(systemLink(`cerbo://${V}/${P}#Recipe`)).toEqual({ kind: 'object', vault: V, uuid: P });
  });

  it('refuses anything that names no object', () => {
    for (const href of ['cerbo://system/guide/usage', `cerbo://${P}`, 'https://example.com', '']) {
      expect(systemLink(href).kind, href).toBe('invalid');
    }
  });
});
