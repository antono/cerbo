import { describe, expect, it } from 'vitest';
import {
  absoluteObjectUri,
  isForeignObjectUri,
  localObjectUri,
  objectUuidInVault,
  parseCerboUri,
} from './cerbo-uri';

const VAULT = 'b2c3d4e5-0137-4a2a-8e57-b439c4f8c4f8';
const OTHER = '5a1c0e3f-0137-4627-8b5e-ac75a30c1990';
const OBJ = '97f8e92b-0137-4a2a-8e57-b439c4f8bb18';

describe('parseCerboUri', () => {
  it('reads the vault-relative object form', () => {
    expect(parseCerboUri(`cerbo:///${OBJ}`)).toEqual({ kind: 'object', vault: null, uuid: OBJ });
  });

  it('reads the absolute object form', () => {
    expect(parseCerboUri(`cerbo://${VAULT}/${OBJ}`)).toEqual({ kind: 'object', vault: VAULT, uuid: OBJ });
  });

  it('lower-cases UUIDs', () => {
    expect(parseCerboUri(`cerbo://${VAULT.toUpperCase()}/${OBJ.toUpperCase()}`)).toEqual({
      kind: 'object',
      vault: VAULT,
      uuid: OBJ,
    });
  });

  it('reads vocabulary terms apart from objects', () => {
    expect(parseCerboUri(`cerbo://${VAULT}/${OBJ}#Recipe`)).toEqual({
      kind: 'term',
      vault: VAULT,
      uuid: OBJ,
      term: 'Recipe',
    });
    expect(parseCerboUri(`cerbo:///${OBJ}#Recipe`)).toEqual({ kind: 'term', vault: null, uuid: OBJ, term: 'Recipe' });
  });

  it('reads system URIs', () => {
    expect(parseCerboUri('cerbo://system/ontology/slug')).toEqual({ kind: 'system', path: 'ontology/slug' });
    expect(parseCerboUri('cerbo://system/')).toBeNull();
  });

  it('rejects the old forms', () => {
    expect(parseCerboUri(`cerbo://${OBJ}`)).toBeNull();
    expect(parseCerboUri(`cerbo://objects/${OBJ}`)).toBeNull();
    expect(parseCerboUri('cerbo://ontology/Place')).toBeNull();
  });

  it('rejects anything else', () => {
    expect(parseCerboUri(`cerbo:///${OBJ}/`)).toBeNull();
    expect(parseCerboUri(`cerbo:///${OBJ}?x=137`)).toBeNull();
    expect(parseCerboUri(`cerbo://${VAULT}/graphs/similarity`)).toBeNull();
    expect(parseCerboUri(`cerbo://example.org/${OBJ}`)).toBeNull();
    expect(parseCerboUri('cerbo:///137')).toBeNull();
    expect(parseCerboUri(`https://${VAULT}/${OBJ}`)).toBeNull();
    expect(parseCerboUri('')).toBeNull();
  });
});

describe('printing', () => {
  it('prints the vault-relative form', () => {
    expect(localObjectUri(OBJ.toUpperCase())).toBe(`cerbo:///${OBJ}`);
  });

  it('prints the absolute form', () => {
    expect(absoluteObjectUri(VAULT, OBJ)).toBe(`cerbo://${VAULT}/${OBJ}`);
  });

  it('round-trips through the parser', () => {
    expect(parseCerboUri(localObjectUri(OBJ))).toEqual({ kind: 'object', vault: null, uuid: OBJ });
  });
});

describe('objectUuidInVault', () => {
  it('accepts the relative form and the current vault', () => {
    expect(objectUuidInVault(`cerbo:///${OBJ}`, VAULT)).toBe(OBJ);
    expect(objectUuidInVault(`cerbo://${VAULT}/${OBJ}`, VAULT)).toBe(OBJ);
    expect(objectUuidInVault(`cerbo://${VAULT}/${OBJ}`, VAULT.toUpperCase())).toBe(OBJ);
  });

  it('accepts only the relative form when no vault is known', () => {
    expect(objectUuidInVault(`cerbo:///${OBJ}`, null)).toBe(OBJ);
    expect(objectUuidInVault(`cerbo://${VAULT}/${OBJ}`, null)).toBeNull();
  });

  it('refuses other vaults, terms, system URIs and old forms', () => {
    expect(objectUuidInVault(`cerbo://${OTHER}/${OBJ}`, VAULT)).toBeNull();
    expect(objectUuidInVault(`cerbo:///${OBJ}#Recipe`, VAULT)).toBeNull();
    expect(objectUuidInVault('cerbo://system/ontology/slug', VAULT)).toBeNull();
    expect(objectUuidInVault(`cerbo://objects/${OBJ}`, VAULT)).toBeNull();
    expect(objectUuidInVault(`cerbo://${OBJ}`, VAULT)).toBeNull();
  });
});

describe('isForeignObjectUri', () => {
  it('is true only for objects of another vault', () => {
    expect(isForeignObjectUri(`cerbo://${OTHER}/${OBJ}`, VAULT)).toBe(true);
    expect(isForeignObjectUri(`cerbo://${VAULT}/${OBJ}`, VAULT)).toBe(false);
    expect(isForeignObjectUri(`cerbo:///${OBJ}`, VAULT)).toBe(false);
    expect(isForeignObjectUri(`cerbo://${OTHER}/${OBJ}#Recipe`, VAULT)).toBe(false);
    expect(isForeignObjectUri(`cerbo://objects/${OBJ}`, VAULT)).toBe(false);
  });
});
