//! Item-level checks: id shape/uniqueness, numbering, and lifecycle hygiene.

use super::{document, issue};
use crate::Diagnostic;
use crate::behavioral::FieldPair;
use serde_yaml::{Mapping, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Statuses that mean an item no longer belongs in the committed handoff.
const TERMINAL_STATUSES: &[&str] = &["done", "closed", "parked"];

/// Reports missing, empty, duplicate, and log-shaped item ids.
pub fn validate_ids(path: &Path, src: &str, _fields: &[FieldPair]) -> Vec<Diagnostic> {
    let Some(doc) = document(path, src) else {
        return vec![];
    };
    let Some(items) = doc
        .as_mapping()
        .and_then(|root| root.get("items"))
        .and_then(Value::as_sequence)
    else {
        return vec![];
    };

    let mut problems = Vec::new();
    let mut positions: BTreeMap<String, Vec<usize>> = BTreeMap::new();

    for (index, item) in items.iter().enumerate() {
        let Some(item) = item.as_mapping() else {
            continue;
        };
        match item.get("id") {
            Some(Value::String(id)) if !id.trim().is_empty() => {
                positions.entry(id.to_string()).or_default().push(index);
            }
            Some(Value::String(_)) => problems.push(format!("items[{index}]: id is empty")),
            // Non-string ids are reported by the schema check.
            Some(_) => {}
            None if looks_like_log_entry(item) => {
                problems.push(format!(
                    "items[{index}]: looks like a log entry; move it to 'log'"
                ));
            }
            None => problems.push(format!("items[{index}]: missing id")),
        }
    }

    for (id, indices) in &positions {
        if indices.len() > 1 {
            problems.push(format!("duplicate id '{id}' at indices {indices:?}"));
        }
    }

    problems.into_iter().map(|p| issue(path, p)).collect()
}

/// Warns when numeric item id suffixes have gaps (`app-1`, `app-3`).
pub fn validate_sequential_ids(path: &Path, src: &str, _fields: &[FieldPair]) -> Vec<Diagnostic> {
    let Some(doc) = document(path, src) else {
        return vec![];
    };
    let Some(items) = doc
        .as_mapping()
        .and_then(|root| root.get("items"))
        .and_then(Value::as_sequence)
    else {
        return vec![];
    };

    let mut groups: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        if let Some((prefix, number)) = split_numeric_suffix(id) {
            groups.entry(prefix).or_default().push(number);
        }
    }

    let mut problems = Vec::new();
    for (prefix, mut numbers) in groups {
        numbers.sort_unstable();
        numbers.dedup();
        let Some(max) = numbers.last().copied() else {
            continue;
        };
        let missing: Vec<u32> = (1..=max)
            .filter(|n| numbers.binary_search(n).is_err())
            .collect();
        if !missing.is_empty() {
            problems.push(format!("'{prefix}-*': missing number(s) {missing:?}"));
        }
    }

    problems.into_iter().map(|p| issue(path, p)).collect()
}

/// Warns about completed or parked items left in the committed handoff.
pub fn validate_terminal(path: &Path, src: &str, _fields: &[FieldPair]) -> Vec<Diagnostic> {
    let Some(doc) = document(path, src) else {
        return vec![];
    };
    let Some(items) = doc
        .as_mapping()
        .and_then(|root| root.get("items"))
        .and_then(Value::as_sequence)
    else {
        return vec![];
    };

    let mut problems = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let Some(item) = item.as_mapping() else {
            continue;
        };
        let Some(status) = item.get("status").and_then(Value::as_str) else {
            continue;
        };
        if TERMINAL_STATUSES.contains(&status) {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("?");
            problems.push(format!(
                "items[{index}] ('{id}') has status '{status}'; remove it from the committed handoff"
            ));
        }
    }

    problems.into_iter().map(|p| issue(path, p)).collect()
}

fn looks_like_log_entry(item: &Mapping) -> bool {
    item.get("date").is_some() || (item.get("summary").is_some() && item.get("commits").is_some())
}

fn split_numeric_suffix(id: &str) -> Option<(String, u32)> {
    let (prefix, suffix) = id.rsplit_once('-')?;
    let number = suffix.parse().ok()?;
    Some((prefix.to_string(), number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behavioral::BehavioralFn;

    fn messages(validate: BehavioralFn, src: &str) -> Vec<String> {
        validate(Path::new(".ctx/HANDOFF.demo.demo.yaml"), src, &[])
            .into_iter()
            .map(|d| d.message)
            .collect()
    }

    #[test]
    fn missing_id_is_reported() {
        let found = messages(validate_ids, "items:\n  - title: no id\n");
        assert!(found.iter().any(|m| m.contains("missing id")), "{found:?}");
    }

    #[test]
    fn duplicate_ids_are_reported() {
        let src = "items:\n  - id: demo-1\n  - id: demo-1\n";
        let found = messages(validate_ids, src);
        assert!(found.iter().any(|m| m.contains("duplicate")), "{found:?}");
    }

    #[test]
    fn log_shaped_item_is_reported() {
        let src = "items:\n  - date: 2026-04-30\n    summary: did it\n";
        let found = messages(validate_ids, src);
        assert!(found.iter().any(|m| m.contains("log entry")), "{found:?}");
    }

    #[test]
    fn sequential_gap_is_reported() {
        let src = "items:\n  - id: app-1\n  - id: app-3\n";
        let found = messages(validate_sequential_ids, src);
        assert!(found.iter().any(|m| m.contains("[2]")), "{found:?}");
    }

    #[test]
    fn contiguous_ids_are_clean() {
        let src = "items:\n  - id: app-1\n  - id: app-2\n  - id: other\n";
        assert!(messages(validate_sequential_ids, src).is_empty());
    }

    #[test]
    fn terminal_status_is_reported() {
        let src = "items:\n  - id: app-1\n    status: done\n  - id: app-2\n    status: open\n";
        let found = messages(validate_terminal, src);
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("app-1"), "{found:?}");
    }
}
