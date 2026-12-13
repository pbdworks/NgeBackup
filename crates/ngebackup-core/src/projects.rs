use crate::naming::parse_project_folder;
use crate::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectEntry {
    pub folder_name: String,
    pub display_name: String,
    pub date: NaiveDate,
    pub path: PathBuf,
}

/// Lists valid `YYYY-MM-DD_<name>` project folders inside `dest_root`, sorted newest first.
pub fn list_projects(dest_root: &Path) -> Result<Vec<ProjectEntry>> {
    if !dest_root.exists() || !dest_root.is_dir() {
        return Ok(Vec::new());
    }

    let mut projects = Vec::new();
    for entry in fs::read_dir(dest_root)? {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(folder_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some((date, display_name)) = parse_project_folder(folder_name) {
            projects.push(ProjectEntry {
                folder_name: folder_name.to_string(),
                display_name,
                date,
                path,
            });
        }
    }

    projects.sort_by(|a, b| {
        b.date
            .cmp(&a.date)
            .then_with(|| a.folder_name.cmp(&b.folder_name))
    });

    Ok(projects)
}
