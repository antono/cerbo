import { describe, expect, it } from 'vitest';
import {
  admit,
  attachmentOf,
  classifyComposerPaste,
  formatSize,
  fromBase64,
  fromMessageFile,
  isPicture,
  MAX_ATTACHMENT_BYTES,
  toBase64,
  toMessageFile,
  typeByName,
} from './attachments';

const MIB = 1024 * 1024;

describe('admit', () => {
  it('takes files within the limits', () => {
    const files = [
      { name: 'a.png', size: 137 },
      { name: 'b.pdf', size: 2 * MIB },
    ];
    expect(admit([], files)).toEqual({ accepted: files, problem: null });
  });

  it('leaves out a file over 10 MiB and says so', () => {
    const big = { name: 'big.bin', size: MAX_ATTACHMENT_BYTES + 1 };
    const small = { name: 'ok.txt', size: 1 };
    const { accepted, problem } = admit([], [big, small]);
    expect(accepted).toEqual([small]);
    expect(problem).toBe('big.bin is too large: a file may be at most 10 MiB.');
  });

  it('keeps the files of a message under 20 MiB together', () => {
    const current = [{ size: 9 * MIB }, { size: 9 * MIB }];
    const { accepted, problem } = admit(current, [
      { name: 'c.bin', size: 3 * MIB },
      { name: 'd.bin', size: MIB },
    ]);
    expect(accepted.map((f) => f.name)).toEqual(['d.bin']);
    expect(problem).toBe('c.bin does not fit: the files of a message may be 20 MiB together.');
  });

  it('takes at most 10 files', () => {
    const current = Array.from({ length: 9 }, () => ({ size: 1 }));
    const { accepted, problem } = admit(current, [
      { name: 'tenth', size: 1 },
      { name: 'eleventh', size: 1 },
    ]);
    expect(accepted.map((f) => f.name)).toEqual(['tenth']);
    expect(problem).toBe('A message takes at most 10 files.');
  });
});

describe('sizes and types', () => {
  it('formats sizes', () => {
    expect(formatSize(137)).toBe('137 B');
    expect(formatSize(1024)).toBe('1 KB');
    expect(formatSize(1434)).toBe('1.4 KB');
    expect(formatSize(2.5 * MIB)).toBe('2.5 MB');
  });

  it('knows pictures', () => {
    expect(isPicture('image/png')).toBe(true);
    expect(isPicture('application/pdf')).toBe(false);
    expect(typeByName('Shot.PNG')).toBe('image/png');
    expect(typeByName('notes.txt')).toBe('');
    expect(typeByName('README')).toBe('');
  });
});

describe('the wire form', () => {
  it('round-trips bytes through base64', () => {
    const bytes = new Uint8Array([137, 80, 78, 71]);
    expect(toBase64(bytes)).toBe('iVBORw==');
    expect(Array.from(fromBase64('iVBORw=='))).toEqual([137, 80, 78, 71]);
    const large = new Uint8Array(100_000).map((_, i) => i % 256);
    expect(Array.from(fromBase64(toBase64(large)))).toEqual(Array.from(large));
  });

  it('sends an attachment with its name and type', async () => {
    const attachment = attachmentOf(new Blob([new Uint8Array([137, 80, 78, 71])], { type: 'image/png' }), 'shot.png');
    expect(attachment.size).toBe(4);
    expect(await toMessageFile(attachment)).toEqual({ name: 'shot.png', mime_type: 'image/png', data: 'iVBORw==' });
  });

  it('takes a file the app read from a path', async () => {
    const attachment = fromMessageFile({ name: 'shot.png', mime_type: '', data: 'iVBORw==' });
    expect(attachment).toMatchObject({ name: 'shot.png', mimeType: 'image/png', size: 4 });
    expect((await toMessageFile(attachment)).data).toBe('iVBORw==');
  });
});

describe('classifyComposerPaste', () => {
  const transfer = (data: Record<string, string>, files: File[] = []) =>
    ({
      types: [...Object.keys(data), ...(files.length ? ['Files'] : [])],
      files,
      items: [],
      getData: (type: string) => data[type] ?? '',
    }) as unknown as DataTransfer;

  it('attaches file data', () => {
    const file = new File([new Uint8Array(137)], 'shot.png', { type: 'image/png' });
    expect(classifyComposerPaste(transfer({}, [file]))).toEqual({ kind: 'files', files: [file] });
  });

  it('takes files copied in a file manager by path', () => {
    const copied = transfer({ 'text/uri-list': 'file:///home/u/report%20137.pdf', 'text/plain': '/home/u/report 137.pdf' });
    expect(classifyComposerPaste(copied)).toEqual({ kind: 'paths', paths: ['/home/u/report 137.pdf'] });
  });

  it('asks the system clipboard when the paste carries nothing', () => {
    expect(classifyComposerPaste(transfer({}))).toEqual({ kind: 'clipboard', text: '' });
    expect(classifyComposerPaste(null)).toEqual({ kind: 'clipboard', text: '' });
  });

  it('asks the system clipboard for a bare path list', () => {
    expect(classifyComposerPaste(transfer({ 'text/plain': '/home/u/shot.png' }))).toEqual({
      kind: 'clipboard',
      text: '/home/u/shot.png',
    });
  });

  it('pastes other text as text', () => {
    expect(classifyComposerPaste(transfer({ 'text/plain': 'page 137' }))).toEqual({ kind: 'text', text: 'page 137' });
  });
});
