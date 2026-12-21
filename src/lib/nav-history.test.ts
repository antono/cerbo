import { describe, expect, it } from 'vitest';
import { nextStep, pushStep, type NavHistory } from './nav-history';

const h = (steps: string[], index = steps.length - 1): NavHistory => ({ steps, index });

describe('pushStep', () => {
  it('adds a step at the end', () => {
    expect(pushStep(h(['ann']), 'board')).toEqual(h(['ann', 'board']));
  });

  it('adds nothing for the current step', () => {
    expect(pushStep(h(['ann', 'board']), 'board')).toEqual(h(['ann', 'board']));
  });

  it('drops the steps ahead after going back', () => {
    expect(pushStep(h(['ann', 'board', 'dashin'], 0), 'notes')).toEqual(h(['ann', 'notes']));
  });

  it('starts an empty history', () => {
    expect(pushStep(h([], -1), 'ann')).toEqual(h(['ann']));
  });
});

describe('nextStep', () => {
  const all = () => true;

  it('goes back and forward one step', () => {
    expect(nextStep(h(['ann', 'board', 'dashin'], 1), -1, all)).toBe(0);
    expect(nextStep(h(['ann', 'board', 'dashin'], 1), 1, all)).toBe(2);
  });

  it('has no step past either end', () => {
    expect(nextStep(h(['ann', 'board'], 0), -1, all)).toBeNull();
    expect(nextStep(h(['ann', 'board'], 1), 1, all)).toBeNull();
  });

  it('skips objects that are gone', () => {
    const opens = (u: string) => u !== 'board';
    expect(nextStep(h(['ann', 'board', 'dashin'], 2), -1, opens)).toBe(0);
    expect(nextStep(h(['ann', 'board', 'dashin'], 0), 1, opens)).toBe(2);
    expect(nextStep(h(['board', 'dashin'], 1), -1, opens)).toBeNull();
  });
});
