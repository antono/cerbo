## 1. Init

- [x] 1.1 Leave `Commands::Init` out of CWD auto-registration in `cli/src/main.rs`
- [x] 1.2 Test: `init` in a subfolder of an unregistered vault registers only the new one

## 2. Tests

- [x] 2.1 `cerbo_cmd` runs from an empty folder of its own by default
- [x] 2.2 `cargo test -p cerbo --test cli_integration` passes in the checkout
