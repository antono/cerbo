import { describe, expect, it } from 'vitest';
import { h1TitleRange } from './h1-title';

describe('h1TitleRange', () => {
  it('spans the title text of a leading H1', () => {
    expect(h1TitleRange('# Hello  \nbody')).toEqual([2, 7]);
  });
  it('is null without a leading H1', () => {
    expect(h1TitleRange('body\n# Later')).toBeNull();
  });
});
