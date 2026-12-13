use crate::{CoreError, Result};
use chrono::NaiveDate;
use std::path::{Path, PathBuf};

/// Replaces `/\:*?"<>|` and control characters with `-`, then trims whitespace.
pub fn sanitize_project_name(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    replaced.trim().to_string()
}

pub fn project_folder_name(date: NaiveDate, name: &str) -> Result<String> {
    let sanitized = sanitize_project_name(name);
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        return Err(CoreError::InvalidProjectName);
    }
    Ok(format!("{}_{}", date.format("%Y-%m-%d"), sanitized))
}

pub fn parse_project_folder(folder_name: &str) -> Option<(NaiveDate, String)> {
    if folder_name.len() < 12 {
        return None;
    }
    let bytes = folder_name.as_bytes();
    if bytes.get(10) != Some(&b'_') {
        return None;
    }
    let date_part = &folder_name[..10];
    let name_part = &folder_name[11..];
    if name_part.is_empty() {
        return None;
    }
    let date = NaiveDate::parse_from_str(date_part, "%Y-%m-%d").ok()?;
    Some((date, name_part.to_string()))
}

/// Returns a non-colliding path inside `dir` by appending `_1`, `_2`, ... before the extension.
pub fn unique_dest_name(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }

    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let ext = path.extension().and_then(|s| s.to_str());

    let mut counter = 1usize;
    loop {
        let next_name = match ext {
            Some(e) => format!("{stem}_{counter}.{e}"),
            None => format!("{stem}_{counter}"),
        };
        let next_path = dir.join(next_name);
        if !next_path.exists() {
            return next_path;
        }
        counter += 1;
    }
}
