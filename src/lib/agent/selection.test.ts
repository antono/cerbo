import { describe, expect, it } from 'vitest';
import { fieldSelection } from './selection';

describe('fieldSelection', () => {
  it('is the selected part of a field', () => {
    expect(fieldSelection({ value: 'pay net 137 days', selectionStart: 4, selectionEnd: 16 })).toBe('net 137 days');
  });

  it('is empty with a caret and no selection', () => {
    expect(fieldSelection({ value: 'pay', selectionStart: 2, selectionEnd: 2 })).toBe('');
    expect(fieldSelection({ value: 'pay', selectionStart: null, selectionEnd: null })).toBe('');
  });
});
