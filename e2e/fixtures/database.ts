import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

/** `*database-viewer*` specs: a database object and a page that links to it. */
export const DATABASE_VIEWER_SPEC = 'database-viewer';
export const DATABASE_UUID = 'db000137-0000-4000-8000-000000000137';
export const DATABASE_PAGE_UUID = 'db000137-0000-4000-8000-000000000138';

const PREFIXES = '@prefix schema: <https://schema.org/> .\n@prefix cerbo: <cerbo://system/ontology/> .\n';

/** Write the database "Library" (books, authors) and the page "Reading" into `vaultDir`. */
export function writeDatabaseFixture(vaultDir: string): void {
  const db = join(vaultDir, 'vault', DATABASE_UUID);
  mkdirSync(join(db, 'tables'), { recursive: true });
  writeFileSync(join(db, 'meta.ttl'), `${PREFIXES}<cerbo:///${DATABASE_UUID}> a schema:Dataset ;\n\tschema:name "Library" .\n`);
  writeFileSync(
    join(db, 'schema.toml'),
    [
      '[[table]]',
      'name = "books"',
      '[[table.column]]',
      'name = "id"',
      '[[table.column]]',
      'name = "title"',
      '[[table.column]]',
      'name = "author"',
      'type = "ref"',
      'ref = "authors"',
      '[[table.column]]',
      'name = "pages"',
      'type = "number"',
      '[[table.column]]',
      'name = "notes"',
      'type = "page"',
      '',
      '[[table]]',
      'name = "authors"',
      '[[table.column]]',
      'name = "id"',
      '[[table.column]]',
      'name = "name"',
      '',
    ].join('\n'),
  );
  writeFileSync(
    join(db, 'tables', 'books.csv'),
    `id,title,author,pages,notes\nb1,"Solaris, a novel",a1,137,cerbo:///${DATABASE_PAGE_UUID}\nb2,The Cyberiad,a1,295,\n`,
  );
  writeFileSync(join(db, 'tables', 'authors.csv'), 'id,name\na1,Stanisław Lem\n');

  const page = join(vaultDir, 'vault', DATABASE_PAGE_UUID);
  mkdirSync(page, { recursive: true });
  writeFileSync(
    join(page, 'meta.ttl'),
    `${PREFIXES}<cerbo:///${DATABASE_PAGE_UUID}> a schema:NoteDigitalDocument ;\n\tschema:name "Reading" ;\n\tcerbo:slug "reading" .\n`,
  );
  writeFileSync(join(page, 'page.md'), `# Reading\n\nMy books: [Library](cerbo:///${DATABASE_UUID}).\n`);
}
