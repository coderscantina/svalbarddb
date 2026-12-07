//! Unpacks runner and tool archives: `.zip`, `.tar.gz`, `.tgz`, `.tar.bz2`, `.tar.xz` and
//! `.7z`. Unix modes and symlinks are kept on unix, and an entry that would land outside the
//! target directory fails the whole archive.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    #[error("unsupported archive format, expected .zip, .tar.gz, .tgz, .tar.bz2, .tar.xz or .7z")]
    Format,
    #[error("entry {0:?} points outside the target directory")]
    Escapes(String),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    SevenZ(#[from] sevenz_rust2::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Zip,
    TarGz,
    TarBz2,
    TarXz,
    SevenZ,
}

impl Format {
    fn of(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        [
            (".zip", Format::Zip),
            (".tar.gz", Format::TarGz),
            (".tgz", Format::TarGz),
            (".tar.bz2", Format::TarBz2),
            (".tar.xz", Format::TarXz),
            (".7z", Format::SevenZ),
        ]
        .into_iter()
        .find_map(|(suffix, format)| name.ends_with(suffix).then_some(format))
    }
}

/// Unpacks `archive` into `dest`, creating it, by the archive's file extension. Files already
/// in `dest` are overwritten, so later archives of a build win.
pub fn unpack(archive: &Path, dest: &Path) -> Result<(), ExtractError> {
    let format = Format::of(archive).ok_or(ExtractError::Format)?;
    std::fs::create_dir_all(dest)?;
    let file = BufReader::new(File::open(archive)?);
    match format {
        Format::Zip => zip::ZipArchive::new(file)?.extract(dest)?,
        Format::TarGz => unpack_tar(flate2::bufread::MultiGzDecoder::new(file), dest)?,
        Format::TarBz2 => unpack_tar(bzip2::bufread::MultiBzDecoder::new(file), dest)?,
        Format::TarXz => unpack_tar(lzma_rust2::XzReader::new(file, true), dest)?,
        Format::SevenZ => unpack_7z(file, dest)?,
    }
    Ok(())
}

/// `tar` skips entries with `..` without a word, so they are rejected here first. It keeps
/// files from being written through symlinks that leave `dest`.
fn unpack_tar(reader: impl Read, dest: &Path) -> Result<(), ExtractError> {
    let dest = dest.canonicalize()?;
    let mut archive = tar::Archive::new(reader);
    // Directories last, so a read-only directory does not block its own files.
    let mut directories = Vec::new();
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if !is_plain(&path) {
            return Err(ExtractError::Escapes(path.display().to_string()));
        }
        if entry.header().entry_type().is_dir() {
            directories.push(entry);
        } else {
            entry.unpack_in(&dest)?;
        }
    }
    directories.sort_by(|a, b| b.path_bytes().cmp(&a.path_bytes()));
    for mut directory in directories {
        directory.unpack_in(&dest)?;
    }
    Ok(())
}

fn unpack_7z(reader: impl Read + std::io::Seek, dest: &Path) -> Result<(), ExtractError> {
    let mut archive = sevenz_rust2::ArchiveReader::new(reader, sevenz_rust2::Password::empty())?;
    let mut failure = None;
    archive.for_each_entries(|entry, data| match write_7z_entry(entry, data, dest) {
        Ok(()) => Ok(true),
        Err(error) => {
            failure = Some(error);
            Ok(false)
        }
    })?;
    failure.map_or(Ok(()), Err)
}

/// 7-Zip on unix keeps `st_mode` in the high 16 bits of the attributes, flagged by 0x8000.
const UNIX_MODE_FLAG: u32 = 0x8000;
const FILE_TYPE_MASK: u32 = 0o170000;
const SYMLINK: u32 = 0o120000;

fn write_7z_entry(
    entry: &sevenz_rust2::ArchiveEntry,
    data: &mut dyn Read,
    dest: &Path,
) -> Result<(), ExtractError> {
    let name = entry.name().replace('\\', "/");
    let relative = Path::new(&name);
    if !is_plain(relative) || name.contains(':') {
        return Err(ExtractError::Escapes(name));
    }
    let path = dest.join(relative);
    refuse_symlinked_parents(dest, relative)?;
    if entry.is_directory() {
        std::fs::create_dir_all(&path)?;
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::symlink_metadata(&path).is_ok() {
        std::fs::remove_file(&path)?;
    }
    let mode = (entry.has_windows_attributes && entry.windows_attributes & UNIX_MODE_FLAG != 0)
        .then_some(entry.windows_attributes >> 16);
    if mode.is_some_and(|mode| mode & FILE_TYPE_MASK == SYMLINK) {
        let mut target = String::new();
        data.read_to_string(&mut target)?;
        return symlink(&target, &path);
    }
    let mut file = File::create(&path)?;
    std::io::copy(data, &mut file)?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(mode & 0o777))?;
    }
    Ok(())
}

#[cfg(unix)]
fn symlink(target: &str, link: &Path) -> Result<(), ExtractError> {
    Ok(std::os::unix::fs::symlink(target, link)?)
}

/// Windows needs privileges for symlinks; 7z archives made there do not hold any.
#[cfg(not(unix))]
fn symlink(target: &str, link: &Path) -> Result<(), ExtractError> {
    Ok(std::fs::write(link, target)?)
}

/// An earlier entry may have been a symlink to elsewhere: never write through one.
fn refuse_symlinked_parents(dest: &Path, relative: &Path) -> Result<(), ExtractError> {
    let mut path: PathBuf = dest.to_path_buf();
    let Some(parent) = relative.parent() else {
        return Ok(());
    };
    for part in parent.components() {
        path.push(part);
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(ExtractError::Escapes(relative.display().to_string()));
        }
    }
    Ok(())
}

/// A relative path of plain names, optionally with `.`, that stays below where it is joined.
fn is_plain(path: &Path) -> bool {
    path.components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use super::*;

    const SCRIPT: &[u8] = b"#!/bin/sh\necho hello\n";

    /// A temp dir for one archive, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("svalbard-extract-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// Writes `bytes` as the archive `name` and unpacks it into `out`.
        fn unpack(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, ExtractError> {
            let archive = self.0.join(name);
            std::fs::write(&archive, bytes).unwrap();
            let dest = self.0.join("out");
            unpack(&archive, &dest).map(|()| dest)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A tar with `bin/run` (mode 755), `bin/link -> run` and `share/readme.txt`.
    fn tar_bytes() -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(SCRIPT.len() as u64);
        header.set_mode(0o755);
        builder.append_data(&mut header, "bin/run", SCRIPT).unwrap();
        let mut link = tar::Header::new_gnu();
        link.set_entry_type(tar::EntryType::Symlink);
        link.set_size(0);
        builder.append_link(&mut link, "bin/link", "run").unwrap();
        let mut readme = tar::Header::new_gnu();
        readme.set_size(2);
        readme.set_mode(0o644);
        builder
            .append_data(&mut readme, "share/readme.txt", &b"hi"[..])
            .unwrap();
        builder.into_inner().unwrap()
    }

    fn assert_unpacked(dest: &Path) {
        assert_eq!(std::fs::read(dest.join("bin/run")).unwrap(), SCRIPT);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dest.join("bin/run"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111, "{mode:o}");
            let link = std::fs::read_link(dest.join("bin/link")).unwrap();
            assert_eq!(link, Path::new("run"));
        }
    }

    fn unpack_bytes(name: &str, bytes: &[u8]) -> Result<(), ExtractError> {
        let scratch = Scratch::new(name);
        assert_unpacked(&scratch.unpack(name, bytes)?);
        Ok(())
    }

    #[test]
    fn unpacks_zip_with_modes_and_symlinks() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o755);
        zip.start_file("bin/run", options).unwrap();
        zip.write_all(SCRIPT).unwrap();
        zip.add_symlink("bin/link", "run", options).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        unpack_bytes("build.zip", &bytes).unwrap();
    }

    #[test]
    fn unpacks_gzip_tar() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar_bytes()).unwrap();
        let bytes = gz.finish().unwrap();
        unpack_bytes("build.tar.gz", &bytes).unwrap();
        unpack_bytes("build.tgz", &bytes).unwrap();
    }

    #[test]
    fn unpacks_bzip2_tar() {
        let mut bz = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
        bz.write_all(&tar_bytes()).unwrap();
        let bytes = bz.finish().unwrap();
        unpack_bytes("build.tar.bz2", &bytes).unwrap();
    }

    #[test]
    fn unpacks_xz_tar() {
        let mut xz =
            lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(6)).unwrap();
        xz.write_all(&tar_bytes()).unwrap();
        let bytes = xz.finish().unwrap();
        unpack_bytes("build.tar.xz", &bytes).unwrap();
    }

    #[test]
    fn unpacks_7z_with_unix_modes() {
        let file = |name: &str, mode: u32| {
            let mut entry = sevenz_rust2::ArchiveEntry::new_file(name);
            entry.has_windows_attributes = true;
            entry.windows_attributes = 0x20 | UNIX_MODE_FLAG | (mode << 16);
            entry
        };
        let mut writer = sevenz_rust2::ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
        writer
            .push_archive_entry(file("bin/run", 0o100755), Some(SCRIPT))
            .unwrap();
        writer
            .push_archive_entry(file("bin/link", 0o120777), Some(&b"run"[..]))
            .unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        unpack_bytes("build.7z", &bytes).unwrap();
    }

    #[test]
    fn rejects_entries_that_leave_the_target() {
        // zip slip
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("../evil.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"x").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let scratch = Scratch::new("slip");
        assert!(scratch.unpack("slip.zip", &bytes).is_err());
        assert!(!scratch.0.join("evil.txt").exists());

        // The same through tar, which writes raw names past its own path checks.
        let mut tar = Vec::new();
        let mut header = tar::Header::new_gnu();
        header.as_gnu_mut().unwrap().name[..11].copy_from_slice(b"../evil.txt");
        header.set_size(1);
        header.set_mode(0o644);
        header.set_cksum();
        tar.extend_from_slice(header.as_bytes());
        tar.extend_from_slice(&[b'x'; 512]);
        tar.extend_from_slice(&[0; 1024]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar).unwrap();
        let error = scratch
            .unpack("slip.tar.gz", &gz.finish().unwrap())
            .unwrap_err();
        assert!(matches!(error, ExtractError::Escapes(_)), "{error}");

        let mut writer = sevenz_rust2::ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
        writer
            .push_archive_entry(
                sevenz_rust2::ArchiveEntry::new_file("..\\evil.txt"),
                Some(&b"x"[..]),
            )
            .unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        let error = scratch.unpack("slip.7z", &bytes).unwrap_err();
        assert!(matches!(error, ExtractError::Escapes(_)), "{error}");

        assert!(matches!(
            scratch.unpack("build.rar", b"x").unwrap_err(),
            ExtractError::Format
        ));
    }
}
