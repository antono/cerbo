import { describe, expect, it } from "vitest";
import {
  canCreateRepository,
  canMigrate,
  commitsAroundMigrate,
  isShared,
  listNames,
  migrationNotices,
  needsConfirmation,
  rootFilesSentence,
  type MigrationCheck,
} from "./vault-migration";

const ROOT_FILES = [
  "cerbo.toml",
  "vault/",
  "trash/",
  "README.md",
  "AGENTS.md",
  ".gitignore",
];

function check(overrides: Partial<MigrationCheck> = {}): MigrationCheck {
  return {
    path: "/home/me/vault-137",
    foreignRepo: null,
    ownRepo: false,
    extraFiles: [],
    rootFiles: ROOT_FILES,
    resuming: false,
    tooOld: null,
    ...overrides,
  };
}

describe("migration dialog notices", () => {
  it("a vault in a folder of its own gets no warning and needs no confirmation", () => {
    expect(migrationNotices(check())).toEqual([]);
    expect(migrationNotices(check({ ownRepo: true }))).toEqual([]);
    expect(isShared(check())).toBe(false);
    expect(needsConfirmation(check())).toBe(false);
  });

  it("a vault inside a code project repository asks to commit first and to move the vault", () => {
    const c = check({ foreignRepo: "/home/me/project" });
    const kinds = migrationNotices(c).map((n) => n.kind);
    expect(kinds).toEqual(["foreign-repo", "commit-first", "move-advice"]);
    expect(migrationNotices(c)[0].text).toContain("/home/me/project");
    expect(needsConfirmation(c)).toBe(true);
  });

  it("a vault at a code project root (own repository with other files) asks to commit first", () => {
    const c = check({ ownRepo: true, extraFiles: ["Cargo.toml", "src"] });
    expect(migrationNotices(c).map((n) => n.kind)).toEqual([
      "extra-files",
      "commit-first",
      "move-advice",
    ]);
    expect(migrationNotices(c)[0].text).toContain("Cargo.toml, src");
  });

  it("other files next to a vault outside any repository recommend moving it", () => {
    const c = check({ extraFiles: ["notes.txt"] });
    expect(migrationNotices(c).map((n) => n.kind)).toEqual([
      "extra-files",
      "move-advice",
    ]);
    expect(migrationNotices(c)[0].text).toContain("notes.txt");
    expect(needsConfirmation(c)).toBe(true);
  });

  it("names what the flat layout puts at the root", () => {
    expect(rootFilesSentence(check())).toContain(
      "cerbo.toml, vault/, trash/, README.md, AGENTS.md, .gitignore",
    );
  });

  it("shortens a long list of extra files", () => {
    expect(listNames(["a", "b", "c", "d", "e", "f", "g"])).toBe(
      "a, b, c, d, e and 2 more",
    );
    expect(listNames(["a"])).toBe("a");
  });
});

describe("git choices of the migration dialog", () => {
  it("offers to create a repository only for a vault alone in its folder with none", () => {
    expect(canCreateRepository(check())).toBe(true);
    expect(commitsAroundMigrate(check())).toBe(false);
  });

  it("offers Commit and migrate, next to Migrate, in a vault that is its own repository", () => {
    expect(canCreateRepository(check({ ownRepo: true }))).toBe(false);
    expect(commitsAroundMigrate(check({ ownRepo: true }))).toBe(true);
  });

  it("neither creates a repository nor commits in a shared vault", () => {
    for (const c of [
      check({ foreignRepo: "/home/me/project" }),
      check({ extraFiles: ["notes.txt"] }),
      check({ ownRepo: true, extraFiles: ["Cargo.toml"] }),
    ]) {
      expect(canCreateRepository(c)).toBe(false);
      expect(commitsAroundMigrate(c)).toBe(false);
    }
  });
});

describe("a vault too old to migrate", () => {
  const reason = "it was made by a Cerbo from before 30 November 2026 (.cerbo/ontology-map.json)";

  it("offers no migration and no repository, whatever its folder", () => {
    expect(canMigrate(check())).toBe(true);
    for (const c of [check({ tooOld: reason }), check({ tooOld: reason, ownRepo: true })]) {
      expect(canMigrate(c)).toBe(false);
      expect(canCreateRepository(c)).toBe(false);
      expect(commitsAroundMigrate(c)).toBe(false);
    }
  });
});
