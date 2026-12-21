import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

/**
 * `*canvas-viewer*` specs (change `add-canvas-object`, tasks 6.1 and 6.2):
 * the canvas "Board" with a red group around a text card and the card of the
 * note "Dashin", an edge between those two, a card naming an object the vault
 * does not have with an edge to the group; and the notes "Dashin" and "Ann",
 * which the spec puts on the board.
 */
export const CANVAS_VIEWER_SPEC = 'canvas-viewer';
export const CANVAS_UUID = 'ca000137-0000-4000-8000-000000000001';
export const DASHIN_UUID = 'ca000137-0000-4000-8000-000000000002';
export const ANN_UUID = 'ca000137-0000-4000-8000-000000000003';
/** Named by a card, but not in the vault. */
export const MISSING_UUID = 'ca000137-0000-4000-8000-000000000137';

/** The fixture's cards and edges by id. */
export const CARD = { group: 'g1', text: 't1', dashin: 'f1', missing: 'f2' } as const;
export const EDGE = 'e1';
/** From the missing object's card to the group: an edge may end at a group. */
export const GROUP_EDGE = 'e2';

const PREFIXES = '@prefix schema: <https://schema.org/> .\n@prefix cerbo: <cerbo://system/ontology/> .\n';

function object(vaultDir: string, uuid: string, meta: string, files: Record<string, string>): void {
  const dir = join(vaultDir, 'vault', uuid);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'meta.ttl'), `${PREFIXES}<cerbo:///${uuid}> ${meta} .\n`);
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
}

/** Write "Board", "Dashin" and "Ann" into `vaultDir`. */
export function writeCanvasFixture(vaultDir: string): void {
  const canvas = [
    '{',
    '"nodes": [',
    `{"id":"${CARD.group}","type":"group","x":-40,"y":-60,"width":800,"height":360,"color":"1","label":"Plan"},`,
    `{"id":"${CARD.text}","type":"text","x":0,"y":0,"width":250,"height":60,"text":"**Start** here"},`,
    `{"id":"${CARD.dashin}","type":"file","x":400,"y":0,"width":320,"height":200,"file":"cerbo:///${DASHIN_UUID}"},`,
    `{"id":"${CARD.missing}","type":"file","x":0,"y":420,"width":320,"height":100,"file":"cerbo:///${MISSING_UUID}"}`,
    '],',
    '"edges": [',
    `{"id":"${EDGE}","fromNode":"${CARD.text}","fromSide":"right","toNode":"${CARD.dashin}","toSide":"left","label":"about"},`,
    `{"id":"${GROUP_EDGE}","fromNode":"${CARD.missing}","toNode":"${CARD.group}","label":"part of"}`,
    ']',
    '}',
    '',
  ].join('\n');
  object(vaultDir, CANVAS_UUID, 'a cerbo:Canvas ;\n\tschema:name "Board"', { 'canvas.json': canvas });
  object(vaultDir, DASHIN_UUID, 'a schema:NoteDigitalDocument ;\n\tschema:name "Dashin" ;\n\tcerbo:slug "dashin"', {
    'page.md': '# Dashin\n\nA town by the river.\n',
  });
  object(vaultDir, ANN_UUID, 'a schema:NoteDigitalDocument ;\n\tschema:name "Ann" ;\n\tcerbo:slug "ann"', {
    'page.md': '# Ann\n\nAnn writes the plan.\n',
  });
}
