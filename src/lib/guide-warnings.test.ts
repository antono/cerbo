import { describe, expect, it } from 'vitest';
import { GUIDE_WARNING_EVENT, guideWarningMessage } from './guide-warnings';

describe('guideWarningMessage', () => {
  it('names each file the backend could not update', () => {
    const message = guideWarningMessage([
      'README.md was not updated: it holds more than one Cerbo block (/v/README.md)',
      'AGENTS.md: cannot write /v/AGENTS.md: denied',
    ]);
    expect(message).toBe(
      'Warning: README.md was not updated: it holds more than one Cerbo block (/v/README.md)\n' +
        'Warning: AGENTS.md: cannot write /v/AGENTS.md: denied',
    );
  });

  it('is empty for nothing to show', () => {
    expect(guideWarningMessage([])).toBe('');
    expect(guideWarningMessage(null)).toBe('');
    expect(guideWarningMessage(['', 3])).toBe('');
  });

  it('matches the event the desktop backend emits', () => {
    expect(GUIDE_WARNING_EVENT).toBe('guide-warning');
  });
});
