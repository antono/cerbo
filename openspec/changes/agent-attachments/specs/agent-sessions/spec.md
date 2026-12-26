## ADDED Requirements

### Requirement: Attachments of a message

A message MAY carry attachments: files with a name, a media type and their bytes. The daemon SHALL refuse a message with more than 10 attachments, with an attachment over 10 MiB or with more than 20 MiB of attachments, and SHALL say which limit was passed. The daemon SHALL keep the attachments of a session in a private directory beside the session's feed, outside the vault, and SHALL remove it when the session is deleted. The feed SHALL record each attachment of a message by name, media type and size, without its bytes; old feeds without attachments SHALL still be read.

The agent SHALL get each attachment in the form it declared it takes: a picture as an image block when it takes images, audio as an audio block when it takes audio, a text file as an embedded text resource when it takes embedded context. Any other attachment, and one whose form the agent does not take, SHALL be given as a resource link to the stored file's `file://` path with its name, media type and size. The sandbox SHALL let the agent read the session's attachments and nothing else of the session store.

#### Scenario: Picture for an agent that takes images
- **WHEN** a message carries `shot.png` and the agent declared `image`
- **THEN** the agent SHALL receive an image block with the picture's bytes and media type

#### Scenario: Picture for an agent that does not take images
- **WHEN** a message carries `shot.png` and the agent did not declare `image`
- **THEN** the agent SHALL receive a resource link named `shot.png` to a `file://` path that holds the picture

#### Scenario: Text file
- **WHEN** a message carries `notes.txt` and the agent declared `embeddedContext`
- **THEN** the agent SHALL receive an embedded resource with the file's text

#### Scenario: PDF
- **WHEN** a message carries `report.pdf`
- **THEN** the agent SHALL receive a resource link to the stored file, with `application/pdf` and its size

#### Scenario: Read the link in the sandbox
- **WHEN** a sandboxed agent reads the path of a resource link it got
- **THEN** it SHALL read the file, and it SHALL NOT be able to read the session's feed

#### Scenario: Too much
- **WHEN** a message carries 21 MiB of attachments
- **THEN** the daemon SHALL refuse it, name the 20 MiB limit, and the agent SHALL get nothing

#### Scenario: Delete the session
- **WHEN** a session with attachments is deleted
- **THEN** its attachment files SHALL be gone
