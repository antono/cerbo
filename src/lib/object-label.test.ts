import { describe, expect, it } from 'vitest';
import { objectTypeLabel } from './object-label';

const object = (objectType: string, title = 'x') => ({ uuid: '00000000-0000-4000-8000-000000000137', title, objectType });

describe('objectTypeLabel', () => {
  it('names pages and other objects by their type', () => {
    expect(objectTypeLabel(object('Product'))).toBe('Note');
    expect(objectTypeLabel(object('Source'))).toBe('Web page');
    expect(objectTypeLabel(object('Database'))).toBe('Database');
    expect(objectTypeLabel(object('Ontology'))).toBe('Ontology');
    expect(objectTypeLabel(object('Memory'))).toBe('Agent memory');
  });

  it('names attachments by their viewer, or File', () => {
    expect(objectTypeLabel(object('Attachment', 'paper.pdf'))).toBe('PDF');
    expect(objectTypeLabel(object('Attachment', 'dot.png'))).toBe('Image');
    expect(objectTypeLabel(object('Attachment', 'notes.docx'))).toBe('File');
  });

  it('shows an unknown type as written', () => {
    expect(objectTypeLabel(object('Recipe'))).toBe('Recipe');
  });
});
