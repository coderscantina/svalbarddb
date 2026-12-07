//! Compiles the TOML sources in `fixtures/catalog/` into blobs, filled-in sources and the
//! signed free and Pro catalogs.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};
use svalbard_schema::{Catalog, CatalogSource, Entry, FileRef, Tier, Variants};

use crate::{COMMITTED_BASE, Error, test_signing_key};

/// Every file a build produces, keyed by its path relative to the fixtures dir.
pub type Outputs = BTreeMap<PathBuf, Vec<u8>>;

/// Output directories that hold only generated files, relative to the fixtures dir.
const GENERATED_DIRS: [&str; 2] = ["files", "catalog/dist"];

/// Reads the sources under `fixtures` and returns every generated file: one blob per file
/// ref, each entry source with its `url` and `sha256` filled in, and the signed catalogs.
/// A blob's bytes depend only on its path and size, except build files named in `extract`,
/// which are real archives, see [`archive`].
pub fn build(fixtures: &Path) -> Result<Outputs, Error> {
    let catalog_dir = fixtures.join("catalog");
    let source: CatalogSource = read_toml(&catalog_dir.join("catalog.toml"))?;
    let (Some(revision), Some(issued_at)) = (source.revision.clone(), source.issued_at) else {
        return Err(Error::Invalid(
            "catalog/catalog.toml: fixtures need a fixed `revision` and `issued_at`".into(),
        ));
    };
    let mut outputs = Outputs::new();
    let mut entries = Vec::new();
    for path in entry_sources(&catalog_dir)? {
        let mut entry: Entry = read_toml(&path)?;
        let slot = kebab(&entry.slot)?;
        let expected = Path::new("catalog")
            .join(&slot)
            .join(format!("{}.toml", entry.id));
        if fixtures.join(&expected) != path {
            return Err(Error::Invalid(format!(
                "{}: entry belongs at {}",
                path.display(),
                expected.display()
            )));
        }
        fill_files(&mut entry, &slot, &mut outputs)?;
        outputs.insert(expected, toml::to_string(&entry)?.into_bytes());
        entries.push(entry);
    }
    entries.sort_by(|a, b| (a.slot, &a.id).cmp(&(b.slot, &b.id)));

    let key = test_signing_key()?;
    for tier in [Tier::Free, Tier::Pro] {
        let catalog = Catalog {
            schema: 1,
            revision: revision.clone(),
            issued_at,
            tier,
            entries: entries
                .iter()
                .filter(|entry| tier == Tier::Pro || entry.tier == Tier::Free)
                .cloned()
                .collect(),
            profiles: source.profiles.clone(),
            revoked_licenses: source.revoked_licenses.clone(),
            minimum_client: source.minimum_client.clone(),
        };
        let (json, signature) = svalbard_schema::sign_catalog(&catalog, &key)?;
        let name = format!("catalog-{}.json", kebab(&tier)?);
        let dist = Path::new("catalog/dist");
        outputs.insert(dist.join(format!("{name}.sig")), signature.into_bytes());
        outputs.insert(dist.join(name), json);
    }
    Ok(outputs)
}

/// Writes `outputs` under `fixtures` and deletes generated files that are no longer produced.
pub fn write(fixtures: &Path, outputs: &Outputs) -> Result<(), Error> {
    for (path, bytes) in outputs {
        let full = fixtures.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|source| io(parent, source))?;
        }
        fs::write(&full, bytes).map_err(|source| io(&full, source))?;
    }
    for path in generated_files(fixtures)? {
        if !outputs.contains_key(&path) {
            let full = fixtures.join(&path);
            fs::remove_file(&full).map_err(|source| io(&full, source))?;
        }
    }
    Ok(())
}

/// Paths whose bytes on disk differ from `outputs`, are missing, or are generated files
/// that `outputs` no longer contains.
pub fn diff(fixtures: &Path, outputs: &Outputs) -> Result<Vec<PathBuf>, Error> {
    let mut changed: Vec<PathBuf> = outputs
        .iter()
        .filter(|(path, bytes)| fs::read(fixtures.join(path)).ok().as_ref() != Some(*bytes))
        .map(|(path, _)| path.clone())
        .collect();
    changed.extend(
        generated_files(fixtures)?
            .into_iter()
            .filter(|path| !outputs.contains_key(path)),
    );
    Ok(changed)
}

/// Every file of an entry, for rewriting URLs.
pub(crate) fn files_mut(entry: &mut Entry) -> Vec<&mut FileRef> {
    match &mut entry.variants {
        Variants::Hardware(variants) => variants
            .iter_mut()
            .flat_map(|variant| variant.files.iter_mut())
            .collect(),
        Variants::Platform(variants) => variants
            .iter_mut()
            .flat_map(|variant| variant.platforms.iter_mut())
            .flat_map(|build| build.files.iter_mut())
            .collect(),
    }
}

/// Files are served at `/files/<slot>/<id>/<variant>[/<platform>]/<path>`.
fn fill_files(entry: &mut Entry, slot: &str, outputs: &mut Outputs) -> Result<(), Error> {
    let prefix = format!("{slot}/{}", entry.id);
    match &mut entry.variants {
        Variants::Hardware(variants) => {
            for variant in variants {
                let dir = format!("{prefix}/{}", variant.id);
                for file in &mut variant.files {
                    fill_file(file, &dir, None, outputs)?;
                }
            }
        }
        Variants::Platform(variants) => {
            for variant in variants {
                for build in &mut variant.platforms {
                    let dir = format!("{prefix}/{}/{}", variant.id, kebab(&build.platform)?);
                    // The program the build's launch starts, inside the unpacked build.
                    let program = build
                        .launch
                        .first()
                        .and_then(|program| program.strip_prefix("{dir}/"));
                    for file in &mut build.files {
                        let archive = build
                            .extract
                            .iter()
                            .position(|name| name == &file.path)
                            .map(|index| Archive {
                                program: program.filter(|_| index == 0),
                            });
                        fill_file(file, &dir, archive, outputs)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn fill_file(
    file: &mut FileRef,
    dir: &str,
    archive: Option<Archive>,
    outputs: &mut Outputs,
) -> Result<(), Error> {
    let path = format!("{dir}/{}", file.path);
    let size = usize::try_from(file.size)
        .map_err(|_| Error::Invalid(format!("{path}: size does not fit in memory")))?;
    let blob = match archive {
        Some(archive) => archive.build(&path, size)?,
        None => blob(&path, size),
    };
    file.url = format!("{COMMITTED_BASE}/files/{path}");
    file.sha256 = hex(&Sha256::digest(&blob));
    if outputs
        .insert(Path::new("files").join(&path), blob)
        .is_some()
    {
        return Err(Error::Invalid(format!("{path}: listed twice")));
    }
    Ok(())
}

/// `size` bytes of sha256 output in counter mode, seeded with the path.
fn blob(path: &str, size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size + 32);
    let mut counter: u64 = 0;
    while out.len() < size {
        let block = Sha256::new()
            .chain_update(path.as_bytes())
            .chain_update(counter.to_le_bytes())
            .finalize();
        out.extend_from_slice(&block);
        counter += 1;
    }
    out.truncate(size);
    out
}

/// A runner or tool archive the fixture builds for real, so `svalbard launch` can unpack and
/// start it. The first archive of a build holds the launch program, a script that prints its
/// name and arguments (a `.cmd` batch file on Windows), and every archive holds a note naming
/// itself. Stored, with fixed times and padded to the source's `size` in the zip or gzip
/// comment, so the bytes are deterministic and the sizes stay.
#[derive(Debug, Clone, Copy)]
struct Archive<'a> {
    program: Option<&'a str>,
}

impl Archive<'_> {
    fn build(self, path: &str, size: usize) -> Result<Vec<u8>, Error> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let mut entries = Vec::new();
        if let Some(program) = self.program {
            let stem = program.rsplit('/').next().unwrap_or(program);
            let script = match stem.strip_suffix(".cmd") {
                Some(stem) => format!("@echo off\r\necho fixture {stem} %*\r\n"),
                None => format!("#!/bin/sh\necho \"fixture {stem} $*\"\n"),
            };
            entries.push((program.to_owned(), script.into_bytes(), 0o755));
        }
        entries.push((
            format!("share/{name}.txt"),
            format!("fixture archive {path}\n").into_bytes(),
            0o644,
        ));

        let lower = name.to_ascii_lowercase();
        let pad = |base: usize| {
            size.checked_sub(base).ok_or_else(|| {
                Error::Invalid(format!(
                    "{path}: the archive needs {base} bytes, more than `size`"
                ))
            })
        };
        let bytes = if lower.ends_with(".zip") {
            let padding = pad(zip_archive(&entries, 0)?.len())?;
            zip_archive(&entries, padding)?
        } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            let tar = tar_archive(&entries)?;
            let padding = pad(gzip(&tar, 0)?.len())?;
            gzip(&tar, padding)?
        } else {
            return Err(Error::Invalid(format!(
                "{path}: fixtures build only .zip, .tar.gz and .tgz archives"
            )));
        };
        debug_assert_eq!(bytes.len(), size);
        Ok(bytes)
    }
}

type ArchiveEntry = (String, Vec<u8>, u32);

/// A stored zip whose comment pads it by `padding` bytes.
fn zip_archive(entries: &[ArchiveEntry], padding: usize) -> Result<Vec<u8>, Error> {
    use std::io::Write;
    let invalid = |error: zip::result::ZipError| Error::Invalid(format!("zip: {error}"));
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (path, bytes, mode) in entries {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .last_modified_time(zip::DateTime::default())
            // Without it, zip records DOS as the host on Windows and the bytes differ.
            .system(zip::System::Unix)
            .unix_permissions(*mode);
        zip.start_file(path.as_str(), options).map_err(invalid)?;
        zip.write_all(bytes)
            .map_err(|source| io(Path::new(path), source))?;
    }
    zip.set_comment("x".repeat(padding)).map_err(invalid)?;
    Ok(zip.finish().map_err(invalid)?.into_inner())
}

fn tar_archive(entries: &[ArchiveEntry]) -> Result<Vec<u8>, Error> {
    let mut tar = tar::Builder::new(Vec::new());
    for (path, bytes, mode) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(*mode);
        header.set_mtime(0);
        tar.append_data(&mut header, path, bytes.as_slice())
            .map_err(|source| io(Path::new(path), source))?;
    }
    tar.into_inner()
        .map_err(|source| io(Path::new("tar"), source))
}

/// Gzip whose header comment pads it by `padding` bytes: the comment and its terminating
/// zero, so one byte of padding cannot be had.
fn gzip(bytes: &[u8], padding: usize) -> Result<Vec<u8>, Error> {
    use std::io::Write;
    let mut builder = flate2::GzBuilder::new();
    match padding {
        0 => {}
        1 => return Err(Error::Invalid("gzip: cannot pad by one byte".into())),
        n => builder = builder.comment("x".repeat(n - 1)),
    }
    let mut gz = builder.write(Vec::new(), flate2::Compression::default());
    gz.write_all(bytes)
        .and_then(|()| gz.finish())
        .map_err(|source| io(Path::new("gzip"), source))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The serde name of a kebab-case enum such as `Slot` or `Platform`.
fn kebab<T: Serialize>(value: &T) -> Result<String, Error> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(name) => Ok(name),
        other => Err(Error::Invalid(format!("expected a string, got {other}"))),
    }
}

/// Reads a curator source and rejects keys the schema does not know, since readers of the
/// compiled catalog ignore them.
fn read_toml<T: serde::de::DeserializeOwned + Serialize>(path: &Path) -> Result<T, Error> {
    let text = fs::read_to_string(path).map_err(|source| io(path, source))?;
    let toml_error = |source| Error::Toml {
        path: path.to_owned(),
        source,
    };
    let typed: T = toml::from_str(&text).map_err(toml_error)?;
    let raw: toml::Value = toml::from_str(&text).map_err(toml_error)?;
    let unknown = svalbard_schema::unknown_keys(&typed, &serde_json::to_value(raw)?)?;
    if !unknown.is_empty() {
        return Err(Error::Invalid(format!(
            "{}: unknown keys {}",
            path.display(),
            unknown.join(", ")
        )));
    }
    Ok(typed)
}

/// `catalog/<slot>/<id>.toml`, sorted.
fn entry_sources(catalog_dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut paths = Vec::new();
    for dir in read_dir(catalog_dir)? {
        if !dir.is_dir() || dir.ends_with("dist") {
            continue;
        }
        paths.extend(
            read_dir(&dir)?
                .into_iter()
                .filter(|path| path.extension().is_some_and(|ext| ext == "toml")),
        );
    }
    paths.sort();
    Ok(paths)
}

/// Files under the generated dirs, relative to `fixtures`. Hidden files are skipped.
fn generated_files(fixtures: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut found = Vec::new();
    let mut pending: Vec<PathBuf> = GENERATED_DIRS
        .iter()
        .map(|dir| fixtures.join(dir))
        .filter(|dir| dir.is_dir())
        .collect();
    while let Some(dir) = pending.pop() {
        for path in read_dir(&dir)? {
            if path.is_dir() {
                pending.push(path);
            } else if let Ok(relative) = path.strip_prefix(fixtures) {
                found.push(relative.to_owned());
            }
        }
    }
    Ok(found)
}

fn read_dir(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = fs::read_dir(dir).map_err(|source| io(dir, source))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| io(dir, source))?;
        if !entry.file_name().to_string_lossy().starts_with('.') {
            paths.push(entry.path());
        }
    }
    Ok(paths)
}

fn io(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}
