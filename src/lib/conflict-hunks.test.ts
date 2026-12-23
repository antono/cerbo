import { describe, expect, it } from 'vitest';
import { chosenText, context, parseMerged, placeCount, resolvedText, segmentsOf } from './conflict-hunks';

const MERGED = [
  '# Index\n',
  '\n',
  '<<<<<<< local\n',
  'desktop ending\n',
  '=======\n',
  'laptop ending\n',
  '>>>>>>> remote\n',
  'middle\n',
  '<<<<<<< local\n',
  'mine 137\n',
  '||||||| base\n',
  'old\n',
  '=======\n',
  'theirs 137\n',
  '>>>>>>> remote\n',
  'end\n',
].join('');

describe('disputed places of a text conflict', () => {
  it('cuts the merged page into merged text and places, without the base part', () => {
    expect(parseMerged(MERGED)).toEqual([
      { type: 'same', text: '# Index\n\n' },
      { type: 'conflict', local: 'desktop ending\n', remote: 'laptop ending\n' },
      { type: 'same', text: 'middle\n' },
      { type: 'conflict', local: 'mine 137\n', remote: 'theirs 137\n' },
      { type: 'same', text: 'end\n' },
    ]);
  });

  it('leaves marker-like lines outside a full block as text', () => {
    const setext = 'Berlin trip\n=======\n\nday 1\n';
    expect(parseMerged(setext)).toEqual([{ type: 'same', text: setext }]);
    const open = '<<<<<<< local\nmine\n=======\n';
    expect(parseMerged(open)).toEqual([{ type: 'same', text: open }]);
    expect(parseMerged('a <<<<<<< b\n')).toEqual([{ type: 'same', text: 'a <<<<<<< b\n' }]);
  });

  it('takes one side empty (a line added or removed by one side)', () => {
    expect(parseMerged('<<<<<<< local\n=======\nnew\n>>>>>>> remote\n')).toEqual([{ type: 'conflict', local: '', remote: 'new\n' }]);
  });

  it('falls back to the whole page as one place', () => {
    expect(segmentsOf({ merged: null, local: 'mine\n', remote: 'theirs\n' })).toEqual([{ type: 'conflict', local: 'mine\n', remote: 'theirs\n' }]);
    expect(segmentsOf({ merged: 'no markers\n', local: 'mine\n', remote: 'theirs\n' })).toHaveLength(1);
    expect(placeCount(segmentsOf({ merged: MERGED, local: '', remote: '' }))).toBe(2);
  });

  it('builds the resolved page from the choices (scenario "Deciding each disputed place")', () => {
    const segments = parseMerged(MERGED);
    expect(resolvedText(segments, ['remote', 'local'])).toBe('# Index\n\nlaptop ending\nmiddle\nmine 137\nend\n');
    expect(resolvedText(segments, ['both', 'remote'])).toBe('# Index\n\ndesktop ending\nlaptop ending\nmiddle\ntheirs 137\nend\n');
  });

  it('gives no text while a place is undecided (scenario "Undecided place")', () => {
    const segments = parseMerged(MERGED);
    expect(resolvedText(segments, ['remote'])).toBeNull();
    expect(resolvedText(segments, ['remote', null])).toBeNull();
  });

  it('keeps both on separate lines when the local text has no line break', () => {
    expect(chosenText({ local: 'mine', remote: 'theirs' }, 'both')).toBe('mine\ntheirs');
    expect(chosenText({ local: '', remote: 'theirs' }, 'both')).toBe('theirs');
  });

  it('cuts merged text to the lines next to a place', () => {
    const text = Array.from({ length: 10 }, (_, i) => `l${i}\n`).join('');
    expect(context(text, true, true)).toEqual({ head: 'l0\nl1\nl2\n', hidden: 4, tail: 'l7\nl8\nl9\n' });
    expect(context(text, false, true)).toEqual({ head: '', hidden: 7, tail: 'l7\nl8\nl9\n' });
    expect(context(text, true, false)).toEqual({ head: 'l0\nl1\nl2\n', hidden: 7, tail: '' });
    expect(context('a\nb\n', true, true)).toEqual({ head: 'a\nb\n', hidden: 0, tail: '' });
  });
});
