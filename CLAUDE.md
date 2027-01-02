# ReversiRust

## Overview

ReversiRust serves a browser Reversi game. The Rust server applies the game rules, chooses CPU moves, and returns drawing events to the shared page.

## Requirements

Install Rust 1.101.0 with the `rustfmt` and `clippy` components from `rust-toolchain.toml`. Docker is needed to build and smoke test the production image. Node.js 26 and npm are needed for the shared page browser tests.

## Commands

- `cargo run --release` starts the server from the repository root. Set `PORT` to choose a port; the default is 80.
- `cargo test` runs Rust tests.
- `scripts/coverage.sh` checks that line coverage is at least 80%. It needs `cargo-llvm-cov` and the `llvm-tools` component of rustup.
- `cargo build --release --locked` builds the server used by the browser tests.
- `.claude/receipt-check.sh` runs formatting, clippy, and Rust tests.
- `scripts/api-docs.sh` builds the API documentation in `_site/`.
- `scripts/shared-page.sh check` checks the shared page copy.
- `scripts/smoke-image.sh reversirust` checks a built Docker image.

## Architecture

`src/domain/` contains the board, rules, CPU, and game state. `src/usecase/` runs game operations. `src/adapter/` translates requests and builds replies. `src/infrastructure/` serves HTTP routes, assets, sessions, cookies, and `/version`.

The session store is in memory. After a restart, the game is restored from the browser's game cookie. If the cookie format changes, increase its version and continue reading the previous version.

The authoritative page and server contract is [reversigo's `docs/page-server-contract.md`](https://github.com/yuta-yoshinaga/reversigo/blob/develop/docs/page-server-contract.md).

`public/` is a copy of the tag in `scripts/shared-page.version`. Do not edit it here. Make page changes in reversigo, then run `scripts/shared-page.sh sync <tag>`.

`tests/golden/` records the Go version's behavior. Do not change expected results to match an implementation. Recreate the records only with `tests/golden/generate.sh`. Tests fix randomness by replacing `Picker`. Line coverage must remain at least 80%.

## Shared hooks

The files in `.claude/hooks/shared-hooks.manifest` are exact copies from repo-standards, at the commit in `scripts/shared-hooks.conf`. CI fails when a copy differs. Change them in repo-standards, then run `scripts/shared-hooks.sh sync <SHA>` here with a commit of its `main`. Run `scripts/hooks-test.sh` after changing `.claude/` or `.agents/`.

The direction of dependencies follows `docs/design.md` of repo-standards. CI checks it with `scripts/check_design.py` from there.

## Skills, agents, and rules

Use `.claude/skills/land-pr` to check required PR gates and `.claude/skills/mutation-proof` to verify that a focused Rust test catches a mutation. The `vacuous-test-hunter` agent reviews Rust tests for assertions that miss claimed behavior. Repository contracts and Rust development rules are in `.agents/rules/` and `.claude/rules/rust.md`.

## Testing

Run the relevant Rust tests with `cargo test`, and use `scripts/shared-page.sh check` after page-related changes. The CI also builds and smoke tests the Docker image and runs the shared page browser tests against this server.

## Git workflow

`develop` is the default branch and the target for pull requests. A push to `master` deploys production and creates a GitHub Release. Pushes, pull requests, and merges require an explicit instruction in the current session.

The Verify Deploy workflow checks production after pushes to `master` and daily. The Vulnerability Check workflow runs Cargo Audit on pull requests to `develop` or `master`, weekly, and when started manually.

Render deploys `master` using the root Dockerfile. The service is `reversirust`, its health check is `/`, and its Build Filter is `Dockerfile, .dockerignore, Cargo.toml, Cargo.lock, src/**, public/**`. When adding a file used by the image, add it to this list and to Render's Build Filter. When changing Render's Build Filter, update `scripts/verify-deploy.sh` to keep its site file list in sync.

`/version` returns the commit that is running.

`.github/workflows/api-docs.yml` builds the documentation from the `///` and `//!` comments with rustdoc, and publishes it at https://yuta-yoshinaga.github.io/reversirust/ on every push to `develop`. A public item without a description or a broken link fails the build.

## Commit message format

Use Conventional Commits: `<type>[optional scope]: <description>`. Use a short, lowercase, imperative description without a period. Common types are `feat`, `fix`, `refactor`, `perf`, `docs`, `test`, `ci` and `chore`.

## Core principles

- Keep the Rust behavior aligned with the Go golden records.
- Keep the shared page unchanged in this repository; update it in reversigo and sync its release tag.
- Preserve the page and server contract when changing the HTTP interface or cookies.
- Keep production image inputs in sync with Render's Build Filter.
