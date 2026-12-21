import { Brain, FileText, Waypoints } from 'lucide-svelte';
import { describe, expect, it } from 'vitest';
import { rowIcon, rowTypeLabel, typeFilterLabel } from './object-icons';

describe('agent memory rows (change add-agent-memory-object)', () => {
  const memory = { uuid: '137', title: 'Hardware tree', objectType: 'Memory' };

  it('draws a memory with its own icon and names it', () => {
    expect(rowIcon(memory)).toBe(Brain);
    expect(rowTypeLabel(memory)).toBe('Agent memory');
    expect(typeFilterLabel('Memory')).toBe('Agent memories');
  });

  it('keeps a note a note', () => {
    expect(rowIcon({ uuid: '137', title: 'Berlin' })).toBe(FileText);
  });
});

describe('canvas rows (change add-canvas-object)', () => {
  it('draws a canvas with the icon of its kind', () => {
    expect(rowIcon({ uuid: '137', title: 'Untitled canvas', objectType: 'Canvas' })).toBe(Waypoints);
  });
});
