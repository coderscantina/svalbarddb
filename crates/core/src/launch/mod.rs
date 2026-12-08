//! `svalbard launch`: start an entry of a kit on this host
//! ([0014](../../../../docs/decisions/0014-launch-on-the-host.md)). Runner and tool archives
//! stay on the kit as downloaded. A build is unpacked once into the host's cache, set up there,
//! and started with the entry's files read from the kit. Nothing here writes to the kit.

mod extract;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use reqwest::Url;

use svalbard_schema::{
    Catalog, Entry, FileRef, FileStatus, Gpu, HardwareVariant, HostProfile, Lock, Platform,
    PlatformBuild, PlatformVariant, Slot, Variants, variant_dir,
};

pub use extract::{ExtractError, unpack};

use crate::host::{self, Vram};
use crate::plan::hardware_fits;

/// Written into `{dir}` once its archives are unpacked and its setup ran.
const READY_MARKER: &str = ".svalbard-ready";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no entry `{0}` in the kit's catalog")]
    UnknownEntry(String),
    #[error("`{0}` is not on this kit: plan it and run `svalbard sync`")]
    NotOnKit(String),
    #[error("none of the variants of `{0}` on this kit fit this machine")]
    NoFit(String),
    #[error("`{entry}` does not run with `{runner}`, it runs with {}", .known.join(", "))]
    UnknownRunner {
        entry: String,
        runner: String,
        known: Vec<String>,
    },
    #[error(
        "this kit has no build for {} to start `{entry}`: plan it with `--extra-platform {}` and run `svalbard sync`",
        .platform.as_str(), .platform.as_str()
    )]
    NoBuild { entry: String, platform: Platform },
    #[error("{runner} {version} for {} has no launch command in the catalog", .platform.as_str())]
    NoLaunch {
        runner: String,
        version: String,
        platform: Platform,
    },
    #[error("{runner} {version}: `{name}` is not one of the build's files")]
    UnknownArchive {
        runner: String,
        version: String,
        name: String,
    },
    #[error("`{{args}}` must be a whole argument, not part of {0:?}")]
    ArgsInsideArgument(String),
    #[error("{label}: `{url}` is not an http:// URL to open")]
    BadOpenUrl { label: String, url: String },
    #[error("an empty command in the catalog's launch data for {0}")]
    EmptyCommand(String),
    #[error("{} is missing from the kit, run `svalbard sync` to restore it", .0.display())]
    MissingArchive(PathBuf),
    #[error("svalbard cannot run on {os} {arch}")]
    UnsupportedHost {
        os: &'static str,
        arch: &'static str,
    },
    #[error("no cache directory: set SVALBARD_CACHE_DIR")]
    NoCacheDir,
    #[error("unpacking {}: {source}", .archive.display())]
    Extract {
        archive: PathBuf,
        source: ExtractError,
    },
    #[error("setup command {command} failed with {status}")]
    Setup { command: String, status: ExitStatus },
    #[error("starting {}: {source}", .program.to_string_lossy())]
    Spawn {
        program: OsString,
        source: std::io::Error,
    },
    #[error("{}: {source}", .path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// What to start.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub entry: &'a str,
    /// The runner to load the entry with when its variant has several.
    pub runner: Option<&'a str>,
    /// The machine to fit the entry's variant to.
    pub host: &'a HostProfile,
}

/// A resolved launch: what gets unpacked where, and the commands with every placeholder
/// replaced.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub entry: String,
    /// The entry's variant on the kit. `None` for tools and runners, which start their own build.
    pub variant: Option<String>,
    pub runner: String,
    pub runner_version: String,
    pub platform: Platform,
    /// `{dir}`: the unpacked build in the host's cache.
    pub dir: PathBuf,
    /// The build's archives on the kit, unpacked into `dir` in this order.
    pub archives: Vec<PathBuf>,
    pub setup: Vec<Vec<OsString>>,
    pub env: Vec<(String, OsString)>,
    pub command: Vec<OsString>,
    /// The web UI to open in the browser once it answers.
    pub open: Option<Url>,
}

impl Launch {
    /// Whether `dir` holds the unpacked and set up build.
    pub fn is_ready(&self) -> bool {
        self.dir.join(READY_MARKER).is_file()
    }

    /// Unpacks the archives and runs the setup commands, unless an earlier launch did. The
    /// archives go into a temp sibling of `dir` that is renamed when complete, and the ready
    /// marker is written after setup, so an interrupted run starts over next time.
    pub fn prepare(&self) -> Result<(), Error> {
        if self.is_ready() {
            return Ok(());
        }
        if let Some(missing) = self.archives.iter().find(|archive| !archive.is_file()) {
            return Err(Error::MissingArchive(missing.clone()));
        }
        let parent = self.dir.parent().expect("the cache dir has a parent");
        std::fs::create_dir_all(parent).map_err(io(parent))?;
        let mut tmp_name = OsString::from(".");
        tmp_name.push(self.dir.file_name().expect("the cache dir has a name"));
        tmp_name.push(format!(".partial-{}", std::process::id()));
        let tmp = parent.join(tmp_name);
        remove_dir(&tmp)?;
        for archive in &self.archives {
            unpack(archive, &tmp).map_err(|source| Error::Extract {
                archive: archive.clone(),
                source,
            })?;
        }
        // An empty build still gets its directory.
        std::fs::create_dir_all(&tmp).map_err(io(&tmp))?;
        remove_dir(&self.dir)?;
        std::fs::rename(&tmp, &self.dir).map_err(io(&self.dir))?;

        for setup in &self.setup {
            let status = self
                .command(setup)
                .status()
                .map_err(|source| Error::Spawn {
                    program: setup[0].clone(),
                    source,
                })?;
            if !status.success() {
                return Err(Error::Setup {
                    command: display_command(setup),
                    status,
                });
            }
        }
        let marker = self.dir.join(READY_MARKER);
        std::fs::write(&marker, b"").map_err(io(&marker))
    }

    /// Starts the launch command in `dir` with stdio inherited.
    pub fn spawn(&self) -> Result<Child, Error> {
        self.command(&self.command)
            .spawn()
            .map_err(|source| Error::Spawn {
                program: self.command[0].clone(),
                source,
            })
    }

    fn command(&self, args: &[OsString]) -> Command {
        let mut command = Command::new(&args[0]);
        command
            .args(&args[1..])
            .current_dir(&self.dir)
            .envs(self.env.iter().map(|(key, value)| (key, value)));
        command
    }
}

/// Picks the variant of `request.entry` on the kit that fits the host, and the runner build
/// on the kit that loads it on the host's platform, and expands the build's launch data.
/// `kit` is the kit root and `cache` the host's svalbard cache dir, see [`cache_dir`].
pub fn resolve(
    kit: &Path,
    lock: &Lock,
    catalog: &Catalog,
    request: &Request,
    cache: &Path,
) -> Result<Launch, Error> {
    let kit = std::path::absolute(kit).map_err(io(kit))?;
    let entry = catalog
        .entries
        .iter()
        .find(|entry| entry.id == request.entry)
        .ok_or_else(|| Error::UnknownEntry(request.entry.to_owned()))?;
    let on_kit = OnKit::new(lock);
    let platform = request.host.platform;

    let (variant, start) = match &entry.variants {
        Variants::Platform(variants) => {
            if !variants
                .iter()
                .any(|variant| on_kit.has_variant(entry, variant))
            {
                return Err(Error::NotOnKit(entry.id.clone()));
            }
            let start = on_kit
                .own_build(entry, platform)
                .ok_or_else(|| Error::NoBuild {
                    entry: entry.id.clone(),
                    platform,
                })?;
            (None, start)
        }
        Variants::Hardware(variants) => {
            let present: Vec<&HardwareVariant> = variants
                .iter()
                .filter(|variant| on_kit.has_files(&model_dir(entry, variant), &variant.files))
                .collect();
            if present.is_empty() {
                return Err(Error::NotOnKit(entry.id.clone()));
            }
            let fitting: Vec<&HardwareVariant> = present
                .into_iter()
                .filter(|variant| hardware_fits(variant, request.host))
                .collect();
            if fitting.is_empty() {
                return Err(Error::NoFit(entry.id.clone()));
            }
            if let Some(runner) = request.runner
                && !fitting
                    .iter()
                    .any(|variant| variant.runners.iter().any(|id| id == runner))
            {
                let mut known: Vec<String> = fitting
                    .iter()
                    .flat_map(|variant| variant.runners.iter().cloned())
                    .collect();
                known.sort();
                known.dedup();
                return Err(Error::UnknownRunner {
                    entry: entry.id.clone(),
                    runner: runner.to_owned(),
                    known,
                });
            }
            fitting
                .into_iter()
                .find_map(|variant| {
                    variant
                        .runners
                        .iter()
                        .filter(|id| request.runner.is_none_or(|runner| runner == *id))
                        .find_map(|id| on_kit.runner_build(catalog, id, platform))
                        .map(|start| (Some(variant), start))
                })
                .ok_or_else(|| Error::NoBuild {
                    entry: entry.id.clone(),
                    platform,
                })?
        }
    };

    let Start {
        entry: runner,
        variant: version,
        build,
    } = start;
    if build.launch.is_empty() {
        return Err(Error::NoLaunch {
            runner: runner.id.clone(),
            version: version.id.clone(),
            platform,
        });
    }
    let files_dir = native(
        &kit,
        &variant_dir(runner.slot, &runner.id, &version.id, Some(platform)),
    );
    let dir = cache
        .join("runners")
        .join(platform.as_str())
        .join(&runner.id)
        .join(&version.id);
    let model = variant.map(|variant| native(&kit, &model_dir(entry, variant)));
    let vars = Vars {
        dir: &dir,
        files: &files_dir,
        model: model.as_deref(),
    };

    let archives = build
        .extract
        .iter()
        .map(|name| {
            if crate::sync::is_safe_path(name) && build.files.iter().any(|file| &file.path == name)
            {
                Ok(native(&files_dir, name))
            } else {
                Err(Error::UnknownArchive {
                    runner: runner.id.clone(),
                    version: version.id.clone(),
                    name: name.clone(),
                })
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let args: Vec<OsString> = variant
        .and_then(|variant| variant.launch.get(&runner.id))
        .map(|args| args.iter().map(|arg| expand(arg, &vars)).collect())
        .unwrap_or_default();
    let label = format!("{} {} for {}", runner.id, version.id, platform.as_str());
    let setup = build
        .setup
        .iter()
        .map(|command| expand_command(command, &vars, &[], &label))
        .collect::<Result<Vec<_>, _>>()?;
    let command = expand_command(&build.launch, &vars, &args, &label)?;
    let open = build
        .open
        .as_deref()
        .map(|url| {
            Url::parse(url)
                .ok()
                .filter(|parsed| parsed.scheme() == "http" && parsed.host().is_some())
                .ok_or_else(|| Error::BadOpenUrl {
                    label: label.clone(),
                    url: url.to_owned(),
                })
        })
        .transpose()?;
    let env = build
        .env
        .iter()
        .map(|(key, value)| (key.clone(), expand(value, &vars)))
        .collect();

    Ok(Launch {
        entry: entry.id.clone(),
        variant: variant.map(|variant| variant.id.clone()),
        runner: runner.id.clone(),
        runner_version: version.id.clone(),
        platform,
        dir,
        archives,
        setup,
        env,
        command,
        open,
    })
}

/// How waiting for a launched server's web UI ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ready {
    Answered,
    /// The process ended before the URL answered.
    Exited,
    TimedOut,
}

/// Polls `url` until it answers any HTTP request, while `running` says the server still
/// runs, for at most `timeout`.
pub fn wait_until_answers(
    url: &Url,
    timeout: Duration,
    mut running: impl FnMut() -> bool,
) -> Ready {
    const POLL: Duration = Duration::from_millis(250);
    let deadline = Instant::now() + timeout;
    loop {
        if !running() {
            return Ready::Exited;
        }
        if answers(url, POLL) {
            return Ready::Answered;
        }
        if Instant::now() >= deadline {
            return Ready::TimedOut;
        }
        std::thread::sleep(POLL);
    }
}

/// Whether an HTTP server at `url` replies to a GET within `timeout`, whatever its status.
fn answers(url: &Url, timeout: Duration) -> bool {
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return false;
    };
    let Some(addr) = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.next())
    else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, timeout) else {
        return false;
    };
    let request = format!(
        "GET {} HTTP/1.0\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n",
        url.path()
    );
    let mut head = [0; 5];
    stream.set_read_timeout(Some(timeout)).is_ok()
        && stream.write_all(request.as_bytes()).is_ok()
        && stream.read_exact(&mut head).is_ok()
        && &head == b"HTTP/"
}

/// Opens `url` in the default browser: `$BROWSER` when set, else `open` on macOS,
/// `cmd /c start` on Windows and `xdg-open` elsewhere.
pub fn open_in_browser(url: &Url) -> std::io::Result<()> {
    let mut command = match std::env::var_os("BROWSER").filter(|value| !value.is_empty()) {
        Some(browser) => Command::new(browser),
        None if cfg!(target_os = "macos") => Command::new("open"),
        None if cfg!(windows) => {
            let mut command = Command::new("cmd");
            // `start` takes its first quoted argument as the window title.
            command.args(["/c", "start", ""]);
            command
        }
        None => Command::new("xdg-open"),
    };
    let status = command.arg(url.as_str()).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "the opener exited with {status}"
        )))
    }
}

/// This machine as a host profile for the fit rule. What the OS does not report counts as
/// absent, so a variant is only picked when the machine surely runs it.
pub fn this_host() -> Result<HostProfile, Error> {
    let detection = host::detect();
    let platform = detection.platform.ok_or(Error::UnsupportedHost {
        os: detection.os,
        arch: detection.arch,
    })?;
    Ok(HostProfile {
        id: "this-machine".to_owned(),
        template: None,
        label: "This machine".to_owned(),
        platform,
        ram_gb: detection.ram_gb.unwrap_or(0),
        vram_gb: match detection.vram {
            Vram::Gb(gb) => Some(gb),
            Vram::None | Vram::Unknown => None,
        },
        unified_gb: detection.unified_gb(),
        gpu: detection.gpu.unwrap_or(Gpu::None),
    })
}

/// `SVALBARD_CACHE_DIR`, or `svalbard` in the OS cache dir: `~/Library/Caches` on macOS,
/// `%LOCALAPPDATA%` on Windows, `$XDG_CACHE_HOME` or `~/.cache` elsewhere.
pub fn cache_dir() -> Result<PathBuf, Error> {
    let env = |name| std::env::var_os(name).filter(|value: &OsString| !value.is_empty());
    if let Some(dir) = env("SVALBARD_CACHE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let base = if cfg!(target_os = "macos") {
        env("HOME").map(|home| PathBuf::from(home).join("Library/Caches"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(PathBuf::from)
    } else {
        env("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| env("HOME").map(|home| PathBuf::from(home).join(".cache")))
    };
    base.map(|base| base.join("svalbard"))
        .ok_or(Error::NoCacheDir)
}

/// A command for printing, with arguments quoted where a shell would need it.
pub fn display_command(args: &[OsString]) -> String {
    args.iter()
        .map(|arg| {
            let arg = arg.to_string_lossy();
            if !arg.is_empty()
                && arg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./\\:=+,@%".contains(c))
            {
                arg.into_owned()
            } else {
                format!("\"{}\"", arg.replace('"', "\\\""))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The build that starts an entry on a platform: a runner's for a model or library variant,
/// the entry's own for a tool.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Start<'c> {
    pub entry: &'c Entry,
    pub variant: &'c PlatformVariant,
    pub build: &'c PlatformBuild,
}

/// The kit's files that are on it: `present` or `kept` in the lock.
pub(crate) struct OnKit<'l> {
    paths: HashSet<&'l str>,
}

impl<'l> OnKit<'l> {
    pub fn new(lock: &'l Lock) -> Self {
        Self {
            paths: lock
                .files
                .iter()
                .filter(|file| file.status != FileStatus::Pending)
                .map(|file| file.path.as_str())
                .collect(),
        }
    }

    /// How `entry` starts on `platform`, if it does: the first of its variants on the kit
    /// with a runner build on the kit, in catalog order. Ignores the hardware fit, which only
    /// `svalbard launch` on the host can check.
    pub fn start<'c>(
        &self,
        catalog: &'c Catalog,
        entry: &'c Entry,
        platform: Platform,
    ) -> Option<Start<'c>> {
        match &entry.variants {
            Variants::Platform(_) => self.own_build(entry, platform),
            Variants::Hardware(variants) => variants
                .iter()
                .filter(|variant| self.has_files(&model_dir(entry, variant), &variant.files))
                .find_map(|variant| {
                    variant
                        .runners
                        .iter()
                        .find_map(|id| self.runner_build(catalog, id, platform))
                }),
        }
    }

    /// The newest variant of a runner or tool entry whose build for `platform` is on the kit.
    fn own_build<'c>(&self, entry: &'c Entry, platform: Platform) -> Option<Start<'c>> {
        let Variants::Platform(variants) = &entry.variants else {
            return None;
        };
        variants.iter().find_map(|variant| {
            let build = variant
                .platforms
                .iter()
                .find(|build| build.platform == platform)?;
            let dir = variant_dir(entry.slot, &entry.id, &variant.id, Some(platform));
            self.has_files(&dir, &build.files).then_some(Start {
                entry,
                variant,
                build,
            })
        })
    }

    fn runner_build<'c>(
        &self,
        catalog: &'c Catalog,
        runner: &str,
        platform: Platform,
    ) -> Option<Start<'c>> {
        catalog
            .entries
            .iter()
            .find(|entry| entry.id == runner && entry.slot == Slot::Runner)
            .and_then(|entry| self.own_build(entry, platform))
    }

    /// Whether some build of a runner or tool variant is on the kit.
    fn has_variant(&self, entry: &Entry, variant: &PlatformVariant) -> bool {
        variant.platforms.iter().any(|build| {
            let dir = variant_dir(entry.slot, &entry.id, &variant.id, Some(build.platform));
            self.has_files(&dir, &build.files)
        })
    }

    fn has_files(&self, dir: &str, files: &[FileRef]) -> bool {
        !files.is_empty()
            && files
                .iter()
                .all(|file| self.paths.contains(format!("{dir}/{}", file.path).as_str()))
    }
}

fn model_dir(entry: &Entry, variant: &HardwareVariant) -> String {
    variant_dir(entry.slot, &entry.id, &variant.id, None)
}

/// A kit-relative `/` path below `root`, with the platform's separators.
fn native(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

/// Values of the [placeholders](../../../../docs/contracts/catalog.md) other than `{args}`.
#[derive(Debug, Clone, Copy)]
struct Vars<'a> {
    dir: &'a Path,
    files: &'a Path,
    /// `None` for tools, which have no model and keep `{model}` as written.
    model: Option<&'a Path>,
}

/// Replaces `{dir}`, `{files}` and `{model}` anywhere in `arg`.
fn expand(arg: &str, vars: &Vars) -> OsString {
    let mut out = OsString::new();
    let mut rest = arg;
    while let Some(start) = rest.find('{') {
        out.push(&rest[..start]);
        let tail = &rest[start..];
        let value = [
            ("{dir}", Some(vars.dir)),
            ("{files}", Some(vars.files)),
            ("{model}", vars.model),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .find(|(name, _)| tail.starts_with(name));
        match value {
            Some((name, path)) => {
                out.push(path.as_os_str());
                rest = &tail[name.len()..];
            }
            None => {
                out.push("{");
                rest = &tail[1..];
            }
        }
    }
    out.push(rest);
    out
}

/// Expands a build command, putting `args` where a whole argument is `{args}`.
fn expand_command(
    command: &[String],
    vars: &Vars,
    args: &[OsString],
    label: &str,
) -> Result<Vec<OsString>, Error> {
    if command.is_empty() {
        return Err(Error::EmptyCommand(label.to_owned()));
    }
    let mut out = Vec::with_capacity(command.len() + args.len());
    for arg in command {
        if arg == "{args}" {
            out.extend(args.iter().cloned());
        } else if arg.contains("{args}") {
            return Err(Error::ArgsInsideArgument(arg.clone()));
        } else {
            out.push(expand(arg, vars));
        }
    }
    if out.is_empty() {
        return Err(Error::EmptyCommand(label.to_owned()));
    }
    Ok(out)
}

fn remove_dir(dir: &Path) -> Result<(), Error> {
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(Error::Io {
            path: dir.to_owned(),
            source: error,
        }),
        _ => Ok(()),
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_owned(),
        source,
    }
}
