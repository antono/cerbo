## ADDED Requirements

### Requirement: Agilo shows pictures to the model

Agilo SHALL declare that it takes images. A picture of a message SHALL be sent to the model as an image when the model list says the model reads images or does not say. When the model list says the model does not read images, Agilo SHALL give the model a text line with the picture's name and its `file://` link instead. When the model list does not say and the API refuses a request that holds pictures, Agilo SHALL ask once more with the pictures replaced by those text lines and SHALL keep doing so for that model in the session. A conversation summary SHALL NOT hold picture bytes.

#### Scenario: Vision model
- **WHEN** the session's model lists `image` among its input modalities and a message carries a picture
- **THEN** the request to the model SHALL hold the message's text and the picture as an image part

#### Scenario: Text-only model
- **WHEN** the session's model lists only `text` as input and a message carries `shot.png`
- **THEN** the request SHALL hold a line that names `shot.png` and its link, and no image part

#### Scenario: Unknown model refuses
- **WHEN** the model list gives no modalities, a message carries a picture and the API answers the request with HTTP 400
- **THEN** Agilo SHALL ask again with the picture as a text line, and the turn SHALL go on
