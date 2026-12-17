# Spec Delta

## Purpose

When an agent reads a page, the memories saved about that page come with it,
so the agent applies what it learned without having to remember to look.

## ADDED Requirements

### Requirement: Linked memories come with the page

The answer of `read_page` SHALL hold a `memories` list: every memory of the
vault whose body links to the page read with `cerbo:///<uuid>`, each as uuid,
title, description and kind, without its body, ordered by title. A page that
no memory links to SHALL have an empty list. A memory in the trash SHALL NOT
be listed.

#### Scenario: A rule about a page

- **WHEN** a memory "Hardware pages go to the Hardware tree" links to the page Hardware and the agent reads Hardware
- **THEN** the answer's `memories` holds that memory's uuid, title, description and kind

#### Scenario: No linked memory

- **WHEN** the agent reads a page no memory links to
- **THEN** `memories` is an empty list

#### Scenario: Deleted memory

- **WHEN** the memory linking to the page was moved to the trash
- **THEN** it is not in `memories`

### Requirement: Recall reflects the files

`memories` SHALL reflect the memory files as they are when `read_page` is
called, so a memory written earlier in the same session is recalled on the
next read of the page, whether or not the semantic index has caught up.

#### Scenario: Written in the same session

- **WHEN** the agent writes a memory linking to page P and then reads P
- **THEN** the new memory is in `memories`
