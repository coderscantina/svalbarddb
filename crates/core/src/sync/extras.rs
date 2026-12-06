//! The files a sync writes from the lock rather than downloading: `LICENSES/`, `README.txt`
//! and the `svalbard` builds in `bin/`.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use svalbard_schema::{Catalog, Entry, FileStatus, Lock, Platform, Slot};

use super::write_atomic;
use crate::host;

type IoResult<T> = Result<T, (PathBuf, std::io::Error)>;

/// Writes the license notes and the README, copies `client_binary` to its platform's
/// `bin/` directory, and returns the kit platforms that still have no build there.
pub(super) fn write(
    kit: &Path,
    lock: &Lock,
    catalog: &Catalog,
    client_binary: Option<&Path>,
) -> IoResult<Vec<Platform>> {
    let entries: BTreeMap<&str, &Entry> = catalog
        .entries
        .iter()
        .map(|entry| (entry.id.as_str(), entry))
        .collect();
    let mut on_kit: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for file in &lock.files {
        if file.status != FileStatus::Pending {
            on_kit.entry(&file.entry).or_default().push(&file.path);
        }
    }

    for (id, paths) in &on_kit {
        // An entry gone from the catalog keeps the note an earlier sync wrote.
        if let Some(entry) = entries.get(id) {
            let path = kit.join("LICENSES").join(format!("{id}.txt"));
            write_atomic(&path, license_note(entry, paths).as_bytes()).map_err(|e| (path, e))?;
        }
    }

    if let Some(binary) = client_binary
        && let Some(platform) = host::platform(std::env::consts::OS, std::env::consts::ARCH)
        && lock.client.platforms.contains(&platform)
    {
        copy_binary(binary, &kit.join(binary_path(platform)))?;
    }
    let missing: Vec<Platform> = lock
        .client
        .platforms
        .iter()
        .copied()
        .filter(|platform| !kit.join(binary_path(*platform)).is_file())
        .collect();

    let path = kit.join("README.txt");
    write_atomic(&path, readme(kit, lock, &entries, &on_kit).as_bytes()).map_err(|e| (path, e))?;
    Ok(missing)
}

/// `bin/<platform>/svalbard`, with `.exe` on Windows, relative to the kit root.
pub fn binary_path(platform: Platform) -> String {
    let exe = if platform == Platform::WindowsX64 {
        ".exe"
    } else {
        ""
    };
    format!("bin/{}/svalbard{exe}", platform.as_str())
}

/// Copies through a temp file. Skips the copy when `svalbard` runs from the kit itself.
fn copy_binary(from: &Path, to: &Path) -> IoResult<()> {
    let same = from
        .canonicalize()
        .ok()
        .zip(to.canonicalize().ok())
        .is_some_and(|(a, b)| a == b);
    if same {
        return Ok(());
    }
    let parent = to.parent().expect("bin paths have a parent");
    std::fs::create_dir_all(parent).map_err(|e| (parent.to_owned(), e))?;
    let tmp = to.with_extension("tmp");
    std::fs::copy(from, &tmp).map_err(|e| (tmp.clone(), e))?;
    std::fs::rename(&tmp, to).map_err(|e| (to.to_owned(), e))
}

fn license_note(entry: &Entry, paths: &[&str]) -> String {
    let mut note = String::new();
    let _ = writeln!(note, "{} ({})", entry.name, entry.id);
    let _ = writeln!(note);
    let _ = writeln!(note, "License:          {}", entry.license);
    let _ = writeln!(note, "License text:     {}", entry.license_url);
    let _ = writeln!(note, "Upstream:         {}", entry.upstream);
    let redistributable = if entry.redistributable { "yes" } else { "no" };
    let _ = writeln!(note, "Redistributable:  {redistributable}");
    let license_files: Vec<&&str> = paths
        .iter()
        .filter(|path| {
            let name = path
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase();
            name.starts_with("LICENSE") || name.starts_with("COPYING") || name.starts_with("NOTICE")
        })
        .collect();
    if !license_files.is_empty() {
        let _ = writeln!(note);
        let _ = writeln!(note, "License files on this kit:");
        for path in license_files {
            let _ = writeln!(note, "  {path}");
        }
    }
    note
}

fn readme(
    kit: &Path,
    lock: &Lock,
    entries: &BTreeMap<&str, &Entry>,
    on_kit: &BTreeMap<&str, Vec<&str>>,
) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "SvalbardDB offline AI kit");
    let _ = writeln!(text);
    let _ = writeln!(text, "Start svalbard for your computer from this folder:");
    for platform in &lock.client.platforms {
        let path = binary_path(*platform);
        if kit.join(&path).is_file() {
            let path = if *platform == Platform::WindowsX64 {
                path.replace('/', "\\")
            } else {
                format!("./{path}")
            };
            let _ = writeln!(text, "  {:<22} {path}", platform_name(*platform));
        }
    }
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Check every file on the kit, no internet needed:  svalbard verify --kit <this folder>"
    );
    let _ = writeln!(text, "Licenses of everything on the kit are in LICENSES/.");
    let _ = writeln!(text);
    let _ = writeln!(text, "On this kit:");
    let mut rows: Vec<(Slot, &str, &str)> = on_kit
        .keys()
        .filter_map(|id| entries.get(id))
        .map(|entry| (entry.slot, entry.id.as_str(), entry.name.as_str()))
        .collect();
    rows.sort();
    for (slot, id, name) in rows {
        let _ = writeln!(text, "  {:<16} {name} ({id})", slot.as_str());
    }
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Catalog revision {}, kit updated {}.",
        lock.catalog.revision, lock.updated_at
    );
    text
}

fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::MacosArm64 => "macOS (Apple silicon)",
        Platform::WindowsX64 => "Windows x64",
        Platform::LinuxX64 => "Linux x64",
        Platform::LinuxArm64 => "Linux arm64",
    }
}
