import { describe, expect, it } from 'vitest';
import { pinchDelta } from './touchpad-pinch';
import { pinchWheelFactor } from './viewers/canvas/flow';

describe('pinchDelta', () => {
  it('zooms a canvas by the scale of the pinch', () => {
    for (const factor of [0.5, 0.97, 1, 1.03, 1.37]) expect(pinchWheelFactor(pinchDelta(factor))).toBeCloseTo(factor);
  });
});
