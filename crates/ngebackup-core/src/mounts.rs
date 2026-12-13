use crate::card::detect_camera_card;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Mount {
    pub device: String,
    pub mount_point: PathBuf,
    pub fstype: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountEvent {
    Added(Mount),
    Removed(Mount),
}

pub trait DriveWatcher: Send {
    fn poll_changes(&mut self) -> Vec<MountEvent>;
    fn current_mounts(&self) -> Vec<Mount>;
}

/// Unescapes octal sequences like `\040` (space) found in `/proc/self/mountinfo`.
pub fn unescape_mount_field(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            let d1 = bytes[i + 1];
            let d2 = bytes[i + 2];
            let d3 = bytes[i + 3];
            if (b'0'..=b'7').contains(&d1)
                && (b'0'..=b'7').contains(&d2)
                && (b'0'..=b'7').contains(&d3)
            {
                let val = ((d1 - b'0') << 6) | ((d2 - b'0') << 3) | (d3 - b'0');
                out.push(val);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses `/proc/self/mountinfo` contents into a list of `Mount`.
pub fn parse_mountinfo(contents: &str) -> Vec<Mount> {
    let mut mounts = Vec::new();
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let left_fields: Vec<&str> = left.split(' ').collect();
        let right_fields: Vec<&str> = right.split(' ').collect();
        if left_fields.len() < 5 || right_fields.len() < 2 {
            continue;
        }
        let mount_point = PathBuf::from(unescape_mount_field(left_fields[4]));
        let fstype = unescape_mount_field(right_fields[0]);
        let device = unescape_mount_field(right_fields[1]);
        mounts.push(Mount {
            device,
            mount_point,
            fstype,
        });
    }
    mounts
}

pub fn is_removable_media_mount(path: &Path) -> bool {
    path.starts_with("/media") || path.starts_with("/run/media")
}

pub fn mount_label(mount_point: &Path) -> String {
    mount_point
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| mount_point.to_string_lossy().into_owned())
}

fn percent_decode_gvfs(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push(((a << 4) | b) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Converts a GVFS mount directory name (e.g. `gphoto2:host=NIKON_NIKON_DSC_Z_30_0000007004613`)
/// into a clean camera display label like `NIKON DSC Z 30`.
pub fn gvfs_camera_label(gvfs_entry_name: &str, storage_subdir: Option<&str>) -> String {
    let stripped = gvfs_entry_name
        .strip_prefix("gphoto2:")
        .or_else(|| gvfs_entry_name.strip_prefix("mtp:"))
        .unwrap_or(gvfs_entry_name);

    let host_raw = stripped
        .strip_prefix("host=")
        .unwrap_or(stripped)
        .split(',')
        .next()
        .unwrap_or(stripped);
    let decoded = percent_decode_gvfs(host_raw);

    let mut parts: Vec<&str> = decoded.split('_').filter(|s| !s.is_empty()).collect();
    if parts.len() > 1 {
        if let Some(last) = parts.last() {
            if last.len() >= 6 && last.chars().all(|c| c.is_ascii_hexdigit()) {
                parts.pop();
            }
        }
    }
    while parts.len() >= 2 && parts[0].eq_ignore_ascii_case(parts[1]) {
        parts.remove(0);
    }

    let base = if parts.is_empty() {
        gvfs_entry_name.to_string()
    } else {
        parts.join(" ")
    };

    match storage_subdir {
        Some(sub) if !sub.is_empty() && !sub.starts_with("store_") => {
            format!("{base} ({sub})")
        }
        _ => base,
    }
}

pub fn is_gvfs_device(device: &str) -> bool {
    device.starts_with("gvfs:")
}

/// Scans a GVFS directory (such as `/run/user/1000/gvfs`) for mounted PTP/MTP camera devices
/// exposing camera folder markers directly or inside a storage subdirectory.
pub fn scan_gvfs_camera_mounts(gvfs_dir: &Path) -> Vec<Mount> {
    let Ok(entries) = fs::read_dir(gvfs_dir) else {
        return Vec::new();
    };
    let mut mounts = Vec::new();

    for entry in entries.flatten() {
        let entry_path = entry.path();
        if !entry_path.is_dir() {
            continue;
        }
        let Some(fname) = entry.file_name().to_str().map(ToString::to_string) else {
            continue;
        };
        let fstype = if fname.starts_with("gphoto2:") {
            "gvfs-gphoto2"
        } else if fname.starts_with("mtp:") {
            "gvfs-mtp"
        } else {
            continue;
        };
        let device = format!("gvfs:{}", entry_path.display());

        if detect_camera_card(&entry_path).is_some() {
            mounts.push(Mount {
                device,
                mount_point: entry_path,
                fstype: fstype.to_string(),
            });
            continue;
        }

        if let Ok(children) = fs::read_dir(&entry_path) {
            for child in children.flatten() {
                let child_path = child.path();
                if child_path.is_dir() && detect_camera_card(&child_path).is_some() {
                    mounts.push(Mount {
                        device: device.clone(),
                        mount_point: child_path,
                        fstype: fstype.to_string(),
                    });
                }
            }
        }
    }

    mounts
}

#[cfg(target_os = "linux")]
pub mod linux {
    use super::*;

    pub fn resolve_fs_uuid(device: &str) -> Option<String> {
        if let Some(gvfs_path) = device.strip_prefix("gvfs:") {
            return Path::new(gvfs_path)
                .file_name()
                .map(|n| format!("gvfs:{}", n.to_string_lossy()));
        }
        let canonical_dev = fs::canonicalize(device).ok()?;
        let by_uuid = Path::new("/dev/disk/by-uuid");
        let entries = fs::read_dir(by_uuid).ok()?;
        for entry in entries.flatten() {
            let link_path = entry.path();
            if let Ok(target) = fs::canonicalize(&link_path) {
                if target == canonical_dev {
                    return entry.file_name().to_str().map(ToString::to_string);
                }
            }
        }
        None
    }

    fn default_gvfs_dir() -> Option<PathBuf> {
        if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") {
            return Some(PathBuf::from(runtime_dir).join("gvfs"));
        }
        let uid = unsafe { libc::geteuid() };
        Some(PathBuf::from(format!("/run/user/{uid}/gvfs")))
    }

    pub struct MountWatcher {
        mountinfo_path: PathBuf,
        gvfs_dir: Option<PathBuf>,
        known: HashSet<Mount>,
    }

    impl MountWatcher {
        pub fn new() -> Self {
            Self::with_paths(PathBuf::from("/proc/self/mountinfo"), default_gvfs_dir())
        }

        pub fn with_path(mountinfo_path: PathBuf) -> Self {
            Self::with_paths(mountinfo_path, None)
        }

        pub fn with_paths(mountinfo_path: PathBuf, gvfs_dir: Option<PathBuf>) -> Self {
            Self {
                mountinfo_path,
                gvfs_dir,
                known: HashSet::new(),
            }
        }

        fn read_filtered(&self) -> HashSet<Mount> {
            let mut result: HashSet<Mount> = match fs::read_to_string(&self.mountinfo_path) {
                Ok(content) => parse_mountinfo(&content)
                    .into_iter()
                    .filter(|m| is_removable_media_mount(&m.mount_point))
                    .collect(),
                Err(_) => HashSet::new(),
            };

            if let Some(dir) = &self.gvfs_dir {
                result.extend(scan_gvfs_camera_mounts(dir));
            }
            result
        }
    }

    impl Default for MountWatcher {
        fn default() -> Self {
            Self::new()
        }
    }

    impl DriveWatcher for MountWatcher {
        fn poll_changes(&mut self) -> Vec<MountEvent> {
            let current = self.read_filtered();
            let mut events = Vec::new();

            for m in current.difference(&self.known) {
                events.push(MountEvent::Added(m.clone()));
            }
            for m in self.known.difference(&current) {
                events.push(MountEvent::Removed(m.clone()));
            }
            self.known = current;
            events
        }

        fn current_mounts(&self) -> Vec<Mount> {
            self.known.iter().cloned().collect()
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub mod fallback {
    use super::*;

    pub fn resolve_fs_uuid(_device: &str) -> Option<String> {
        None
    }

    #[derive(Default)]
    pub struct MountWatcher;

    impl MountWatcher {
        pub fn new() -> Self {
            Self
        }
    }

    impl DriveWatcher for MountWatcher {
        fn poll_changes(&mut self) -> Vec<MountEvent> {
            Vec::new()
        }

        fn current_mounts(&self) -> Vec<Mount> {
            Vec::new()
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::{resolve_fs_uuid, MountWatcher};

#[cfg(not(target_os = "linux"))]
pub use fallback::{resolve_fs_uuid, MountWatcher};
