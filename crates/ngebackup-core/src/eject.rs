use crate::{CoreError, Result};
use std::process::Command;

#[cfg(target_os = "linux")]
fn parent_disk_device(device: &str) -> Option<String> {
    if let Ok(out) = Command::new("lsblk")
        .args(["-no", "PKNAME", device])
        .output()
    {
        if out.status.success() {
            let pk = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !pk.is_empty() {
                return Some(format!("/dev/{pk}"));
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn eject_device(device: &str) -> Result<()> {
    if let Some(gvfs_path) = device.strip_prefix("gvfs:") {
        let unmount = Command::new("gio")
            .args(["mount", "-u", gvfs_path])
            .output()?;
        if !unmount.status.success() {
            let stderr = String::from_utf8_lossy(&unmount.stderr).trim().to_string();
            return Err(CoreError::EjectFailed(stderr));
        }
        return Ok(());
    }

    let unmount = Command::new("udisksctl")
        .args(["unmount", "-b", device])
        .output()?;

    if !unmount.status.success() {
        let stderr = String::from_utf8_lossy(&unmount.stderr).trim().to_string();
        return Err(CoreError::EjectFailed(stderr));
    }

    let parent = parent_disk_device(device).unwrap_or_else(|| device.to_string());
    // Ignore power-off failure (e.g., internal SD readers don't always support power-off)
    let _ = Command::new("udisksctl")
        .args(["power-off", "-b", &parent])
        .output();

    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn eject_device(_device: &str) -> Result<()> {
    Err(CoreError::EjectFailed(
        "Eject is not yet implemented on this OS".to_string(),
    ))
}
