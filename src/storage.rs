//! Fast background disk usage scanner for the Storage Explorer sunburst view.

use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::core::PCWSTR;

use crate::ports::format_bytes;

#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(
        lp_directory_name: PCWSTR,
        lp_free_bytes_available_to_caller: *mut u64,
        lp_total_number_of_bytes: *mut u64,
        lp_total_number_of_free_bytes: *mut u64,
    ) -> i32;
}

#[derive(Debug, Clone)]
pub struct StorageChild {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub item_count: u64,
    pub is_dir: bool,
    /// Top sub-children used to draw the outer ring of the sunburst chart.
    pub sub_bytes: Vec<u64>,
}

impl StorageChild {
    pub fn size_label(&self) -> String {
        format_bytes(self.bytes)
    }
}

#[derive(Debug, Clone)]
pub struct StorageSnapshot {
    pub root: PathBuf,
    pub total_bytes: u64,
    pub item_count: u64,
    pub free_disk_bytes: u64,
    pub total_disk_bytes: u64,
    pub entries: Vec<StorageChild>,
}

impl StorageSnapshot {
    pub fn free_label(&self) -> String {
        format_bytes(self.free_disk_bytes)
    }
}

pub fn default_root() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"))
}

pub fn disk_space(path: &Path) -> (u64, u64) {
    let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(Some(0)).collect();
    let mut free_avail = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            &mut free_avail,
            &mut total,
            &mut total_free,
        )
    };
    if ok != 0 {
        (free_avail, total)
    } else {
        (0, 0)
    }
}

/// Scans direct children of `root` and aggregates their recursive sizes (with a per-directory
/// cap so massive system folders return swiftly and smoothly).
pub fn scan_directory(root: &Path) -> StorageSnapshot {
    let (free_disk_bytes, total_disk_bytes) = disk_space(root);
    let mut entries = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_items = 0u64;

    let Ok(read_dir) = fs::read_dir(root) else {
        return StorageSnapshot {
            root: root.to_path_buf(),
            total_bytes: 0,
            item_count: 0,
            free_disk_bytes,
            total_disk_bytes,
            entries,
        };
    };

    for item in read_dir.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if meta.is_file() {
            let b = meta.len();
            total_bytes += b;
            total_items += 1;
            entries.push(StorageChild {
                name,
                path,
                bytes: b,
                item_count: 1,
                is_dir: false,
                sub_bytes: Vec::new(),
            });
        } else if meta.is_dir() {
            let (bytes, count, sub_bytes) = scan_subtree(&path, 80_000);
            total_bytes += bytes;
            total_items += count;
            entries.push(StorageChild {
                name,
                path,
                bytes,
                item_count: count,
                is_dir: true,
                sub_bytes,
            });
        }
    }

    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes));

    StorageSnapshot {
        root: root.to_path_buf(),
        total_bytes,
        item_count: total_items,
        free_disk_bytes,
        total_disk_bytes,
        entries,
    }
}

fn scan_subtree(dir: &Path, max_entries: usize) -> (u64, u64, Vec<u64>) {
    let mut total_bytes = 0u64;
    let mut total_count = 0u64;
    let mut top_level_sizes = Vec::new();

    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0, Vec::new());
    };

    let mut visited = 0usize;
    for entry in rd.flatten() {
        if visited >= max_entries {
            break;
        }
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_file() {
            visited += 1;
            if let Ok(m) = entry.metadata() {
                let b = m.len();
                total_bytes += b;
                total_count += 1;
                if b > 0 {
                    top_level_sizes.push(b);
                }
            }
        } else if ft.is_dir() {
            let mut sub_bytes = 0u64;
            let mut sub_count = 0u64;
            let mut stack = vec![path];
            while let Some(cur) = stack.pop() {
                if visited >= max_entries {
                    break;
                }
                let Ok(sub_rd) = fs::read_dir(&cur) else {
                    continue;
                };
                for sub_e in sub_rd.flatten() {
                    if visited >= max_entries {
                        break;
                    }
                    let Ok(sft) = sub_e.file_type() else {
                        continue;
                    };
                    if sft.is_symlink() {
                        continue;
                    }
                    visited += 1;
                    if sft.is_file() {
                        if let Ok(m) = sub_e.metadata() {
                            sub_bytes += m.len();
                            sub_count += 1;
                        }
                    } else if sft.is_dir() {
                        stack.push(sub_e.path());
                    }
                }
            }
            total_bytes += sub_bytes;
            total_count += sub_count;
            if sub_bytes > 0 {
                top_level_sizes.push(sub_bytes);
            }
        }
    }

    top_level_sizes.sort_by(|a, b| b.cmp(a));
    top_level_sizes.truncate(5);
    (total_bytes, total_count, top_level_sizes)
}
