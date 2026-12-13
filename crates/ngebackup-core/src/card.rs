use crate::classify::{scan_and_classify, MediaKind};
use crate::mounts::{gvfs_camera_label, is_gvfs_device, mount_label};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardKind {
    Dcim,
    SonyM4Root,
    PrivateAvchd,
    Avchd,
    Panasonic,
    CanonXf,
    MpRoot,
    XdRoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardStatus {
    Detected,
    Queued,
    Running,
    Done,
    Failed,
    Ejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Card {
    pub id: Uuid,
    pub label: String,
    pub device: String,
    pub mount_point: PathBuf,
    pub fs_uuid: Option<String>,
    pub kind: CardKind,
    pub total_bytes: u64,
    pub photo_count: usize,
    pub video_count: usize,
    pub media_bytes: u64,
    pub status: CardStatus,
    #[serde(default)]
    pub scanning: bool,
}

fn find_child_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        if let Some(fname) = entry.file_name().to_str() {
            if fname.eq_ignore_ascii_case(name) {
                let path = entry.path();
                if path.is_dir() {
                    return Some(path);
                }
            }
        }
    }
    None
}

fn has_rel_dir_ci(root: &Path, components: &[&str]) -> bool {
    let mut cur = root.to_path_buf();
    for comp in components {
        match find_child_ci(&cur, comp) {
            Some(next) => cur = next,
            None => return false,
        }
    }
    true
}

/// Checks standard camera folder markers case-insensitively.
pub fn detect_camera_card(root: &Path) -> Option<CardKind> {
    if !root.is_dir() {
        return None;
    }
    let markers: &[(&[&str], CardKind)] = &[
        (&["DCIM"], CardKind::Dcim),
        (&["PRIVATE", "M4ROOT"], CardKind::SonyM4Root),
        (&["PRIVATE", "AVCHD"], CardKind::PrivateAvchd),
        (&["AVCHD"], CardKind::Avchd),
        (&["PRIVATE", "PANA_GRP"], CardKind::Panasonic),
        (&["CONTENTS", "CLIPS001"], CardKind::CanonXf),
        (&["MP_ROOT"], CardKind::MpRoot),
        (&["XDROOT"], CardKind::XdRoot),
    ];

    for (parts, kind) in markers {
        if has_rel_dir_ci(root, parts) {
            return Some(*kind);
        }
    }
    None
}

/// Counts primary photos, videos, and total media bytes on a mounted card.
pub fn scan_card_stats(mount_point: &Path) -> (usize, usize, u64) {
    match scan_and_classify(mount_point) {
        Ok(files) => {
            let mut photos = 0usize;
            let mut videos = 0usize;
            let mut bytes = 0u64;
            for f in files {
                bytes = bytes.saturating_add(f.size);
                if f.sidecar_of.is_none() {
                    match f.kind {
                        MediaKind::Photo => photos += 1,
                        MediaKind::Video => videos += 1,
                    }
                }
            }
            (photos, videos, bytes)
        }
        Err(_) => (0, 0, 0),
    }
}

/// Quickly inspects card presence and label without walking every media file.
/// Sets `scanning: true` so the caller can populate media counts asynchronously.
pub fn inspect_card_fast(
    device: String,
    mount_point: PathBuf,
    fs_uuid: Option<String>,
) -> Option<Card> {
    let kind = detect_camera_card(&mount_point)?;
    let label = if let Some(gvfs_root_str) = device.strip_prefix("gvfs:") {
        let gvfs_root = Path::new(gvfs_root_str);
        let entry_name = gvfs_root
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let storage_subdir = if mount_point != gvfs_root {
            mount_point
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
        } else {
            None
        };
        gvfs_camera_label(&entry_name, storage_subdir.as_deref())
    } else {
        mount_label(&mount_point)
    };
    let total_bytes = if is_gvfs_device(&device) {
        0
    } else {
        fs2::total_space(&mount_point).unwrap_or(0)
    };

    Some(Card {
        id: Uuid::new_v4(),
        label,
        device,
        mount_point,
        fs_uuid,
        kind,
        total_bytes,
        photo_count: 0,
        video_count: 0,
        media_bytes: 0,
        status: CardStatus::Detected,
        scanning: true,
    })
}

pub fn inspect_card(
    device: String,
    mount_point: PathBuf,
    fs_uuid: Option<String>,
) -> Option<Card> {
    let mut card = inspect_card_fast(device, mount_point, fs_uuid)?;
    let (photo_count, video_count, media_bytes) = scan_card_stats(&card.mount_point);
    card.photo_count = photo_count;
    card.video_count = video_count;
    card.media_bytes = media_bytes;
    card.scanning = false;
    Some(card)
}
