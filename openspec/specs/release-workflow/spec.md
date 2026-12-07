# Release Workflow

## Purpose
Define the release automation used to version, build, and publish Cerbo releases.

## Requirements

### Requirement: Manual release dispatch
The system SHALL provide a manual GitHub Actions release workflow that starts from a user-selected semantic version bump level, `auto` by default.

#### Scenario: User starts a release
- **WHEN** a maintainer manually triggers the workflow and selects `major`, `minor`, or `patch`
- **THEN** the workflow SHALL compute the next semantic version from the latest tag and the selected bump level

#### Scenario: Automatic bump level
- **WHEN** a maintainer triggers the workflow with `auto`
- **THEN** the bump level SHALL come from the Conventional Commits since the latest tag: major for a breaking change, minor for a `feat`, patch otherwise
- **AND** while the major version is 0, each level SHALL move one down (breaking is minor, everything else patch)
- **AND** `chore(release)` commits SHALL not count, and the workflow SHALL fail when no other commit is left

### Requirement: Build version between releases
A build of a commit that is not a release commit SHALL carry semver build metadata after the release version: the commits since the release, the short commit prefixed with `g`, and `dirty` for uncommitted changes.

#### Scenario: Build after a release
- **WHEN** the CLI or the desktop app is built 137 commits after release 0.1.0, at commit `03f65c3`, with uncommitted changes
- **THEN** `cerbo --version` and the desktop About dialog SHALL show `0.1.0+137.g03f65c3.dirty`

#### Scenario: Build of a release commit
- **WHEN** the release commit of 0.2.0 is built without changes
- **THEN** the version SHALL be `0.2.0`

### Requirement: Version sync before tagging
The system SHALL update all release version metadata before creating the release tag.

#### Scenario: Version metadata is updated
- **WHEN** the workflow prepares a new release
- **THEN** the workflow SHALL update the repository version files so the source tree matches the release version

### Requirement: Linux release artifacts
The system SHALL build Linux release artifacts for `tgz`, `AppImage`, `deb`, and `rpm`.

#### Scenario: Linux artifacts are built
- **WHEN** the workflow runs on a Linux runner for a release tag
- **THEN** the workflow SHALL produce `tgz`, `AppImage`, `deb`, and `rpm` artifacts for upload

### Requirement: macOS release artifact
The system SHOULD build a macOS `dmg` release artifact in a follow-up change once the Nix packaging issue is resolved.

#### Scenario: Release without a macOS artifact
- **WHEN** a release is built while the Nix packaging issue is unresolved
- **THEN** the release MAY lack a macOS `dmg` artifact

### Requirement: PR-based release notes
The system SHALL generate release notes from merged pull requests between the previous tag and the new tag.

#### Scenario: Release notes are generated
- **WHEN** the workflow publishes a release
- **THEN** the workflow SHALL summarize merged PRs in the tag range into short release notes

### Requirement: Publish GitHub release assets
The system SHALL publish a GitHub Release for the new tag and upload all built artifacts to it.

#### Scenario: Release is published
- **WHEN** all build jobs complete successfully
- **THEN** the workflow SHALL create or update the GitHub Release for the tag and upload all artifacts

### Requirement: Installation instructions included
The system SHALL include concise installation instructions for CLI and desktop users in the GitHub Release body.

#### Scenario: Instructions are shown
- **WHEN** the GitHub Release is created
- **THEN** the release body SHALL include installation instructions for Nix-based systems, Debian-based systems, Red Hat-based systems, and macOS
- **AND WHEN** the instructions are displayed
- **THEN** they SHALL distinguish between the `cerbo` CLI and `cerbo-desktop` application

### Requirement: Bounded release jobs
The system SHALL enforce a 20 minute timeout on each release job.

#### Scenario: Release job hangs
- **WHEN** any job in the release workflow exceeds 20 minutes
- **THEN** GitHub Actions SHALL terminate the job

### Requirement: Local workflow validation
The system SHALL provide a flake-backed local validation path for the release workflow so maintainers can test workflow commands before pushing.

#### Scenario: Maintainer validates the workflow locally
- **WHEN** a maintainer runs the repo's flake validation command in the Nix environment
- **THEN** the workflow-related commands and checks SHALL run locally with the same dependencies used in CI
