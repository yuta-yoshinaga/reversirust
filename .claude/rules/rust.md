---
globs: ["**/*.rs"]
---
# Rust Development Rules

- Format Rust files with `cargo fmt --all`.
- Run `cargo clippy --all-targets --locked -- -D warnings` and resolve findings.
- Follow TDD: write a failing test, make it pass, then refactor.
- Run tests with `cargo test --locked`.
- Dependencies point inward: infrastructure -> adapter -> usecase -> domain.
- Keep tests deterministic by replacing randomness with `Picker`.
- Do not change `tests/golden/` expected values to match an implementation.
- Keep line coverage at 80% or higher with `scripts/coverage.sh`.
