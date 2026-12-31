---
name: mutation-proof
description: Check that a focused Rust test detects a one-literal mutation and restore the source bytes exactly.
allowed-tools: Read, Grep, Glob, Bash
argument-hint: "<file> <old-literal> <new-literal> -- <test command...>"
---

# Mutation Proof

Use a small change that should break a real assertion. This example changes the white page number and runs its focused test:

```bash
bash .claude/skills/mutation-proof/scripts/mutate.sh src/domain/color.rs 'Self::White => 2,' 'Self::White => 3,' -- cargo test --locked --lib domain::color::tests::page_numbers_and_opponents_match_protocol
```

The old literal must occur exactly once. The script restores the original bytes, including CRLF, before the baseline run. It sums every Rust `test result:` line, since cargo emits one for each test binary. Execution count is passed plus failed. `PROVEN` requires at least one executed test and at least one failure after mutation, then a successful restored run. A successful mutated command with tests executed is `NOT PROVEN`. Zero executed tests, or a mutated command that fails without a failed test, is `INCONCLUSIVE`. A failed restored command is `BROKEN BASELINE`. All outcomes except `PROVEN` exit 1. An ambiguous literal exits 3 without editing the file.
