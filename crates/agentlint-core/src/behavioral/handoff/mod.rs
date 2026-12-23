//! Handoff behavioral validators.
//!
//! Handoff documents (`.ctx/HANDOFF.<project>.<repo>.yaml`) are owned by
//! `hj`, the Rust handoff CLI. Its serde models are the canonical schema:
//! top-level `project`, `id`, `updated`, `items`, and `log`, with unknown
//! fields preserved through `#[serde(flatten)]`. These checks mirror that
//! schema so a document `hj` would mangle, silently drop, or refuse to read is
//! reported before it reaches the tool.

mod items;
mod log;
mod schema;

use super::BehavioralFn;
use crate::Diagnostic;
use std::collections::HashMap;
use std::path::Path;

/// Registers the handoff behavioral functions used by `check = "custom"`
/// rules in `crates/agentlint-plugins/plugins/agentlint.handoff.toml`.
pub fn register(m: &mut HashMap<&'static str, BehavioralFn>) {
    m.insert("handoff_schema", schema::validate);
    m.insert("handoff_item_ids", items::validate_ids);
    m.insert("handoff_sequential_ids", items::validate_sequential_ids);
    m.insert("handoff_terminal_items", items::validate_terminal);
    m.insert("handoff_dates", log::validate_dates);
    m.insert("handoff_commit_refs", log::validate_commit_refs);
    m.insert("handoff_log_entries", log::validate_log_entries);
}

/// Parses a handoff document.
///
/// State files hold a `HandoffState` rather than a `Handoff`, and
/// unparseable YAML is already reported by the declarative `valid-parse`
/// rule, so both return `None` here to avoid duplicate diagnostics.
fn document(path: &Path, src: &str) -> Option<serde_yaml::Value> {
    if is_state_file(path) {
        return None;
    }
    serde_yaml::from_str(src).ok()
}

fn is_state_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".state.yaml") || name.ends_with(".state.json"))
}

/// Builds a bare finding; the declarative rule supplies the classification.
fn issue(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::error(path, 1, 1, message)
}
