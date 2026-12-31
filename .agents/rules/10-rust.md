---
trigger: always_on
---
# Rust Rules

- Format Rust files with `cargo fmt --all`.
- Run clippy with `cargo clippy --all-targets --locked -- -D warnings`.
- Follow TDD: write a failing test, make it pass, then refactor.
- Tests run with `cargo test --locked`.
- Dependencies point inward: infrastructure -> adapter -> usecase -> domain.
- Keep tests deterministic by replacing randomness with `Picker`.
- Do not change `tests/golden/` expected values to match an implementation.
- Keep line coverage at 80% or higher with `scripts/coverage.sh`.
