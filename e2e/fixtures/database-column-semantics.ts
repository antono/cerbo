import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

/**
 * `*database-column-semantics*` specs (change `add-database-column-semantics`):
 * the vault-owned vocabulary "Hardware" (prefix `hw`: classes `hw:Computer`,
 * `hw:GPU`, `hw:CPU`, properties `hw:gpu`, `hw:weight`), the database
 * "Hardware" with a table `computers` whose columns cover the new types, the
 * pages "RTX 4090" (a `hw:GPU`) and "Ryzen 9" (a `hw:CPU`), and the page
 * "Builds" that links to the database.
 */
export const DATABASE_COLUMN_SEMANTICS_SPEC = 'database-column-semantics';
export const HARDWARE_ONTOLOGY_UUID = 'b7000137-0000-4000-8000-000000000001';
export const HARDWARE_DATABASE_UUID = 'b7000137-0000-4000-8000-000000000002';
export const BUILDS_PAGE_UUID = 'b7000137-0000-4000-8000-000000000003';
export const GPU_PAGE_UUID = 'b7000137-0000-4000-8000-000000000004';
export const CPU_PAGE_UUID = 'b7000137-0000-4000-8000-000000000005';
export const HARDWARE_NS = `cerbo:///${HARDWARE_ONTOLOGY_UUID}#`;

const PREFIXES = '@prefix schema: <https://schema.org/> .\n@prefix cerbo: <cerbo://system/ontology/> .\n';
const HW_PREFIX = `@prefix hw: <${HARDWARE_NS}> .\n`;

const HARDWARE_TTL = `@prefix hw: <${HARDWARE_NS}> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
hw:Computer a rdfs:Class ; rdfs:label "Computer" .
hw:GPU a rdfs:Class ; rdfs:label "GPU" .
hw:CPU a rdfs:Class ; rdfs:label "CPU" .
hw:gpu a owl:ObjectProperty ; rdfs:label "gpu" .
hw:weight a owl:DatatypeProperty ; rdfs:label "weight" .
`;

const SCHEMA_TOML = [
  '[[table]]',
  'name = "computers"',
  'class = "hw:Computer"',
  '[[table.column]]',
  'name = "id"',
  '[[table.column]]',
  'name = "name"',
  '[[table.column]]',
  'name = "price"',
  'type = "number"',
  'unit = "EUR"',
  '[[table.column]]',
  'name = "status"',
  'type = "enum"',
  '[[table.column.options]]',
  'value = "planned"',
  '[[table.column.options]]',
  'value = "built"',
  '[[table.column]]',
  'name = "tags"',
  'type = "enum"',
  'multiple = true',
  '[[table.column.options]]',
  'value = "gpu"',
  '[[table.column.options]]',
  'value = "linux"',
  '[[table.column.options]]',
  'value = "portable"',
  '[[table.column]]',
  'name = "homepage"',
  'type = "url"',
  '[[table.column]]',
  'name = "contact"',
  'type = "email"',
  '[[table.column]]',
  'name = "assembled"',
  'type = "datetime"',
  '[[table.column]]',
  'name = "uptime"',
  'type = "duration"',
  '[[table.column]]',
  'name = "gpu"',
  'type = "page"',
  'class = "hw:GPU"',
  'property = "hw:gpu"',
  'multiple = true',
  '',
].join('\n');

// `\\n` is the escape of a line break inside a cell (a backslash and an n).
const COMPUTERS_CSV = [
  'id,name,price,status,tags,homepage,contact,assembled,uptime,gpu',
  `c1,Workstation,1200,planned,gpu\\nlinux,https://example.org/ws,ops@example.org,2026-03-01T09:30,PT2H30M,cerbo:///${GPU_PAGE_UUID}`,
  `c2,Laptop,850,built,portable,,,,,cerbo:///${CPU_PAGE_UUID}`,
  '',
].join('\n');

/** Write an object: its `meta.ttl` (with `extraPrefixes`) and its other files. */
function object(vaultDir: string, uuid: string, meta: string, files: Record<string, string>, extraPrefixes = ''): void {
  const dir = join(vaultDir, 'vault', uuid);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'meta.ttl'), `${PREFIXES}${extraPrefixes}<cerbo:///${uuid}> ${meta} .\n`);
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
}

/** Write the Hardware vocabulary, database, pages and the prefix `hw` into `vaultDir`. */
export function writeColumnSemanticsFixture(vaultDir: string): void {
  object(vaultDir, HARDWARE_ONTOLOGY_UUID, 'a schema:DefinedTermSet ;\n\tschema:name "Hardware" ;\n\tcerbo:vaultOwned "true"', {
    'ontology.ttl': HARDWARE_TTL,
  });

  const db = join(vaultDir, 'vault', HARDWARE_DATABASE_UUID);
  mkdirSync(join(db, 'tables'), { recursive: true });
  writeFileSync(join(db, 'meta.ttl'), `${PREFIXES}<cerbo:///${HARDWARE_DATABASE_UUID}> a schema:Dataset ;\n\tschema:name "Hardware" .\n`);
  writeFileSync(join(db, 'schema.toml'), SCHEMA_TOML);
  writeFileSync(join(db, 'tables', 'computers.csv'), COMPUTERS_CSV);

  object(vaultDir, GPU_PAGE_UUID, `a schema:NoteDigitalDocument, hw:GPU ;\n\tschema:name "RTX 4090" ;\n\tcerbo:slug "rtx-4090"`, {
    'page.md': '# RTX 4090\n',
  }, HW_PREFIX);
  object(vaultDir, CPU_PAGE_UUID, `a schema:NoteDigitalDocument, hw:CPU ;\n\tschema:name "Ryzen 9" ;\n\tcerbo:slug "ryzen-9"`, {
    'page.md': '# Ryzen 9\n',
  }, HW_PREFIX);
  object(vaultDir, BUILDS_PAGE_UUID, 'a schema:NoteDigitalDocument ;\n\tschema:name "Builds" ;\n\tcerbo:slug "builds"', {
    'page.md': `# Builds\n\nParts and machines: [Hardware](cerbo:///${HARDWARE_DATABASE_UUID}).\n`,
  });

  appendFileSync(
    join(vaultDir, 'cerbo.toml'),
    `\n[prefixes.hw]\nnamespace = "${HARDWARE_NS}"\nontology = "${HARDWARE_ONTOLOGY_UUID}"\n`,
  );
}
