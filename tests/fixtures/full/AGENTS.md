# Agent Guide

This repository is a demonstration harness for agentlint integration fixtures.

## Commands

- Build: `cargo build --workspace`
- Test: `cargo nextest run --workspace`
- Lint: `cargo clippy --workspace -- -D warnings`

## Conventions

- Read `CLAUDE.md` before changing validator behavior.
- Keep fixture files realistic and self-consistent.
