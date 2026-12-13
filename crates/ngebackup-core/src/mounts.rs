use std::collections::HashSet;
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

#[cfg(target_os = "linux")]
pub mod linux {
    use super::*;
    use std::fs;

    pub fn resolve_fs_uuid(device: &str) -> Option<String> {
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

    pub struct MountWatcher {
        mountinfo_path: PathBuf,
        known: HashSet<Mount>,
    }

    impl MountWatcher {
        pub fn new() -> Self {
            Self::with_path(PathBuf::from("/proc/self/mountinfo"))
        }

        pub fn with_path(mountinfo_path: PathBuf) -> Self {
            Self {
                mountinfo_path,
                known: HashSet::new(),
            }
        }

        fn read_filtered(&self) -> HashSet<Mount> {
            let Ok(content) = fs::read_to_string(&self.mountinfo_path) else {
                return HashSet::new();
            };
            parse_mountinfo(&content)
                .into_iter()
                .filter(|m| is_removable_media_mount(&m.mount_point))
                .collect()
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
