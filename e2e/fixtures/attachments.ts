import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

/** `*attachment-viewers*` specs: an image, a PDF and a page linking to both. */
export const ATTACHMENT_VIEWERS_SPEC = 'attachment-viewers';
/** `*editor-images*` specs use the same attachments (the Write mode's image widgets). */
export const EDITOR_IMAGES_SPEC = 'editor-images';
export const IMAGE_UUID = 'a7000137-0000-4000-8000-000000000001';
export const PDF_UUID = 'a7000137-0000-4000-8000-000000000002';
export const ATTACHMENTS_PAGE_UUID = 'a7000137-0000-4000-8000-000000000003';

/** A 1x1 PNG. */
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

/** A valid PDF of `pages` A4-sized pages, each saying "Page n". */
export function makePdf(pages: number): Buffer {
  const objects: string[] = [];
  const pageIds = Array.from({ length: pages }, (_, i) => 3 + i * 2);
  const font = 3 + pages * 2;
  objects[1] = '<< /Type /Catalog /Pages 2 0 R >>';
  objects[2] = `<< /Type /Pages /Kids [${pageIds.map((id) => `${id} 0 R`).join(' ')}] /Count ${pages} >>`;
  pageIds.forEach((id, i) => {
    const text = `BT /F1 48 Tf 72 700 Td (Page ${i + 1}) Tj ET`;
    objects[id] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents ${id + 1} 0 R /Resources << /Font << /F1 ${font} 0 R >> >> >>`;
    objects[id + 1] = `<< /Length ${text.length} >>\nstream\n${text}\nendstream`;
  });
  objects[font] = '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>';

  let out = '%PDF-1.4\n';
  const offsets: number[] = [];
  for (let id = 1; id < objects.length; id++) {
    offsets[id] = out.length;
    out += `${id} 0 obj\n${objects[id]}\nendobj\n`;
  }
  const xref = out.length;
  out += `xref\n0 ${objects.length}\n0000000000 65535 f \n`;
  for (let id = 1; id < objects.length; id++) out += `${String(offsets[id]).padStart(10, '0')} 00000 n \n`;
  out += `trailer\n<< /Size ${objects.length} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(out, 'latin1');
}

const PREFIXES = '@prefix schema: <https://schema.org/> .\n@prefix cerbo: <cerbo://system/ontology/> .\n';

function attachment(vaultDir: string, uuid: string, name: string, format: string, bytes: Buffer): void {
  const dir = join(vaultDir, 'vault', uuid);
  mkdirSync(dir, { recursive: true });
  writeFileSync(
    join(dir, 'meta.ttl'),
    `${PREFIXES}<cerbo:///${uuid}> a schema:MediaObject ;\n\tschema:name "${name}" ;\n\tschema:encodingFormat "${format}" .\n`,
  );
  writeFileSync(join(dir, name), bytes);
}

/** Write the image "dot.png", the 2-page "paper.pdf" and the page "Files" linking to both. */
export function writeAttachmentsFixture(vaultDir: string): void {
  attachment(vaultDir, IMAGE_UUID, 'dot.png', 'image/png', PNG);
  attachment(vaultDir, PDF_UUID, 'paper.pdf', 'application/pdf', makePdf(2));
  const page = join(vaultDir, 'vault', ATTACHMENTS_PAGE_UUID);
  mkdirSync(page, { recursive: true });
  writeFileSync(
    join(page, 'meta.ttl'),
    `${PREFIXES}<cerbo:///${ATTACHMENTS_PAGE_UUID}> a schema:NoteDigitalDocument ;\n\tschema:name "Files" ;\n\tcerbo:slug "files" .\n`,
  );
  writeFileSync(
    join(page, 'page.md'),
    `# Files\n\n- [The dot](cerbo:///${IMAGE_UUID})\n- [The paper](cerbo:///${PDF_UUID})\n`,
  );
}
