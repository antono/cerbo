import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

/**
 * `*ontology-viewer*` specs (change `add-ontology-viewer`): the vault-owned
 * vocabulary "Kitchen" (prefix `my`), the imported ontology "Pets" (prefix
 * `pet`) still in the old shape (its Turtle in `page.md`, moved to
 * `ontology.ttl` when the vault opens), and the page "Pie", annotated as a
 * `my:Soup`, that links to both.
 */
export const ONTOLOGY_VIEWER_SPEC = 'ontology-viewer';
export const KITCHEN_UUID = 'a7000137-0000-4000-8000-000000000001';
export const PETS_UUID = 'a7000137-0000-4000-8000-000000000002';
export const PIE_UUID = 'a7000137-0000-4000-8000-000000000003';
export const KITCHEN_NS = `cerbo:///${KITCHEN_UUID}#`;
export const PETS_NS = 'https://example.org/pets#';

const PREFIXES = '@prefix schema: <https://schema.org/> .\n@prefix cerbo: <cerbo://system/ontology/> .\n';

function object(vaultDir: string, uuid: string, meta: string, files: Record<string, string>): void {
  const dir = join(vaultDir, 'vault', uuid);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'meta.ttl'), `${PREFIXES}<cerbo:///${uuid}> ${meta} .\n`);
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
}

const KITCHEN_TTL = `@prefix my: <${KITCHEN_NS}> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix schema: <https://schema.org/> .
my:Dish a rdfs:Class ; rdfs:label "Dish" ; rdfs:comment "Something cooked to be eaten" .
my:Soup a rdfs:Class ; rdfs:label "Soup" ; rdfs:subClassOf my:Dish .
my:Food a rdfs:Class ; rdfs:label "Food" .
my:Idea a rdfs:Class ; rdfs:label "Idea" ; rdfs:subClassOf schema:CreativeWork .
my:ingredient a owl:ObjectProperty ; rdfs:label "ingredient" ; rdfs:domain my:Dish ; rdfs:range my:Food .
`;

const PETS_TTL = `@prefix pet: <${PETS_NS}> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
<https://example.org/pets> a owl:Ontology ; rdfs:comment "Animals people keep" .
pet:Animal a owl:Class ; rdfs:label "Animal" .
pet:Cat a owl:Class ; rdfs:subClassOf pet:Animal .
pet:Dog a owl:Class ; rdfs:subClassOf pet:Animal .
`;

export function writeOntologyFixture(vaultDir: string): void {
  object(vaultDir, KITCHEN_UUID, 'a schema:DefinedTermSet ;\n\tschema:name "Kitchen" ;\n\tcerbo:vaultOwned "true"', {
    'ontology.ttl': KITCHEN_TTL,
  });
  object(vaultDir, PETS_UUID, 'a schema:DefinedTermSet ;\n\tschema:name "Pets" ;\n\tschema:url <https://example.org/pets.ttl>', {
    'page.md': PETS_TTL,
  });
  object(vaultDir, PIE_UUID, 'a schema:NoteDigitalDocument ;\n\tschema:name "Pie" ;\n\tcerbo:slug "pie"', {
    'page.md': `# Pie\n\n[Pie]{my:Soup} for the winter.\n\nSee [Kitchen](cerbo:///${KITCHEN_UUID}) and [Pets](cerbo:///${PETS_UUID}).\n`,
    'annotations.ttl': `${PREFIXES}<cerbo:///${PIE_UUID}> schema:mentions [ a <${KITCHEN_NS}Soup> ; schema:name "Pie" ] .\n`,
  });
  appendFileSync(
    join(vaultDir, 'cerbo.toml'),
    `\n[prefixes.my]\nnamespace = "${KITCHEN_NS}"\nontology = "${KITCHEN_UUID}"\n\n[prefixes.pet]\nnamespace = "${PETS_NS}"\nontology = "${PETS_UUID}"\n`,
  );
}
