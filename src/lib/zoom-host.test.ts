import { describe, expect, it } from 'vitest';
import { cssZoomFactor, setCssZoom } from './zoom-host';

describe('cssZoomFactor', () => {
  it('is the CSS zoom, or 1 without one', () => {
    expect(cssZoomFactor({ style: { zoom: '1.25' } })).toBe(1.25);
    expect(cssZoomFactor({ style: { zoom: '' } })).toBe(1);
    expect(cssZoomFactor({ style: { zoom: 'normal' } })).toBe(1);
  });
});

describe('setCssZoom', () => {
  it('sets the factor as CSS zoom', () => {
    const root = { style: { zoom: '' } };
    setCssZoom(1.25, root);
    expect(root.style.zoom).toBe('1.25');
  });

  it('removes the zoom at 100%', () => {
    const root = { style: { zoom: '1.5' } };
    setCssZoom(1, root);
    expect(root.style.zoom).toBe('');
  });
});
