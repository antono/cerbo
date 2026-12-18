import { describe, expect, it } from 'vitest';
import {
  datetimeDisplay,
  datetimePicker,
  datetimeStored,
  durationInput,
  durationWords,
  editorText,
  linkOf,
  parseDurationInput,
  storedValue,
  stripUnit,
  withUnit,
} from './cells';
import { moved } from './pickers';

describe('duration cells', () => {
  it('show in words', () => {
    expect(durationWords('PT2H30M')).toBe('2 h 30 min');
    expect(durationWords('P1DT12H')).toBe('1 d 12 h');
    expect(durationWords('P1Y2M10D')).toBe('1 y 2 mo 10 d');
    expect(durationWords('PT45S')).toBe('45 s');
    expect(durationWords('nonsense')).toBe('nonsense');
  });

  it('take h:mm and store ISO 8601', () => {
    expect(parseDurationInput('2:30')).toBe('PT2H30M');
    expect(parseDurationInput('0:45')).toBe('PT45M');
    expect(parseDurationInput('137:00')).toBe('PT137H');
    expect(parseDurationInput('0:00')).toBe('PT0S');
    expect(parseDurationInput(' pt1h ')).toBe('PT1H');
    expect(parseDurationInput('2:75')).toBe('2:75');
    expect(parseDurationInput('2 hours')).toBe('2 hours');
  });

  it('start the editor as h:mm when the duration is whole hours and minutes', () => {
    expect(durationInput('PT2H30M')).toBe('2:30');
    expect(durationInput('PT45M')).toBe('0:45');
    expect(durationInput('PT2H')).toBe('2:00');
    expect(durationInput('P1DT12H')).toBe('P1DT12H');
    expect(durationInput('PT0S')).toBe('PT0S');
  });
});

describe('date and time cells', () => {
  it('keep a value without an offset as it is', () => {
    expect(datetimePicker('2026-12-18T09:30')).toBe('2026-12-18T09:30');
    expect(datetimePicker('2026-12-18T09:30:15')).toBe('2026-12-18T09:30');
    expect(datetimeDisplay('2026-12-18T09:30')).toBe('2026-12-18 09:30');
  });

  it('show a value with an offset in local time', () => {
    const local = new Date('2026-12-18T09:30:00+01:00');
    const pad = (n: number) => String(n).padStart(2, '0');
    const expected = `${local.getFullYear()}-${pad(local.getMonth() + 1)}-${pad(local.getDate())}T${pad(local.getHours())}:${pad(local.getMinutes())}`;
    expect(datetimePicker('2026-12-18T09:30:00+01:00')).toBe(expected);
    expect(datetimeDisplay('2026-12-18T09:30:00+01:00')).toBe(expected.replace('T', ' '));
  });

  it('keeps the original when the picker is unchanged and the offset when it is changed', () => {
    const original = '2026-12-18T09:30:00+01:00';
    expect(datetimeStored(datetimePicker(original), original)).toBe(original);
    const changed = datetimeStored('2026-12-19T10:00', original);
    expect(changed).toMatch(/^2026-12-19T10:00[+-]\d{2}:\d{2}$/);
    expect(datetimeStored('2026-12-19T10:00', '')).toBe('2026-12-19T10:00');
    expect(datetimeStored('2026-12-19T10:00', '2026-12-18T09:30')).toBe('2026-12-19T10:00');
    expect(datetimeStored('', original)).toBe('');
  });

  it('leave a value that is not a date and time as it is', () => {
    expect(datetimeDisplay('soon')).toBe('soon');
  });
});

describe('number cells with a unit', () => {
  it('store the number alone', () => {
    expect(stripUnit('137 EUR', 'EUR')).toBe('137');
    expect(stripUnit('137EUR', 'EUR')).toBe('137');
    expect(stripUnit('137 eur', 'EUR')).toBe('137');
    expect(stripUnit('137', 'EUR')).toBe('137');
    expect(stripUnit('EUR', 'EUR')).toBe('EUR');
    expect(stripUnit('137 USD', 'EUR')).toBe('137 USD');
    expect(stripUnit(' 137 ', undefined)).toBe('137');
  });

  it('show with the unit after the value', () => {
    expect(withUnit('24', 'GiB')).toBe('24 GiB');
    expect(withUnit('', 'GiB')).toBe('');
    expect(withUnit('24', undefined)).toBe('24');
  });
});

describe('editor text and stored value', () => {
  it('go through the type', () => {
    expect(storedValue({ type: 'number', unit: 'GiB' }, '24 GiB')).toBe('24');
    expect(storedValue({ type: 'duration' }, '2:30')).toBe('PT2H30M');
    expect(storedValue({ type: 'string' }, ' as typed ')).toBe(' as typed ');
    expect(editorText({ type: 'duration' }, 'PT2H30M')).toBe('2:30');
    expect(editorText({ type: 'string' }, 'text')).toBe('text');
  });
});

describe('links', () => {
  it('open a URL or a new message', () => {
    expect(linkOf('url', 'https://example.org')).toBe('https://example.org');
    expect(linkOf('email', 'a@b.org')).toBe('mailto:a@b.org');
    expect(linkOf('string', 'x')).toBeNull();
    expect(linkOf('url', '')).toBeNull();
  });
});

describe('moved', () => {
  it('moves one value and stays in range', () => {
    expect(moved(['a', 'b', 'c'], 0, 1)).toEqual(['b', 'a', 'c']);
    expect(moved(['a', 'b', 'c'], 2, -1)).toEqual(['a', 'c', 'b']);
    expect(moved(['a', 'b', 'c'], 0, -1)).toEqual(['a', 'b', 'c']);
    expect(moved(['a', 'b', 'c'], 2, 1)).toEqual(['a', 'b', 'c']);
  });
});
