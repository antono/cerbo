import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

/**
 * `*object-tree*` specs (change `add-object-creation`, task 4.4): an ontology
 * at the root, an image attachment beside the page "Trip" in folder `img`,
 * and an agent memory in `Agent memory` (change `add-agent-memory-object`).
 * The spec makes its view itself.
 */
export const OBJECT_TREE_SPEC = 'object-tree';
export const ONTOLOGY_UUID = 'b7000137-0000-4000-8000-000000000001';
export const IMAGE_UUID = 'b7000137-0000-4000-8000-000000000002';
export const TRIP_UUID = 'b7000137-0000-4000-8000-000000000003';
export const MEMORY_UUID = 'b7000137-0000-4000-8000-000000000004';

/** A 1x1 PNG. */
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

const PREFIXES = '@prefix schema: <https://schema.org/> .\n@prefix cerbo: <cerbo://system/ontology/> .\n';

function object(vaultDir: string, uuid: string, meta: string, files: Record<string, string | Buffer>): void {
  const dir = join(vaultDir, 'vault', uuid);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'meta.ttl'), `${PREFIXES}<cerbo:///${uuid}> ${meta} .\n`);
  for (const [name, bytes] of Object.entries(files)) writeFileSync(join(dir, name), bytes);
}

export function writeObjectTreeFixture(vaultDir: string): void {
  object(vaultDir, ONTOLOGY_UUID, 'a schema:DefinedTermSet ;\n\tschema:name "Vocab"', {
    'ontology.ttl': '<https://example.org/vocab#Term> a <http://www.w3.org/2000/01/rdf-schema#Class> .\n',
  });
  object(
    vaultDir,
    IMAGE_UUID,
    'a schema:MediaObject ;\n\tschema:name "map.png" ;\n\tschema:encodingFormat "image/png" ;\n\tcerbo:virtualPath "img"',
    { 'map.png': PNG },
  );
  object(vaultDir, TRIP_UUID, 'a schema:NoteDigitalDocument ;\n\tschema:name "Trip" ;\n\tcerbo:slug "trip" ;\n\tcerbo:virtualPath "img"', {
    'page.md': '# Trip\n\nA trip with a map.\n',
  });
  object(
    vaultDir,
    MEMORY_UUID,
    'a cerbo:AgentMemory ;\n\tschema:name "Trip rule" ;\n\tschema:description "Trips go to img" ;\n\tcerbo:memoryKind "feedback" ;\n\tcerbo:virtualPath "Agent memory"',
    { 'page.md': '# Trip rule\n\nTrips go to img.\n' },
  );
}
