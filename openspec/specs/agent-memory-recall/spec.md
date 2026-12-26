# agent-memory-recall Specification

## Purpose

When an agent reads a page, the memories saved about that page come with it,
so the agent applies what it learned without having to remember to look.

## Requirements

### Requirement: Linked memories come with the page

The answer of `page_read` SHALL hold a `memories` list: every memory of the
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

`memories` SHALL reflect the memory files as they are when `page_read` is
called, so a memory written earlier in the same session is recalled on the
next read of the page, whether or not the semantic index has caught up.

#### Scenario: Written in the same session

- **WHEN** the agent writes a memory linking to page P and then reads P
- **THEN** the new memory is in `memories`

### Requirement: Linked memories come with databases, views and ontologies

The answers of `database_read`, `view_read` and `ontology_read` SHALL hold a
`memories` list built as for `page_read`: every memory whose body links to the
database, view or vault ontology read, with the same fields, order and trash
rule. For `ontology_read` the object is the vault ontology the prefix names;
a prefix with no ontology object in the vault SHALL have an empty list.

#### Scenario: A rule about a database

- **WHEN** a memory links to the database Expenses and the agent reads Expenses with `database_read`
- **THEN** the answer's `memories` holds that memory's uuid, title, description and kind

#### Scenario: A rule about a view

- **WHEN** a memory links to a view and the agent reads it with `view_read`
- **THEN** the answer's `memories` holds that memory

#### Scenario: A rule about an ontology

- **WHEN** a memory links to the vault ontology of prefix `ex` and the agent calls `ontology_read` for `ex`
- **THEN** the answer's `memories` holds that memory

#### Scenario: Built-in vocabulary

- **WHEN** the agent calls `ontology_read` for a prefix with no ontology object in the vault
- **THEN** `memories` is an empty list
