import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { changesNotDownloadedAttachment, createUnknownObjectRefresher } from './object-refresh';

describe('createUnknownObjectRefresher', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('reloads once for misses close together and reports their uuids', async () => {
    const reload = vi.fn(() => Promise.resolve());
    const onReloaded = vi.fn();
    const r = createUnknownObjectRefresher({ reload, onReloaded, delayMs: 137 });
    r.miss('a');
    r.miss('b');
    r.miss('a');
    expect(reload).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(137);
    expect(reload).toHaveBeenCalledTimes(1);
    expect(onReloaded).toHaveBeenCalledWith(['a', 'b']);
  });

  it('asks for each uuid once until reset', async () => {
    const reload = vi.fn(() => Promise.resolve());
    const r = createUnknownObjectRefresher({ reload, onReloaded: () => {}, delayMs: 10 });
    r.miss('gone');
    await vi.advanceTimersByTimeAsync(10);
    r.miss('gone');
    await vi.advanceTimersByTimeAsync(10);
    expect(reload).toHaveBeenCalledTimes(1);
    r.reset();
    r.miss('gone');
    await vi.advanceTimersByTimeAsync(10);
    expect(reload).toHaveBeenCalledTimes(2);
  });

  it('drops a waiting reload on reset', async () => {
    const reload = vi.fn(() => Promise.resolve());
    const onReloaded = vi.fn();
    const r = createUnknownObjectRefresher({ reload, onReloaded, delayMs: 10 });
    r.miss('a');
    r.reset();
    await vi.advanceTimersByTimeAsync(10);
    expect(reload).not.toHaveBeenCalled();
    expect(onReloaded).not.toHaveBeenCalled();
  });
});

describe('changesNotDownloadedAttachment', () => {
  const VAULT = '00000000-0000-4000-8000-000000000137';
  const SCAN = '7f3a9c1e-0000-4000-8000-000000000137';
  const objects = [
    { uuid: SCAN, objectType: 'Attachment', notDownloaded: true },
    { uuid: 'page-1', objectType: 'Page' },
    { uuid: 'img-ok', objectType: 'Attachment', notDownloaded: false },
  ];
  const changed = (page: string, vault = VAULT) => ({ kind: 'page_changed', vault, page, change: 'changed', origin: 'external' });

  it('is true for a not-downloaded Attachment of the open vault, changed by anyone', () => {
    expect(changesNotDownloadedAttachment(changed(SCAN), VAULT, objects)).toBe(true);
    expect(changesNotDownloadedAttachment({ ...changed(SCAN), origin: 'agent' }, VAULT, objects)).toBe(true);
  });

  it('is false for pages, downloaded attachments, other vaults and other events', () => {
    expect(changesNotDownloadedAttachment(changed('page-1'), VAULT, objects)).toBe(false);
    expect(changesNotDownloadedAttachment(changed('img-ok'), VAULT, objects)).toBe(false);
    expect(changesNotDownloadedAttachment(changed(SCAN, 'other'), VAULT, objects)).toBe(false);
    expect(changesNotDownloadedAttachment(changed(SCAN), null, objects)).toBe(false);
    expect(changesNotDownloadedAttachment({ kind: 'vaults_changed' }, VAULT, objects)).toBe(false);
  });
});
