# agentlint

Linter for AI coding agent harness files. Validates agents, skills, commands, hooks, settings,
MCP config, and docs frontmatter across the major coding agent platforms.

```text
$ agentlint
.claude/agents/debugger.md:1:1: error: missing required field 'name'
.claude/commands/deploy.md:3:1: error: missing required field 'description'
.claude/settings.json:1:1: error: unknown top-level key 'theme'
.mcp.json:1:1: error: mcpServers.my-server: server entry must have 'command' or 'url' transport

  Files checked : 14
    agents        : 3
    claude-md     : 1
    commands      : 2
    docs          : 4
    mcp           : 1
    settings      : 1
    skills        : 2
  Validators    : 55
  Errors        : 4
  Warnings      : 0
```

## Supported platforms

| Platform    | Files validated                                                                                                                                       |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code | `.claude/agents/**/*.md`, `.claude/skills/**/*.md`, `.claude/commands/**/*.md`, `.claude/hooks/**`, `.claude/settings.json`, `.mcp.json`, `CLAUDE.md` |
| Cursor      | `.cursor/rules/**/*.mdc`, `.cursor/rules/**/*.md`, `.cursorrules`                                                                                     |
| Codex       | `AGENTS.md`                                                                                                                                           |
| OpenCode    | `AGENTS.md`, `opencode.json`                                                                                                                          |
| Gemini      | `GEMINI.md`                                                                                                                                           |
| Pi          | `AGENTS.md`, `SYSTEM.md`                                                                                                                              |
| Looprs      | `.looprs/commands/*.yaml`, `.looprs/hooks/*.yaml`, `.looprs/skills/*.yaml`                                                                            |
| Handoff     | `.ctx/HANDOFF.*.yaml` (hj schema; `.state.yaml` / `.state.json` skipped)                                                                              |
| Docs        | `docs/**/*.md` (frontmatter schema)                                                                                                                   |

## Install

```text
cargo install agentlint
```

## Usage

```text
# Validate all agent harness files in the current directory
agentlint

# Validate specific files or directories
agentlint .claude/agents/ AGENTS.md

# JSON output for CI tooling
agentlint --format json

# Audit mode — report issues but always exit 0
agentlint --exit-zero

# Suppress the summary stats table
agentlint --quiet
```

### Exit codes

| Code | Meaning                                  |
| ---- | ---------------------------------------- |
| `0`  | All files valid                          |
| `1`  | One or more validation errors            |
| `2`  | Internal error (I/O, permission failure) |

## What is validated

### Claude Code

**Agents, skills, commands** (`.claude/agents/`, `.claude/skills/`, `.claude/commands/`):

- `name` field present and non-empty
- `description` field present and non-empty
- Frontmatter fence is well-formed (`---` … `---`)
- Duplicate `name:` values across all agent files (cross-file check)

**Hooks** (`.claude/hooks/`):

- First line is a shebang (`#!`)
- File has execute permission

**Settings** (`.claude/settings.json`, `.claude/settings.local.json`):

- Valid JSON
- No unknown top-level keys
- `permissions.allow` / `permissions.deny` are arrays of strings if present
- `hooks` entries have a `command` string field if present

**MCP config** (`.mcp.json`):

- Valid JSON with a top-level `mcpServers` object
- Each server entry has `command` (stdio) or `url` (HTTP/SSE) transport
- `command` is non-empty and not a relative path (relative paths break when Claude Code is
  launched from a different directory)
- `env` values are not hardcoded secrets — must use `$ENV_VAR` or `op://` references
- `op://` URIs in `env` are flagged: they do not resolve in Claude's shell context
- Duplicate server names (last entry silently wins)
- Unconstrained HTTP fetch servers flagged as a security warning
- No unknown fields inside server entries

**CLAUDE.md** (`CLAUDE.md`, `**/CLAUDE.md`):

- File has at least one markdown heading
- File does not exceed 500 lines

### Cursor

**Rules** (`.cursor/rules/`, `.cursorrules`):

- Frontmatter is well-formed if present (unclosed fence is an error)
- `description` is a non-empty string if present
- `globs` is a string or list of strings if present
- `alwaysApply` is a boolean if present

### Codex, OpenCode, Gemini, Pi

- File is non-empty and not whitespace-only
- `opencode.json` is valid JSON

### Looprs

**Commands, hooks, skills** (`.looprs/commands/`, `.looprs/hooks/`, `.looprs/skills/`):

- Valid YAML
- `name` field present and non-empty
- `description` field present and non-empty
- Hooks: `trigger` must be a known event (e.g. `SessionStart`, `PreToolUse`,
  `PostToolUse`)

### Handoff (`.ctx/HANDOFF.*.yaml`)

Handoff documents are owned by `hj`, the Rust handoff CLI; its serde models are the canonical
schema. Unknown top-level and per-entry fields are allowed (hj preserves them).

- Valid YAML mapping
- `project`, `id`, and `updated` present and non-empty
- `updated`, item `completed`, and log `date` values are real dates (`YYYY-MM-DD`, plus
  legacy `YYYYMMDD.HHMMSS` / `YYYYMMDD:HHMMSS` log dates)
- Item ids are non-empty and unique; numeric id suffixes have no gaps
- No `done`, `closed`, or `parked` items in the committed file
- Log entries have a summary
- Commits are quoted SHA strings or `{sha, branch}` objects (unquoted hex is rejected)
- `.state.yaml` / `.state.json` files are skipped

### Docs (`docs/**/*.md`)

Files without a frontmatter fence are skipped. Files with frontmatter are validated against
the project doc schema:

**Required fields:** `title`, `doctype`, `project`, `status`, `created`, `updated`

**Enum values:**

- `status`: `draft`, `active`, `archived`, `superseded`
- `doctype`: `idea`, `spec`, `plan`, `adr`, `roadmap`, `guide`, `reference`, `runbook`,
  `architecture`, `capability-matrix`, `testing`, `development`, `readme`

**Date fields:** `created` and `updated` must be `YYYY-MM-DD`

**`meta` field** — optional; if present, must be a YAML mapping. Two syntaxes accepted:

```yaml
# Inline JSON (single line)
meta: { "spec": "docs/specs/2026-05-15-agentlint.spec.md", "author": "Joe" }

# Indented YAML keys (multiline)
meta:
  spec: docs/specs/2026-05-15-agentlint.spec.md
  author: Joe
```

Plan docs must include a `meta.spec` key linking to the upstream spec.

**Filename conventions** — two layouts are recognised:

- Repo doc: `docs/{doctype}.{project}.md` — `title`, `doctype`, and `project` must match
  the filename components
- Research doc: `docs/{ideas|specs|plans}/{ref}-{topic}.{doctype}.md` — doctype inferred
  from directory if no explicit suffix; plan docs must include a `meta` block with `spec`

## CI integration

Add to `.github/workflows/`:

```yaml
- name: agentlint
  run: agentlint
```

Or with cargo:

```yaml
- uses: actions/checkout@v4
- uses: dtolnay/rust-toolchain@stable
- run: cargo install agentlint
- run: agentlint
```

## Architecture

Cargo workspace with a thin binary entry point and one library crate per platform:

```text
agentlint/
  src/main.rs                # CLI wrapper — arg parsing, calls core runner
  crates/
    agentlint-core/          # Diagnostic type, Validator trait, discovery, formatters,
                             #   runner, declarative plugin engine
    agentlint-frontmatter/   # Shared YAML frontmatter parser (nom-based)
    agentlint-claude/        # Claude Code validators
    agentlint-cursor/        # Cursor validators
    agentlint-codex/         # Codex validators
    agentlint-opencode/      # OpenCode validators
    agentlint-gemini/        # Gemini validators
    agentlint-pi/            # Pi validators
    agentlint-looprs/        # Looprs validators (commands, hooks, skills)
    agentlint-docs/          # Docs frontmatter schema validation, --infer-schema,
                             #   --emit-schema, SchemaRegistry
    agentlint-plugins/       # Embedded declarative TOML plugin definitions
      plugins/               # TOML plugin files (compiled into the binary)
```

## Development

```bash
# First-time setup (configures git hooks, installs cargo tools)
./scripts/dev-setup.sh

cargo check --workspace
cargo nextest run --workspace
cargo clippy --workspace -- -D warnings
```

### Testing strategy

Tests follow six dimensions, applied progressively:

| Dimension   | Status  | Coverage                                                               |
| ----------- | ------- | ---------------------------------------------------------------------- |
| Unit        | Done    | 353 tests across all crates                                            |
| Property    | Partial | `agentlint-frontmatter` kebab-case only                                |
| Fuzz        | Planned | Frontmatter parser, declarative parse                                  |
| Conformance | Planned | `Validator` trait contract suite                                       |
| Integration | Done    | End-to-end `run()` over a full harness corpus in `tests/fixtures/full` |
| Regression  | Ongoing | Bug-fix commits include regression tests                               |

**Property tests** use `proptest`. Run with `cargo nextest run --workspace`.
Committed `proptest-regressions/` dirs contain found counterexamples -- never
delete them.

**Fuzz targets** (when added) live in `fuzz/fuzz_targets/` and run with
`cargo fuzz run <target> -- -max_total_time=60`.

**Conformance tests** verify every `Validator` impl against a shared contract
suite in `agentlint-core`'s `testing` module.

See [`docs/plans/2026-05-15-agentlint.md`](docs/plans/2026-05-15-agentlint.md) for the
full design document and [`docs/roadmap.agentlint.md`](docs/roadmap.agentlint.md) for
shipped milestones and planned work.

## License

MIT OR Apache-2.0
