import { describe, expect, it } from 'vitest';
import { cssColorToArgb } from './android-bars';

describe('cssColorToArgb', () => {
  it('turns a CSS rgb color into an opaque ARGB int', () => {
    expect(cssColorToArgb('rgb(15, 17, 23)')).toBe((0xff0f1117 | 0));
    expect(cssColorToArgb('rgb(255, 255, 255)')).toBe(-1);
    expect(cssColorToArgb('rgba(1, 37, 137, 1)')).toBe((0xff012589 | 0));
  });

  it('has no color for a transparent one or an unknown format', () => {
    expect(cssColorToArgb('rgba(0, 0, 0, 0)')).toBeNull();
    expect(cssColorToArgb('transparent')).toBeNull();
    expect(cssColorToArgb('#ffffff')).toBeNull();
  });
});
