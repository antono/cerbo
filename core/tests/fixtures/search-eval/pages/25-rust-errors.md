+++
uuid = "5ea7c4e0-0000-4000-8000-000000000025"
title = "Rust error handling"
+++
Libraries define their own error enums with `thiserror`; applications use `anyhow` and add context with `.context("…")`.

```rust
#[derive(Debug, thiserror::Error)]
enum StoreError {
    #[error("not found: {0}")]
    NotFound(String),
}
```

Never `unwrap()` on input from the user; `?` converts errors through `From`.
