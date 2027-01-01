## MODIFIED Requirements

### Requirement: Lives beside the current desktop app

`cerbruno` SHALL be a separate program from `cerbo-tauri`. Building or running it SHALL NOT change how `cerbo-tauri` builds, starts or behaves, and both SHALL be able to have the same vault open at once.

#### Scenario: Both apps on one vault
- **WHEN** a vault is open in `cerbo-tauri` and the person opens it in `cerbruno`
- **THEN** both SHALL keep running and show the vault's objects
