//! Log-level checks: date shapes, commit references, and entry summaries.

use super::{document, issue};
use crate::Diagnostic;
use crate::behavioral::FieldPair;
use serde_yaml::Value;
use std::path::Path;

/// Validates `updated`, item `completed`, and log `date` values.
///
/// `hj` currently writes `YYYY-MM-DD` from `today()`, while older shell-era
/// files carry compact `YYYYMMDD.HHMMSS` / `YYYYMMDD:HHMMSS` timestamps.
pub fn validate_dates(path: &Path, src: &str, _fields: &[FieldPair]) -> Vec<Diagnostic> {
    let Some(doc) = document(path, src) else {
        return vec![];
    };
    let Some(root) = doc.as_mapping() else {
        return vec![];
    };

    let mut problems = Vec::new();

    if let Some(updated) = root.get("updated").and_then(Value::as_str)
        && !valid_ymd(updated)
    {
        problems.push(format!(
            "updated: '{updated}' is not a valid YYYY-MM-DD date"
        ));
    }

    if let Some(items) = root.get("items").and_then(Value::as_sequence) {
        for (index, item) in items.iter().enumerate() {
            if let Some(completed) = item.get("completed").and_then(Value::as_str)
                && !valid_ymd(completed)
            {
                problems.push(format!(
                    "items[{index}].completed: '{completed}' is not a valid YYYY-MM-DD date"
                ));
            }
        }
    }

    if let Some(entries) = root.get("log").and_then(Value::as_sequence) {
        for (index, entry) in entries.iter().enumerate() {
            if let Some(date) = entry.get("date").and_then(Value::as_str)
                && !valid_log_date(date)
            {
                problems.push(format!(
                    "log[{index}].date: '{date}' is not YYYY-MM-DD, YYYYMMDD.HHMMSS, or YYYYMMDD:HHMMSS"
                ));
            }
        }
    }

    problems.into_iter().map(|p| issue(path, p)).collect()
}

/// Validates each `log[].commits[]` entry against `hj`'s `CommitRef`:
/// either a SHA string or a `{sha, branch}` mapping.
pub fn validate_commit_refs(path: &Path, src: &str, _fields: &[FieldPair]) -> Vec<Diagnostic> {
    let Some(doc) = document(path, src) else {
        return vec![];
    };
    let Some(entries) = doc
        .as_mapping()
        .and_then(|root| root.get("log"))
        .and_then(Value::as_sequence)
    else {
        return vec![];
    };

    let mut problems = Vec::new();
    for (entry_index, entry) in entries.iter().enumerate() {
        let Some(commits) = entry.get("commits").and_then(Value::as_sequence) else {
            continue;
        };
        for (commit_index, commit) in commits.iter().enumerate() {
            let ctx = format!("log[{entry_index}].commits[{commit_index}]");
            match commit {
                Value::String(_) => {}
                Value::Mapping(map) => {
                    match map.get("sha") {
                        Some(Value::String(_)) => {}
                        Some(Value::Number(_)) => problems.push(format!(
                            "{ctx}.sha must be quoted: YAML reads unquoted hex as a number and the original digits are unrecoverable"
                        )),
                        Some(_) => problems.push(format!("{ctx}.sha must be a string")),
                        None => problems.push(format!("{ctx}: object form is missing 'sha'")),
                    }
                    if let Some(branch) = map.get("branch")
                        && !matches!(branch, Value::String(_))
                    {
                        problems.push(format!("{ctx}.branch must be a string"));
                    }
                }
                Value::Number(_) => problems.push(format!(
                    "{ctx} must be quoted: YAML reads unquoted hex as a number and the original digits are unrecoverable"
                )),
                _ => problems.push(format!(
                    "{ctx}: expected a SHA string or {{sha, branch}} object"
                )),
            }
        }
    }

    problems.into_iter().map(|p| issue(path, p)).collect()
}

/// Reports log entries without a summary (`hj` renders them blank).
pub fn validate_log_entries(path: &Path, src: &str, _fields: &[FieldPair]) -> Vec<Diagnostic> {
    let Some(doc) = document(path, src) else {
        return vec![];
    };
    let Some(entries) = doc
        .as_mapping()
        .and_then(|root| root.get("log"))
        .and_then(Value::as_sequence)
    else {
        return vec![];
    };

    let mut problems = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let Some(entry) = entry.as_mapping() else {
            continue;
        };
        match entry.get("summary") {
            None => problems.push(format!("log[{index}]: missing summary")),
            Some(Value::String(summary)) if summary.trim().is_empty() => {
                problems.push(format!("log[{index}]: summary is empty"));
            }
            Some(_) => {}
        }
    }

    problems.into_iter().map(|p| issue(path, p)).collect()
}

fn valid_ymd(value: &str) -> bool {
    parse_ymd(value).is_some_and(|(year, month, day)| valid_calendar_date(year, month, day))
}

fn valid_log_date(value: &str) -> bool {
    if valid_ymd(value) {
        return true;
    }
    if !value.is_ascii() || value.len() != 15 {
        return false;
    }
    let bytes = value.as_bytes();
    if bytes[8] != b'.' && bytes[8] != b':' {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        value[0..4].parse::<i32>(),
        value[4..6].parse::<u32>(),
        value[6..8].parse::<u32>(),
    ) else {
        return false;
    };
    let (Ok(hour), Ok(minute), Ok(second)) = (
        value[9..11].parse::<u32>(),
        value[11..13].parse::<u32>(),
        value[13..15].parse::<u32>(),
    ) else {
        return false;
    };
    hour < 24 && minute < 60 && second < 60 && valid_calendar_date(year, month, day)
}

fn parse_ymd(value: &str) -> Option<(i32, u32, u32)> {
    if !value.is_ascii() || value.len() != 10 {
        return None;
    }
    let mut parts = value.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((year, month, day))
}

fn valid_calendar_date(year: i32, month: u32, day: u32) -> bool {
    (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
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
    fn hj_and_legacy_dates_are_valid() {
        let src = "\
updated: 2026-04-30
log:
  - date: 2026-04-30
  - date: \"20260430.131508\"
  - date: \"20260430:131508\"
";
        assert!(messages(validate_dates, src).is_empty());
    }

    #[test]
    fn impossible_date_is_reported() {
        let src = "updated: 2026-02-30\nlog:\n  - date: \"20261301.000000\"\n";
        let found = messages(validate_dates, src);
        assert_eq!(found.len(), 2, "{found:?}");
    }

    #[test]
    fn bare_sha_and_object_commit_are_clean() {
        let src =
            "log:\n  - commits:\n      - abc1234\n      - sha: def5678\n        branch: main\n";
        assert!(messages(validate_commit_refs, src).is_empty());
    }

    #[test]
    fn numeric_sha_is_reported() {
        let src =
            "log:\n  - commits:\n      - 7516e53\n      - sha: 7516e53\n        branch: main\n";
        let found = messages(validate_commit_refs, src);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|m| m.contains("quoted")), "{found:?}");
    }

    #[test]
    fn object_commit_without_sha_is_reported() {
        let src = "log:\n  - commits:\n      - branch: main\n";
        let found = messages(validate_commit_refs, src);
        assert!(
            found.iter().any(|m| m.contains("missing 'sha'")),
            "{found:?}"
        );
    }

    #[test]
    fn missing_summary_is_reported() {
        let src = "log:\n  - date: 2026-04-30\n";
        let found = messages(validate_log_entries, src);
        assert!(
            found.iter().any(|m| m.contains("missing summary")),
            "{found:?}"
        );
    }
}
