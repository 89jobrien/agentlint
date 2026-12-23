//! Structural checks mirroring `hj`'s serde models for `Handoff`,
//! `HandoffItem`, `LogEntry`, and `ExtraEntry`.

use super::{document, issue};
use crate::Diagnostic;
use crate::behavioral::FieldPair;
use serde_yaml::{Mapping, Value};
use std::path::Path;

/// Validates field types for the top-level document and its `items` / `log`.
///
/// Unknown keys are deliberately allowed: `hj` keeps them through
/// `#[serde(flatten)]`, so repositories may add their own metadata.
pub fn validate(path: &Path, src: &str, _fields: &[FieldPair]) -> Vec<Diagnostic> {
    let Some(doc) = document(path, src) else {
        return vec![];
    };
    let Some(root) = doc.as_mapping() else {
        return vec![issue(path, "document must be a YAML mapping")];
    };

    let mut problems = Vec::new();

    for key in ["project", "id", "updated"] {
        optional_string(root, key, key, &mut problems);
    }

    if let Some(items) = root.get("items") {
        match items.as_sequence() {
            Some(items) => {
                for (index, item) in items.iter().enumerate() {
                    let ctx = format!("items[{index}]");
                    match item.as_mapping() {
                        Some(item) => item_fields(item, &ctx, &mut problems),
                        None => problems.push(format!("{ctx} must be a mapping")),
                    }
                }
            }
            None => problems.push("items must be a sequence".to_string()),
        }
    }

    if let Some(log) = root.get("log") {
        match log.as_sequence() {
            Some(entries) => {
                for (index, entry) in entries.iter().enumerate() {
                    let ctx = format!("log[{index}]");
                    match entry.as_mapping() {
                        Some(entry) => log_entry_fields(entry, &ctx, &mut problems),
                        None => problems.push(format!("{ctx} must be a mapping")),
                    }
                }
            }
            None => problems.push("log must be a sequence".to_string()),
        }
    }

    problems.into_iter().map(|p| issue(path, p)).collect()
}

fn item_fields(item: &Mapping, ctx: &str, problems: &mut Vec<String>) {
    // `id` is the only field without a serde default: when it is missing or
    // not a string, `hj` cannot read the document at all.
    match item.get("id") {
        Some(Value::String(_)) | None => {}
        Some(_) => problems.push(format!("{ctx}.id must be a string")),
    }

    // `title` is a `String` with a default, so null is still a type error.
    if let Some(title) = item.get("title")
        && !matches!(title, Value::String(_))
    {
        problems.push(format!("{ctx}.title must be a string"));
    }

    for key in [
        "doob_uuid",
        "name",
        "priority",
        "status",
        "description",
        "completed",
    ] {
        optional_string(item, key, &format!("{ctx}.{key}"), problems);
    }

    if let Some(files) = item.get("files") {
        match files.as_sequence() {
            Some(files) => {
                for (index, file) in files.iter().enumerate() {
                    if !matches!(file, Value::String(_)) {
                        problems.push(format!("{ctx}.files[{index}] must be a string"));
                    }
                }
            }
            None => problems.push(format!("{ctx}.files must be a sequence")),
        }
    }

    if let Some(issue_value) = item.get("issue")
        && !matches!(issue_value, Value::Null)
        && issue_value.as_u64().is_none()
    {
        problems.push(format!("{ctx}.issue must be a non-negative integer"));
    }

    if let Some(extra) = item.get("extra") {
        extra_entries(extra, ctx, problems);
    }
}

fn extra_entries(extra: &Value, ctx: &str, problems: &mut Vec<String>) {
    match extra.as_sequence() {
        Some(entries) => {
            for (index, entry) in entries.iter().enumerate() {
                let entry_ctx = format!("{ctx}.extra[{index}]");
                match entry.as_mapping() {
                    Some(entry) => {
                        for key in ["date", "type", "field", "value", "reviewed", "note"] {
                            optional_string(entry, key, &format!("{entry_ctx}.{key}"), problems);
                        }
                    }
                    None => problems.push(format!("{entry_ctx} must be a mapping")),
                }
            }
        }
        None => problems.push(format!("{ctx}.extra must be a sequence")),
    }
}

fn log_entry_fields(entry: &Mapping, ctx: &str, problems: &mut Vec<String>) {
    optional_string(entry, "date", &format!("{ctx}.date"), problems);

    if let Some(summary) = entry.get("summary")
        && !matches!(summary, Value::String(_))
    {
        problems.push(format!("{ctx}.summary must be a string"));
    }

    if let Some(commits) = entry.get("commits")
        && commits.as_sequence().is_none()
    {
        problems.push(format!("{ctx}.commits must be a sequence"));
    }
}

/// Checks a `Option<String>` field: absent and null are fine, anything else
/// must be a string.
fn optional_string(mapping: &Mapping, key: &str, ctx: &str, problems: &mut Vec<String>) {
    if let Some(value) = mapping.get(key)
        && value.as_str().is_none()
        && !value.is_null()
    {
        problems.push(format!("{ctx} must be a string"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(src: &str) -> Vec<String> {
        validate(Path::new(".ctx/HANDOFF.demo.demo.yaml"), src, &[])
            .into_iter()
            .map(|d| d.message)
            .collect()
    }

    #[test]
    fn valid_document_is_clean() {
        let src = "\
project: demo
id: demo
updated: 2026-04-30
items:
  - id: demo-1
    title: Wire the render pass
    status: open
    files:
      - src/render.rs
log:
  - date: 2026-04-30
    summary: did it
    commits:
      - sha: abc1234
        branch: main
";
        assert_eq!(messages(src), Vec::<String>::new());
    }

    #[test]
    fn non_mapping_document_errors() {
        assert!(messages("- just\n- a list\n")[0].contains("mapping"));
    }

    #[test]
    fn item_issue_must_be_an_integer() {
        let src = "project: demo\nitems:\n  - id: demo-1\n    issue: '#12'\n";
        assert!(messages(src).iter().any(|m| m.contains("issue")));
    }

    #[test]
    fn flattened_extra_fields_are_allowed() {
        let src = "project: demo\nworkspace: demo\nitems:\n  - id: demo-1\n    notes: keep me\n";
        assert_eq!(messages(src), Vec::<String>::new());
    }

    #[test]
    fn state_file_is_skipped() {
        let diags = validate(
            Path::new(".ctx/HANDOFF.demo.demo.state.yaml"),
            "branch: main\nbuild: clean\n",
            &[],
        );
        assert!(diags.is_empty());
    }
}
