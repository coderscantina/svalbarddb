//! The files a sync writes from the lock rather than downloading: `LICENSES/`, `README.txt`,
//! the `svalbard` builds in `bin/` and, on Pro kits, `START.html` and `start/`.

mod start;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use svalbard_schema::{Catalog, Entry, FileStatus, Lock, Platform, Tier};

use super::write_atomic;
use crate::host;

type IoResult<T> = Result<T, (PathBuf, std::io::Error)>;

/// Writes the license notes, the README and on Pro kits the start page and scripts, copies
/// `client_binary` to its platform's `bin/` directory, and returns the kit platforms that
/// still have no build there.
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

    let items = start::items(catalog, lock, &entries, &on_kit);
    if lock.catalog.tier == Tier::Pro {
        start::write_scripts(kit, &start::scripts(&items))?;
        let path = kit.join("START.html");
        write_atomic(&path, start::page(&items, lock, &on_kit).as_bytes())
            .map_err(|e| (path, e))?;
    }
    let path = kit.join("README.txt");
    write_atomic(&path, readme(kit, lock, &items).as_bytes()).map_err(|e| (path, e))?;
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
    let license_files = license_files(paths);
    if !license_files.is_empty() {
        let _ = writeln!(note);
        let _ = writeln!(note, "License files on this kit:");
        for path in license_files {
            let _ = writeln!(note, "  {path}");
        }
    }
    note
}

/// The license texts among an entry's files on the kit.
fn license_files<'a>(paths: &[&'a str]) -> Vec<&'a str> {
    paths
        .iter()
        .copied()
        .filter(|path| {
            let name = path
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase();
            name.starts_with("LICENSE") || name.starts_with("COPYING") || name.starts_with("NOTICE")
        })
        .collect()
}

fn readme(kit: &Path, lock: &Lock, items: &[start::Item]) -> String {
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
    if lock.catalog.tier == Tier::Pro {
        let _ = writeln!(
            text,
            "Open START.html for how to start each entry, or run its script in start/<platform>/."
        );
    } else {
        let startable: Vec<&start::Item> =
            items.iter().filter(|item| item.is_startable()).collect();
        if !startable.is_empty() {
            let _ = writeln!(
                text,
                "Start an entry with that svalbard, from this folder, no internet needed:"
            );
            for item in startable {
                let command = format!("svalbard launch {}", item.entry.id);
                let _ = writeln!(text, "  {command:<40} {}", item.entry.name);
            }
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
    for item in items {
        let entry = item.entry;
        let _ = writeln!(
            text,
            "  {:<16} {} ({})",
            entry.slot.as_str(),
            entry.name,
            entry.id
        );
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
