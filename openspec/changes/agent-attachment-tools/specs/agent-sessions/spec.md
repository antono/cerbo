## ADDED Requirements

### Requirement: A message names its stored files

The text an agent gets for a message with attachments SHALL end with one line per attachment giving its name, media type, size and the path of the stored file, whatever form the attachment itself is given in.

#### Scenario: Picture given as an image block
- **WHEN** a message carries `shot.png` and the agent takes images
- **THEN** the agent SHALL receive the image block, and the message text SHALL name `shot.png` and the path of the stored file

#### Scenario: No attachments
- **WHEN** a message carries no attachment
- **THEN** its text SHALL be unchanged
