/**
 * How cells of the new column types are shown and typed (spec
 * `database-editing`, "Number units", "URL, email, date-time and duration
 * cells", "Multiple values"): pure functions between what is stored and what
 * the grid and the row form show or take, so they can be tested apart from the
 * components. The stored forms are the ones core checks (design D4).
 */
import type { DatabaseColumn } from './database';

// ── Duration ──────────────────────────────────────────────────────────────

const DURATION_PARTS =
  /^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d+)?)S)?)?$/;

/** An ISO 8601 duration in words: `PT2H30M` is "2 h 30 min". Anything else comes back as it is. */
export function durationWords(iso: string): string {
  const m = DURATION_PARTS.exec(iso);
  if (!m || iso === 'P' || iso.endsWith('T')) return iso;
  const units = ['y', 'mo', 'w', 'd', 'h', 'min', 's'];
  const words = units.flatMap((u, i) => (m[i + 1] === undefined ? [] : [`${m[i + 1]} ${u}`]));
  return words.join(' ');
}

/** What the duration editor starts with: `2:30` for whole hours and minutes, else the ISO form. */
export function durationInput(iso: string): string {
  const m = DURATION_PARTS.exec(iso);
  if (!m || iso === 'P' || iso.endsWith('T')) return iso;
  const [years, months, weeks, days, hours, minutes, seconds] = m.slice(1);
  if (years || months || weeks || days) return iso;
  if (seconds !== undefined && Number(seconds) !== 0) return iso;
  if (hours === undefined && minutes === undefined) return iso;
  return `${Number(hours ?? 0)}:${String(Number(minutes ?? 0)).padStart(2, '0')}`;
}

/** What the person typed in a duration cell as it is stored: `2:30` becomes `PT2H30M`, ISO 8601 is kept. */
export function parseDurationInput(text: string): string {
  const t = text.trim();
  const hm = /^(\d+):([0-5]\d)$/.exec(t);
  if (hm) {
    const [h, min] = [Number(hm[1]), Number(hm[2])];
    if (h === 0 && min === 0) return 'PT0S';
    return `PT${h ? `${h}H` : ''}${min ? `${min}M` : ''}`;
  }
  return /^p/i.test(t) ? t.toUpperCase() : t;
}

// ── Date and time ─────────────────────────────────────────────────────────

const DATETIME_PARTS = /^(\d{4}-\d{2}-\d{2})T(\d{2}):(\d{2})(?::\d{2}(?:\.\d+)?)?(Z|[+-]\d{2}:\d{2})?$/;

const pad = (n: number) => String(n).padStart(2, '0');

function localParts(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/**
 * A stored date and time as the picker takes it (`YYYY-MM-DDTHH:MM`, local
 * time): a value with an offset is converted to the person's time zone, one
 * without is taken as it is.
 */
export function datetimePicker(value: string): string {
  const m = DATETIME_PARTS.exec(value);
  if (!m) return value;
  if (!m[4]) return `${m[1]}T${m[2]}:${m[3]}`;
  const d = new Date(value);
  return Number.isNaN(d.getTime()) ? value : localParts(d);
}

/** The offset of the person's time zone at `d`, as `+01:00`. */
function localOffset(d: Date): string {
  const minutes = -d.getTimezoneOffset();
  const sign = minutes < 0 ? '-' : '+';
  const abs = Math.abs(minutes);
  return `${sign}${pad(Math.floor(abs / 60))}:${pad(abs % 60)}`;
}

/**
 * What the picker's value is stored as: the original when the picker shows
 * it unchanged (seconds and offset kept as written), the picked local time
 * with the person's offset when the original had one, else the picked time
 * as it is (design D4: the offset is kept as the person gave it).
 */
export function datetimeStored(picked: string, original: string): string {
  if (picked === '') return '';
  if (original !== '' && datetimePicker(original) === picked) return original;
  if (DATETIME_PARTS.exec(original)?.[4]) {
    const d = new Date(picked);
    if (!Number.isNaN(d.getTime())) return `${picked}${localOffset(d)}`;
  }
  return picked;
}

/** A stored date and time as the grid shows it: local time, `YYYY-MM-DD HH:MM`. */
export function datetimeDisplay(value: string): string {
  const picked = datetimePicker(value);
  return DATETIME_PARTS.test(picked) ? picked.replace('T', ' ') : value;
}

// ── Numbers with a unit ───────────────────────────────────────────────────

/** `text` without the column's `unit` after the value: `137 EUR` is `137`. */
export function stripUnit(text: string, unit: string | undefined): string {
  const t = text.trim();
  if (!unit) return t;
  if (t.length > unit.length && t.toLowerCase().endsWith(unit.toLowerCase())) {
    const rest = t.slice(0, t.length - unit.length).trim();
    if (rest !== '') return rest;
  }
  return t;
}

/** A number as the grid shows it: `24 GiB`. */
export function withUnit(value: string, unit: string | undefined): string {
  return unit && value !== '' ? `${value} ${unit}` : value;
}

// ── Editor text and stored value ──────────────────────────────────────────

/** The text a cell's editor starts with. */
export function editorText(column: Pick<DatabaseColumn, 'type'>, stored: string): string {
  switch (column.type) {
    case 'duration':
      return durationInput(stored);
    case 'datetime':
      return datetimePicker(stored);
    default:
      return stored;
  }
}

/** What the text typed in a cell's editor is stored as; `original` is the cell as it was. */
export function storedValue(column: Pick<DatabaseColumn, 'type' | 'unit'>, text: string, original = ''): string {
  switch (column.type) {
    case 'number':
      return stripUnit(text, column.unit);
    case 'duration':
      return parseDurationInput(text);
    case 'datetime':
      return datetimeStored(text, original);
    default:
      return text;
  }
}

/** The link a valid `url` or `email` value opens, or null for other types. */
export function linkOf(type: string, value: string): string | null {
  if (value === '') return null;
  return type === 'url' ? value : type === 'email' ? `mailto:${value}` : null;
}
