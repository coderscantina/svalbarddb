//! Storage targets: the mounted volumes a kit can be written to.

use std::path::PathBuf;

use sysinfo::Disks;

/// One mounted volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub name: String,
    pub mount_point: PathBuf,
    pub file_system: String,
    pub capacity_bytes: u64,
    pub free_bytes: u64,
    pub removable: bool,
}

/// Mounted volumes a user can write a kit to, removable ones first, then by mount point.
/// Read-only volumes and system volumes the user never sees are left out.
pub fn volumes() -> Result<Vec<Volume>, sysinfo::Error> {
    let disks = Disks::new_with_refreshed_list()?;
    let mut volumes: Vec<Volume> = disks
        .iter()
        .filter(|disk| !disk.is_read_only() && disk.total_space() > 0)
        .filter(|disk| is_user_visible(&disk.mount_point().to_string_lossy()))
        .map(|disk| Volume {
            name: disk.name().to_string_lossy().into_owned(),
            mount_point: disk.mount_point().to_path_buf(),
            file_system: disk.file_system().to_string_lossy().into_owned(),
            capacity_bytes: disk.total_space(),
            free_bytes: disk.available_space(),
            removable: disk.is_removable(),
        })
        .collect();
    volumes.sort_by(|a, b| {
        b.removable
            .cmp(&a.removable)
            .then_with(|| a.mount_point.cmp(&b.mount_point))
    });
    Ok(volumes)
}

/// macOS mounts its APFS helper volumes (VM, Preboot, Update) under `/System/Volumes`, next
/// to `Data`, the writable half of the read-only `/`. Linux mounts boot partitions under `/boot`.
fn is_user_visible(mount_point: &str) -> bool {
    mount_point == "/System/Volumes/Data"
        || !(mount_point.starts_with("/System/Volumes/") || mount_point.starts_with("/boot"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_system_volumes() {
        assert!(is_user_visible("/"));
        assert!(is_user_visible("/Volumes/KIT"));
        assert!(is_user_visible("/media/mike/KIT"));
        assert!(is_user_visible("D:\\"));
        assert!(is_user_visible("/System/Volumes/Data"));
        assert!(!is_user_visible("/System/Volumes/VM"));
        assert!(!is_user_visible("/boot/efi"));
    }
}
