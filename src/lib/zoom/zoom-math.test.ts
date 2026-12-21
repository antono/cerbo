import { describe, expect, it } from 'vitest';
import { MAX_SCALE, MIN_SCALE, clampScale, fit, percent, wheelFactor, zoomAt } from './zoom-math';

describe('fit', () => {
  it('shrinks a large picture into the stage and centres it', () => {
    const v = fit({ w: 2000, h: 1000 }, { w: 1032, h: 800 });
    expect(v.scale).toBeCloseTo(0.5);
    expect(v.x).toBeCloseTo(16);
    expect(v.y).toBeCloseTo((800 - 500) / 2);
  });

  it('does not enlarge a small picture', () => {
    const v = fit({ w: 137, h: 100 }, { w: 1000, h: 800 });
    expect(v.scale).toBe(1);
    expect(v.x).toBeCloseTo((1000 - 137) / 2);
  });

  it('survives an empty content size', () => {
    expect(fit({ w: 0, h: 0 }, { w: 100, h: 100 }).scale).toBe(1);
  });
});

describe('zoomAt', () => {
  it('keeps the point under the pointer in place', () => {
    const v = { scale: 1, x: 10, y: 20 };
    const at = { x: 137, y: 60 };
    const before = { x: (at.x - v.x) / v.scale, y: (at.y - v.y) / v.scale };
    const z = zoomAt(v, 2, at);
    expect(z.scale).toBe(2);
    expect(z.x + before.x * z.scale).toBeCloseTo(at.x);
    expect(z.y + before.y * z.scale).toBeCloseTo(at.y);
  });

  it('stays within the limits', () => {
    expect(zoomAt({ scale: 9, x: 0, y: 0 }, 5, { x: 0, y: 0 }).scale).toBe(MAX_SCALE);
    expect(zoomAt({ scale: 0.2, x: 0, y: 0 }, 0.1, { x: 0, y: 0 }).scale).toBe(MIN_SCALE);
    expect(clampScale(137)).toBe(MAX_SCALE);
  });
});

describe('wheelFactor', () => {
  it('zooms in on wheel up and out on wheel down', () => {
    expect(wheelFactor(-100)).toBeGreaterThan(1);
    expect(wheelFactor(100)).toBeLessThan(1);
    expect(wheelFactor(-3, 1)).toBeCloseTo(wheelFactor(-48, 0));
  });
});

it('shows the scale as a percentage', () => {
  expect(percent(1.37)).toBe('137%');
});
