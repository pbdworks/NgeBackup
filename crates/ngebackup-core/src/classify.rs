use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Photo,
    Video,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedFile {
    pub src: PathBuf,
    pub kind: MediaKind,
    pub sidecar_of: Option<usize>,
    pub size: u64,
    pub mtime_secs: i64,
}

const PHOTO_EXTS: &[&str] = &[
    "jpg", "jpeg", "heic", "heif", "arw", "cr2", "cr3", "nef", "nrw", "raf", "orf", "rw2", "dng",
    "pef", "srw", "x3f", "tif", "tiff", "png",
];

const VIDEO_EXTS: &[&str] = &[
    "mp4", "mov", "mxf", "mts", "m2ts", "avi", "braw", "r3d", "crm", "insv",
];

const SIDECAR_EXTS: &[&str] = &["xml", "xmp", "srt"];

const SKIP_EXTS: &[&str] = &[
    "thm", "lrv", "lrf", "bdm", "cpi", "mpl", "bin", "ctg", "dat", "ind", "db",
];

const SKIP_CAMERA_XMLS: &[&str] = &["mediapro.xml", "status.xml", "cueup.xml", "discmeta.xml"];

pub fn is_photo_ext(ext: &str) -> bool {
    PHOTO_EXTS.contains(&ext)
}

pub fn is_video_ext(ext: &str) -> bool {
    VIDEO_EXTS.contains(&ext)
}

pub fn is_raw_ext(ext: &str) -> bool {
    matches!(
        ext,
        "arw" | "cr2" | "cr3" | "nef" | "nrw" | "raf" | "orf" | "rw2" | "dng" | "pef" | "srw" | "x3f"
    )
}

pub fn is_heic_ext(ext: &str) -> bool {
    matches!(ext, "heic" | "heif")
}

fn should_skip_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("._")
        || lower == ".ds_store"
        || lower == "thumbs.db"
        || SKIP_CAMERA_XMLS.contains(&lower.as_str())
    {
        return true;
    }
    false
}

fn should_skip_dir_name(name: &str) -> bool {
    matches!(
        name,
        ".Spotlight-V100" | ".Trashes" | ".fseventsd" | "System Volume Information"
    )
}

fn file_mtime_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Scans `root` and returns all media files and their matched sidecars.
/// Main files appear before sidecars; sidecar entries reference the index of their main file.
pub fn scan_and_classify(root: &Path) -> Result<Vec<PlannedFile>> {
    struct RawEntry {
        path: PathBuf,
        dir: PathBuf,
        stem_lower: String,
        ext_lower: String,
        size: u64,
        mtime_secs: i64,
    }

    let mut mains: Vec<(RawEntry, MediaKind)> = Vec::new();
    let mut sidecars: Vec<RawEntry> = Vec::new();

    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_dir() {
                !should_skip_dir_name(&name)
            } else {
                !should_skip_filename(&name)
            }
        });

    for entry in walker.flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path().to_path_buf();
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if should_skip_filename(fname) {
            continue;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let ext_lower = ext.to_ascii_lowercase();
        if SKIP_EXTS.contains(&ext_lower.as_str()) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let stem_lower = stem.to_ascii_lowercase();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let dir = path.parent().unwrap_or(root).to_path_buf();
        let raw = RawEntry {
            path,
            dir,
            stem_lower,
            ext_lower: ext_lower.clone(),
            size: meta.len(),
            mtime_secs: file_mtime_secs(&meta),
        };

        if PHOTO_EXTS.contains(&ext_lower.as_str()) {
            mains.push((raw, MediaKind::Photo));
        } else if VIDEO_EXTS.contains(&ext_lower.as_str()) {
            mains.push((raw, MediaKind::Video));
        } else if SIDECAR_EXTS.contains(&ext_lower.as_str()) {
            sidecars.push(raw);
        }
    }

    // Sort deterministically by source path
    mains.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    sidecars.sort_by(|a, b| a.path.cmp(&b.path));

    let mut planned = Vec::with_capacity(mains.len() + sidecars.len());
    let mut by_dir: HashMap<PathBuf, Vec<(String, usize, MediaKind)>> = HashMap::new();

    for (idx, (raw, kind)) in mains.into_iter().enumerate() {
        by_dir
            .entry(raw.dir)
            .or_default()
            .push((raw.stem_lower, idx, kind));
        planned.push(PlannedFile {
            src: raw.path,
            kind,
            sidecar_of: None,
            size: raw.size,
            mtime_secs: raw.mtime_secs,
        });
    }

    for sc in sidecars {
        let Some(candidates) = by_dir.get(&sc.dir) else {
            continue;
        };
        // Exact stem match first, then longest prefix match (e.g. Sony C0001M01.XML -> C0001.MP4)
        let mut best: Option<(usize, MediaKind, usize)> = None;
        for (main_stem, main_idx, kind) in candidates {
            if sc.stem_lower == *main_stem {
                best = Some((*main_idx, *kind, usize::MAX));
                break;
            }
            if sc.stem_lower.starts_with(main_stem.as_str()) {
                let len = main_stem.len();
                if best.is_none_or(|(_, _, best_len)| len > best_len) {
                    best = Some((*main_idx, *kind, len));
                }
            }
        }
        if let Some((main_idx, kind, _)) = best {
            let _ = sc.ext_lower;
            planned.push(PlannedFile {
                src: sc.path,
                kind,
                sidecar_of: Some(main_idx),
                size: sc.size,
                mtime_secs: sc.mtime_secs,
            });
        }
    }

    Ok(planned)
}
