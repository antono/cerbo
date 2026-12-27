import { describe, expect, it } from 'vitest';
import { attachmentExtension, builtinViewers, extensionOf, missingFileText, viewerById, viewerFor, type ViewerPlugin } from './registry';
import { fitScale, stepZoom } from './pdf/zoom';
import { cerboUuid } from './database/database';

const object = (objectType: string, file: string | null = null) => ({
  uuid: '00000000-0000-4000-8000-000000000137',
  title: 't',
  objectType,
  file,
});

const plugin = (id: string, matches: ViewerPlugin['matches'], priority?: number): ViewerPlugin => ({
  id,
  label: id,
  matches,
  priority,
  load: () => Promise.reject(new Error('not loaded in tests')),
});

describe('viewer registry', () => {
  it('finds the built-in plugins in their folders', () => {
    expect(builtinViewers.map((p) => p.id).sort()).toEqual(['canvas', 'database', 'image', 'ontology', 'pdf']);
    for (const p of builtinViewers) expect(typeof p.load).toBe('function');
  });

  it('shows a Database with the database viewer, and a page with none', () => {
    expect(viewerFor(object('Database'))?.id).toBe('database');
    expect(viewerFor(object('Note'))).toBeNull();
    expect(viewerFor(object('Ontology'))?.id).toBe('ontology');
    expect(viewerFor(object('Canvas'))?.id).toBe('canvas');
    expect(viewerFor(object('Canvas'))?.editable).toBe(true);
    expect(viewerFor(object('Database'))?.editable).toBeFalsy();
  });

  it('shows image and PDF attachments in Cerbo, other files not', () => {
    const attachment = (title: string, file: string | null = `/v/vault/x/${title}`) => ({ ...object('Attachment', file), title });
    expect(viewerFor(attachment('photo.JPG'))?.id).toBe('image');
    expect(viewerFor(attachment('diagram.svg'))?.id).toBe('image');
    expect(viewerFor(attachment('paper.pdf'))?.id).toBe('pdf');
    expect(viewerFor(attachment('notes.docx'))).toBeNull();
    // Not downloaded: no file, the title still names the kind.
    expect(viewerFor(attachment('scan.pdf', null))?.id).toBe('pdf');
    // Only attachments: a page titled like a file keeps the editor.
    expect(viewerFor({ ...object('Note'), title: 'paper.pdf' })).toBeNull();
    expect(attachmentExtension({ ...object('Note'), title: 'a.png' })).toBe('');
  });

  it('says why an attachment has nothing to show', () => {
    expect(missingFileText({ ...object('Attachment'), title: 'scan.pdf', notDownloaded: true })).toContain('not downloaded');
    expect(missingFileText({ ...object('Attachment'), title: 'scan.pdf' })).toBe('scan.pdf has no file.');
  });

  it('picks the matching plugin of highest priority', () => {
    const any = plugin('any', () => true);
    const pdf = plugin('pdf', (o) => extensionOf(o.file) === 'pdf', 137);
    expect(viewerFor(object('Attachment', '/v/a.PDF'), [any, pdf])?.id).toBe('pdf');
    expect(viewerFor(object('Attachment', '/v/a.png'), [any, pdf])?.id).toBe('any');
    expect(viewerFor(object('Attachment'), [pdf])).toBeNull();
  });

  it('finds a plugin by id', () => {
    expect(viewerById('database')?.label).toBe('Database');
    expect(viewerById('nope')).toBeNull();
  });

  it('reads file extensions', () => {
    expect(extensionOf('/vault/x/Scan.Final.PDF')).toBe('pdf');
    expect(extensionOf('C:\\v\\photo.png')).toBe('png');
    expect(extensionOf('/v/.hidden')).toBe('');
    expect(extensionOf(null)).toBe('');
  });
});

describe('database cells', () => {
  it('opens only whole cerbo: links', () => {
    const id = '0137ab00-0000-4000-8000-000000000137';
    expect(cerboUuid(`cerbo:///${id.toUpperCase()}`)).toBe(id);
    expect(cerboUuid(` cerbo:///${id} `)).toBe(id);
    expect(cerboUuid(`see cerbo:///${id}`)).toBeNull();
    expect(cerboUuid('137')).toBeNull();
  });
});

describe('pdf zoom', () => {
  it('steps through the zoom levels and stops at the ends', () => {
    expect(stepZoom(1, 1)).toBe(1.25);
    expect(stepZoom(1, -1)).toBe(0.75);
    expect(stepZoom(3, 1)).toBe(3);
    expect(stepZoom(0.5, -1)).toBe(0.5);
    expect(stepZoom(1.1, 1)).toBe(1.25);
  });

  it('fits the page width', () => {
    expect(fitScale(1370, 685, 1)).toBe(2);
    expect(fitScale(1370, 685, 0.5)).toBe(1);
    expect(fitScale(0, 685, 1.5)).toBe(1.5);
  });
});
