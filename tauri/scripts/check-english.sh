#!/bin/zsh
# T13b: fails when a comment, a Rust function name, a vitest title or a script message looks Italian.
# Allowlisted compatibility names: README «Names kept for compatibility». Needs node (npm ci already
# installs it for the build). Same options as scripts/check-english.mjs (--count: findings per file).
set -u
cd "${0:A:h}/.."
exec node scripts/check-english.mjs "$@"
