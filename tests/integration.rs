//! End-to-end integration tests: temp directory with multi-platform files,
//! dispatched through `agentlint_core::run()` with the full validator set.

use std::fs;
use std::path::{Path, PathBuf};

use agentlint_core::behavioral::{claude, cursor, looprs};
use agentlint_core::{RunConfig, Validator, run};
use agentlint_docs::{DocsSchema, DocsValidator};
use tempfile::TempDir;

/// Assemble the same native validators as main.rs (minus docs).
fn validators() -> Vec<Box<dyn Validator>> {
    let mut v: Vec<Box<dyn Validator>> = vec![
        Box::new(claude::ClaudeValidator),
        Box::new(cursor::CursorValidator),
        Box::new(looprs::CommandsValidator),
        Box::new(looprs::HooksValidator),
        Box::new(looprs::SkillsValidator),
        Box::new(looprs::AgentsValidator),
        Box::new(looprs::RulesValidator),
        Box::new(looprs::ConfigValidator),
        Box::new(looprs::AgentJsonValidator),
    ];
    // Include declarative plugin validators (codex, gemini, pi, opencode, etc.)
    v.extend(agentlint_plugins::all_validators());
    // Docs frontmatter schema validation.
    v.push(Box::new(DocsValidator::new(DocsSchema::default())));
    v
}

/// Substantive markdown content that passes the min-lines / min-chars / heading
/// checks used by codex, gemini, pi, and opencode validators.
const VALID_MD: &str = "\
# Agent Instructions

This document provides guidance for the AI coding agent.

## Rules

- Follow the coding standards defined in the project.
- Run tests before committing changes.
- Use descriptive commit messages.

## Architecture

The project uses a hexagonal architecture with ports and adapters.
";

/// Valid Claude agent frontmatter file.
const VALID_CLAUDE_AGENT: &str = "\
---
name: test-agent
description: A test agent for integration testing
---

Do something useful.
";

/// Valid Cursor rule file (.mdc with frontmatter).
const VALID_CURSOR_RULE: &str = "\
---
description: A test cursor rule
alwaysApply: true
---

Follow these rules when editing code.
";

/// Valid opencode.json content.
const VALID_OPENCODE_JSON: &str = r#"{"model": "gpt-4"}"#;

// Tests

#[test]
fn all_valid_files_produce_zero_diagnostics() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    // Claude agent
    let agent_dir = root.join(".claude/agents");
    fs::create_dir_all(&agent_dir).unwrap();
    fs::write(agent_dir.join("helper.md"), VALID_CLAUDE_AGENT).unwrap();

    // Cursor rule
    let cursor_dir = root.join(".cursor/rules");
    fs::create_dir_all(&cursor_dir).unwrap();
    fs::write(cursor_dir.join("style.mdc"), VALID_CURSOR_RULE).unwrap();

    // AGENTS.md (codex + opencode + pi)
    fs::write(root.join("AGENTS.md"), VALID_MD).unwrap();

    // GEMINI.md
    fs::write(root.join("GEMINI.md"), VALID_MD).unwrap();

    // SYSTEM.md (pi)
    fs::write(root.join("SYSTEM.md"), VALID_MD).unwrap();

    // opencode.json
    fs::write(root.join("opencode.json"), VALID_OPENCODE_JSON).unwrap();

    let validators = validators();
    let config = RunConfig::default();
    let result = run(&[PathBuf::from(root)], &validators, &config);

    assert!(
        result.diagnostics.is_empty(),
        "expected zero diagnostics for valid files, got: {:#?}",
        result.diagnostics
    );
    assert!(
        result.files_checked > 0,
        "should have checked at least one file"
    );
}

#[test]
fn empty_agents_md_produces_errors_from_multiple_validators() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    fs::write(root.join("AGENTS.md"), "").unwrap();

    let validators = validators();
    let config = RunConfig::default();
    let result = run(&[PathBuf::from(root)], &validators, &config);

    // codex, opencode, and pi all claim AGENTS.md and reject empty content.
    let rules: Vec<&str> = result.diagnostics.iter().map(|d| d.rule).collect();

    assert!(
        rules.iter().any(|r| r.starts_with("codex/")),
        "expected codex diagnostic, got rules: {rules:?}"
    );
    assert!(
        rules.iter().any(|r| r.starts_with("opencode/")),
        "expected opencode diagnostic, got rules: {rules:?}"
    );
    assert!(
        rules.iter().any(|r| r.starts_with("pi/")),
        "expected pi diagnostic, got rules: {rules:?}"
    );
}

#[test]
fn binary_file_in_matched_path_is_skipped() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    let agent_dir = root.join(".claude/agents");
    fs::create_dir_all(&agent_dir).unwrap();
    // Write non-UTF-8 bytes — the runner should skip this file.
    fs::write(agent_dir.join("binary.md"), [0xFF, 0xFE, 0x00, 0x01, 0x80]).unwrap();

    let validators = validators();
    let config = RunConfig::default();
    let result = run(&[PathBuf::from(root)], &validators, &config);

    let has_validator_panic = result
        .diagnostics
        .iter()
        .any(|d| d.message.contains("panic"));
    assert!(!has_validator_panic, "binary file caused a panic");
}

#[test]
fn unrecognised_file_is_ignored() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    fs::write(root.join("random.txt"), "nothing to see here").unwrap();
    fs::write(root.join("notes.log"), "some log output").unwrap();

    let validators = validators();
    let config = RunConfig::default();
    let result = run(&[PathBuf::from(root)], &validators, &config);

    assert!(
        result.diagnostics.is_empty(),
        "unrecognised files should produce no diagnostics, got: {:#?}",
        result.diagnostics
    );
    assert_eq!(
        result.files_checked, 0,
        "no matched files should be checked"
    );
}

// ---------------------------------------------------------------------------
// Full fixture corpus
// ---------------------------------------------------------------------------

/// The complete, valid harness tree under `tests/fixtures/full`.
const FULL_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/full");

/// Copies the fixture tree so a test can mutate one file without touching the
/// checked-in corpus. The hook's executable bit is restored on the copy
/// because some checkouts lose file modes.
fn fixture_copy() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("fixture");
    copy_tree(Path::new(FULL_FIXTURE), &root);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let hook = root.join(".claude/hooks/guard.sh");
        let mut perms = fs::metadata(&hook).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&hook, perms).unwrap();
    }

    (dir, root)
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn lint(root: &Path) -> Vec<agentlint_core::Diagnostic> {
    run(&[root.to_path_buf()], &validators(), &RunConfig::default()).diagnostics
}

#[test]
fn full_fixture_tree_is_clean() {
    let (_dir, root) = fixture_copy();
    let diags = lint(&root);
    assert!(
        diags.is_empty(),
        "full fixture should be clean, got: {diags:#?}"
    );
}

#[test]
fn full_fixture_handoff_break_is_reported() {
    let (_dir, root) = fixture_copy();
    fs::write(
        root.join(".ctx/HANDOFF.demo.demo.yaml"),
        "\
project: demo
id: demo
updated: 2026-04-30
log:
  - date: 2026-04-30
    summary: broke the commit ref
    commits:
      - 7516e53
",
    )
    .unwrap();

    let diags = lint(&root);
    assert!(
        diags.iter().any(|d| d.rule == "handoff/schema/commit-refs"),
        "expected handoff commit-refs error, got: {diags:#?}"
    );
}

#[test]
fn full_fixture_settings_break_is_reported() {
    let (_dir, root) = fixture_copy();
    fs::write(root.join(".claude/settings.json"), r#"{"theme": "dark"}"#).unwrap();

    let diags = lint(&root);
    assert!(
        diags
            .iter()
            .any(|d| d.rule == "claude/settings/unknown-key"),
        "expected settings unknown-key error, got: {diags:#?}"
    );
}

#[test]
fn full_fixture_agent_break_is_reported() {
    let (_dir, root) = fixture_copy();
    fs::write(
        root.join(".claude/agents/reviewer.md"),
        "---\nname: reviewer\n---\n\n# Reviewer\n\nShort.\n",
    )
    .unwrap();

    let diags = lint(&root);
    assert!(
        diags
            .iter()
            .any(|d| d.rule == "claude/agents/missing-description"),
        "expected agent missing-description error, got: {diags:#?}"
    );
}

#[test]
fn full_fixture_skill_break_is_reported() {
    let (_dir, root) = fixture_copy();
    fs::write(
        root.join(".claude/skills/security-audit/SKILL.md"),
        "---\nname: other-name\ndescription: still a valid description here\n---\n\n# Security Audit\n\nEnough body content to avoid the min-content warning.\n",
    )
    .unwrap();

    let diags = lint(&root);
    assert!(
        diags.iter().any(|d| d.rule == "claude/skills/invalid-name"),
        "expected skill invalid-name error, got: {diags:#?}"
    );
}

#[test]
fn full_fixture_docs_break_is_reported() {
    let (_dir, root) = fixture_copy();
    fs::write(
        root.join("docs/roadmap.demo.md"),
        "---\ndoctype: roadmap\nproject: demo\nstatus: active\ncreated: 2026-01-01\nupdated: 2026-04-30\n---\n\n# Demo Roadmap\n",
    )
    .unwrap();

    let diags = lint(&root);
    assert!(
        diags
            .iter()
            .any(|d| d.rule == "docs/frontmatter/missing-title"),
        "expected docs missing-title error, got: {diags:#?}"
    );
}
