#!/usr/bin/env python3
"""Cerbo's semantic version: the next release and the version files.

    version.py next [auto|major|minor|patch]
        Print the next release as `key=value` lines (previous_tag, bump,
        version, tag), ready for $GITHUB_OUTPUT. `auto` (the default) reads
        the Conventional Commits since the latest `v*` tag.

    version.py set VERSION
        Write VERSION into every version-bearing file, and the commit count
        the release commit will have (`release-rev-count` in cli/Cargo.toml),
        from which a build between releases tells how far it is from it.

    version.py dev
        The version of the checkout as builds show it between releases:
        `0.1.0+134.g03f65c3` (134 commits after v0.1.0), `.dirty` appended for
        uncommitted changes; the bare version on a clean release commit.

Rules for `auto` (Conventional Commits 1.0.0, Cargo's reading of 0.x):
a breaking change (`type!:` or a `BREAKING CHANGE:` footer) is major, a
`feat` minor, anything else patch. Before 1.0.0 every level moves one down:
breaking is minor, `feat` and the rest patch. Release commits
(`chore(release): …`) do not count.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

CARGO_FILES = ["core/Cargo.toml", "cli/Cargo.toml", "cerboid/Cargo.toml", "src-tauri/Cargo.toml"]
# The native desktop app: one version with the daemon it starts.
CARGO_FILES += sorted(str(p.relative_to(ROOT)) for p in ROOT.glob("desktop/*/Cargo.toml"))
# The experimental one on Rune, a workspace with its own lock file.
CARGO_FILES += ["cerbruno/Cargo.toml"]
JSON_FILES = ["package.json", "src-tauri/tauri.conf.json"]
VERSION_FILES = CARGO_FILES + JSON_FILES

SUBJECT = re.compile(r"^(?P<type>[a-zA-Z]+)(\([^)]*\))?(?P<bang>!)?:")
BREAKING_FOOTER = re.compile(r"^BREAKING[ -]CHANGE:", re.MULTILINE)
LEVELS = ["patch", "minor", "major"]


def git(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(ROOT), *args], text=True).strip()


def parse(version: str) -> tuple[int, int, int]:
    major, minor, patch = (int(p) for p in version.removeprefix("v").split("."))
    return major, minor, patch


def commit_level(message: str) -> str | None:
    """The bump one commit asks for, before the 0.x rule; None for a release commit."""
    subject = message.split("\n", 1)[0]
    m = SUBJECT.match(subject)
    if m and m.group("type") == "chore" and subject.startswith("chore(release)"):
        return None
    if (m and m.group("bang")) or BREAKING_FOOTER.search(message):
        return "major"
    if m and m.group("type") == "feat":
        return "minor"
    return "patch"


def auto_level(messages: list[str], current: tuple[int, int, int]) -> str | None:
    """The bump for these commits, with the 0.x rule; None when nothing to release."""
    levels = [lvl for lvl in map(commit_level, messages) if lvl is not None]
    if not levels:
        return None
    level = max(levels, key=LEVELS.index)
    if current[0] == 0:
        level = LEVELS[max(0, LEVELS.index(level) - 1)]
    return level


def bumped(current: tuple[int, int, int], level: str) -> str:
    major, minor, patch = current
    if level == "major":
        return f"{major + 1}.0.0"
    if level == "minor":
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def latest_tag() -> str | None:
    tags = git("tag", "--list", "v[0-9]*", "--sort=-version:refname").splitlines()
    return tags[0] if tags else None


def messages_since(tag: str | None) -> list[str]:
    span = f"{tag}..HEAD" if tag else "HEAD"
    raw = git("log", "--format=%B%x00", span)
    return [m.strip() for m in raw.split("\x00") if m.strip()]


def cmd_next(bump: str) -> int:
    tag = latest_tag()
    current = parse(tag) if tag else (0, 0, 0)
    if bump == "auto":
        level = auto_level(messages_since(tag), current)
        if level is None:
            print(f"nothing to release since {tag}", file=sys.stderr)
            return 1
    elif bump in LEVELS:
        level = bump
    else:
        print(f"unknown bump: {bump}", file=sys.stderr)
        return 2
    version = bumped(current, level)
    print(f"previous_tag={tag or 'v0.0.0'}")
    print(f"bump={level}")
    print(f"version={version}")
    print(f"tag=v{version}")
    return 0


def set_cargo_version(text: str, version: str, rev_count: int | None) -> str:
    text, n = re.subn(r'(?m)^version = "[^"]+"$', f'version = "{version}"', text, count=1)
    if n != 1:
        raise SystemExit("no package version line")
    if rev_count is not None:
        text, n = re.subn(r"(?m)^release-rev-count = \d+$", f"release-rev-count = {rev_count}", text, count=1)
        if n != 1:
            raise SystemExit("no release-rev-count line")
    return text


def cmd_set(version: str) -> int:
    parse(version)  # validates
    # The release commit comes right after HEAD.
    rev_count = int(git("rev-list", "--count", "HEAD")) + 1
    for rel in CARGO_FILES:
        path = ROOT / rel
        count = rev_count if rel == "cli/Cargo.toml" else None
        path.write_text(set_cargo_version(path.read_text(encoding="utf-8"), version, count), encoding="utf-8")
    for rel in JSON_FILES:
        path = ROOT / rel
        data = json.loads(path.read_text(encoding="utf-8"))
        data["version"] = version
        path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print(f"set {version} (release commit #{rev_count}) in {', '.join(VERSION_FILES)}")
    return 0


def dev_version(describe: str) -> str:
    """`v0.1.0-134-g03f65c3[-dirty]` (git describe --long) as the build version."""
    m = re.fullmatch(r"v(\d+\.\d+\.\d+)-(\d+)-g([0-9a-f]+)(-dirty)?", describe)
    if not m:
        raise ValueError(f"unexpected describe output: {describe}")
    version, count, rev, dirty = m.groups()
    if count == "0" and not dirty:
        return version
    meta = [count, f"g{rev[:7]}"] + (["dirty"] if dirty else [])
    return f"{version}+{'.'.join(meta)}"


def cmd_dev() -> int:
    print(dev_version(git("describe", "--tags", "--long", "--match", "v[0-9]*", "--dirty", "--abbrev=7")))
    return 0


def main(argv: list[str]) -> int:
    if len(argv) >= 1 and argv[0] == "next":
        return cmd_next(argv[1] if len(argv) > 1 else "auto")
    if len(argv) == 2 and argv[0] == "set":
        return cmd_set(argv[1])
    if argv == ["dev"]:
        return cmd_dev()
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
