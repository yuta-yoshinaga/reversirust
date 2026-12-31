#!/usr/bin/env bash
# Build the API documentation in _site/. A public item without a description, or a
# broken link, fails the build. Private items are shown too, because they explain the rules.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
target=${CARGO_TARGET_DIR:-target}
rm -rf "$target/doc" _site
RUSTDOCFLAGS='-D warnings -D missing_docs' cargo doc --locked --no-deps --lib --document-private-items
cp -r "$target/doc" _site
# rustdoc has no page at the top.
printf '<!DOCTYPE html>\n<meta charset="utf-8">\n<title>ReversiRust</title>\n<meta http-equiv="refresh" content="0; url=reversirust/">\n<a href="reversirust/">ReversiRust</a>\n' > _site/index.html
# GitHub Pages refuses a file that not everyone can read, such as the lock file of cargo.
rm -f _site/.lock
chmod -R a+rX _site
