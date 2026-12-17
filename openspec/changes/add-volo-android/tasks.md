## 1. Daemon

- [x] 1.1 Move the MCP server to `cerboid::mcp` (with guides and tests); `cerbo mcp` calls it
- [x] 1.2 Volo's agent loop returns on closed input instead of exiting
- [x] 1.3 In-process ACP transport in `AcpClient`
- [x] 1.4 Volo MCP connector with `cerbo:in-process` entries
- [x] 1.5 `volo_in_process` in registry and sessions, on for Android

## 2. Tests and build

- [x] 2.1 Daemon test of in-process Volo against a mock API with the real tools
- [x] 2.2 Existing CLI, daemon and e2e agent tests still pass; e2e `volo-in-process` on a phone
- [x] 2.3 Cross-compile for Android (debug APK, aarch64)
