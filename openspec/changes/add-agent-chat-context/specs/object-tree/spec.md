# Spec Delta

## MODIFIED Requirements

### Requirement: Object row actions
A non-page object's row menu SHALL offer Open, Add to chat context, Move to…, Rename and Delete. Move SHALL change only the object's virtual path; Rename SHALL change only its title; Delete SHALL move it to the trash after confirmation; Add to chat context SHALL add the object to the agent composer's context.

#### Scenario: Move an ontology
- **WHEN** the person moves the ontology "Vocab" to the folder `meta`
- **THEN** its virtual path is `meta`, its other files are unchanged, and the tree shows it under `meta`

#### Scenario: Rename an attachment
- **WHEN** the person renames the attachment titled `map.png` to `Berlin map`
- **THEN** its title is `Berlin map` and its file keeps its name

#### Scenario: Add an ontology to the chat context
- **WHEN** the person chooses Add to chat context on the ontology "Vocab"
- **THEN** the agent composer shows a chip "Vocab"
