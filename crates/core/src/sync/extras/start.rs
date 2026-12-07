//! The Pro start page `START.html` and the scripts in `start/<platform>/`. Both only call the
//! kit's own `svalbard launch`, so all launch logic stays in [`crate::launch`].

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use svalbard_schema::{Catalog, Entry, Lock, Platform, Slot, variant_dir};

use super::{IoResult, binary_path, license_files, platform_name, write_atomic};
use crate::launch::{OnKit, Start};

/// An entry on the kit with how it starts on each kit platform.
pub(super) struct Item<'c> {
    pub entry: &'c Entry,
    /// One per kit platform, in lock order. `None` when no build for it is on the kit.
    pub starts: Vec<(Platform, Option<Start<'c>>)>,
}

impl Item<'_> {
    /// Whether `svalbard launch` can start it on some kit platform. Runners start through the
    /// entries that use them.
    pub fn is_startable(&self) -> bool {
        self.entry.slot != Slot::Runner && self.launchable().next().is_some()
    }

    fn launchable(&self) -> impl Iterator<Item = (Platform, Start<'_>)> {
        self.starts.iter().filter_map(|(platform, start)| {
            start
                .filter(|start| !start.build.launch.is_empty())
                .map(|start| (*platform, start))
        })
    }
}

/// Every entry with files on the kit that the catalog still knows, by slot and id.
pub(super) fn items<'c>(
    catalog: &'c Catalog,
    lock: &Lock,
    entries: &BTreeMap<&str, &'c Entry>,
    on_kit: &BTreeMap<&str, Vec<&str>>,
) -> Vec<Item<'c>> {
    let present = OnKit::new(lock);
    let mut items: Vec<Item<'c>> = on_kit
        .keys()
        .filter_map(|id| entries.get(id))
        .map(|entry| Item {
            entry,
            starts: lock
                .client
                .platforms
                .iter()
                .map(|platform| (*platform, present.start(catalog, entry, *platform)))
                .collect(),
        })
        .collect();
    items.sort_by(|a, b| (a.entry.slot, &a.entry.id).cmp(&(b.entry.slot, &b.entry.id)));
    items
}

/// `start/<platform>/<slot>-<entry>.(sh|cmd)` and its text, for each startable entry and
/// platform. Entry ids that are not plain names get no script.
pub(super) fn scripts(items: &[Item]) -> Vec<(String, String)> {
    items
        .iter()
        .filter(|item| item.entry.slot != Slot::Runner && is_plain_id(&item.entry.id))
        .flat_map(|item| {
            item.launchable().map(|(platform, _)| {
                let entry = item.entry;
                let name = format!("{}-{}", entry.slot.as_str(), entry.id);
                let bin = binary_path(platform);
                if platform == Platform::WindowsX64 {
                    let bin = bin.replace('/', "\\");
                    let text = format!(
                        "@echo off\r\n\
                         rem Starts {id} on {platform}. svalbard sync rewrites this file.\r\n\
                         \"%~dp0..\\..\\{bin}\" launch --kit \"%~dp0..\\..\" {id} -- %*\r\n",
                        id = entry.id,
                        platform = platform_name(platform),
                    );
                    (script_path(platform, &name, "cmd"), text)
                } else {
                    let text = format!(
                        "#!/bin/sh\n\
                         # Starts {id} on {platform}. svalbard sync rewrites this file.\n\
                         kit=\"$(cd \"$(dirname \"$0\")/../..\" && pwd)\"\n\
                         exec \"$kit/{bin}\" launch --kit \"$kit\" {id} -- \"$@\"\n",
                        id = entry.id,
                        platform = platform_name(platform),
                    );
                    (script_path(platform, &name, "sh"), text)
                }
            })
        })
        .collect()
}

/// Writes `scripts`, marks the shell scripts executable where the file system allows, and
/// removes scripts in `start/` that no longer apply. Other files there stay.
pub(super) fn write_scripts(kit: &Path, scripts: &[(String, String)]) -> IoResult<()> {
    for (path, text) in scripts {
        let full = kit.join(path);
        write_atomic(&full, text.as_bytes()).map_err(|e| (full.clone(), e))?;
        #[cfg(unix)]
        if path.ends_with(".sh") {
            use std::os::unix::fs::PermissionsExt;
            // exFAT and FAT have no exec bit, and the scripts run through `sh` there too.
            let _ = std::fs::set_permissions(&full, std::fs::Permissions::from_mode(0o755));
        }
    }

    let keep: HashSet<PathBuf> = scripts.iter().map(|(path, _)| kit.join(path)).collect();
    let start = kit.join("start");
    let Ok(platforms) = std::fs::read_dir(&start) else {
        return Ok(());
    };
    for platform in platforms.flatten().map(|entry| entry.path()) {
        let Ok(files) = std::fs::read_dir(&platform) else {
            continue;
        };
        for file in files.flatten().map(|entry| entry.path()) {
            let script = file
                .extension()
                .is_some_and(|ext| ext == "sh" || ext == "cmd");
            if script && !keep.contains(&file) {
                std::fs::remove_file(&file).map_err(|e| (file.clone(), e))?;
            }
        }
        // Only succeeds once the directory is empty.
        let _ = std::fs::remove_dir(&platform);
    }
    let _ = std::fs::remove_dir(&start);
    Ok(())
}

/// `START.html`: every entry on the kit by slot with its summary, how to start it on each
/// kit platform, the runner it uses and its license note. One file, no external resources.
pub(super) fn page(items: &[Item], lock: &Lock, on_kit: &BTreeMap<&str, Vec<&str>>) -> String {
    let mut html = String::from(HEAD);
    let _ = writeln!(html, "<h1>SvalbardDB offline kit</h1>");
    let _ = writeln!(
        html,
        "<p>Everything here runs from this drive without internet. Open a terminal in the kit \
         folder and run the command for your computer, or run the entry's script in \
         <code>start/</code>. The first start of a runner unpacks it on your computer, which \
         takes a moment.</p>"
    );

    let mut slot = None;
    for item in items {
        let entry = item.entry;
        if slot != Some(entry.slot) {
            slot = Some(entry.slot);
            let _ = writeln!(html, "<h2>{}</h2>", slot_title(entry.slot));
        }
        let _ = writeln!(html, "<section id=\"{}\">", esc(&entry.id));
        let _ = writeln!(
            html,
            "<h3>{} <span class=\"muted\">{}</span></h3>",
            esc(&entry.name),
            esc(&entry.id)
        );
        let _ = writeln!(html, "<p>{}</p>", esc(&entry.summary));
        if entry.slot == Slot::Runner {
            let _ = writeln!(
                html,
                "<p class=\"muted\">Starts with the entries that use it.</p>"
            );
        } else {
            starts(&mut html, item);
        }
        license(&mut html, entry, on_kit.get(entry.id.as_str()));
        let _ = writeln!(html, "</section>");
    }

    let _ = writeln!(
        html,
        "<p class=\"muted footer\">Catalog revision {}, kit updated {}. Check every file \
         with <code>svalbard verify</code>.</p>",
        esc(&lock.catalog.revision),
        lock.updated_at
    );
    html.push_str("</main>\n</body>\n</html>\n");
    html
}

fn starts(html: &mut String, item: &Item) {
    let _ = writeln!(
        html,
        "<div class=\"table\"><table>\n\
         <thead><tr><th>Computer</th><th>Start from the kit folder</th><th>Runs with</th></tr></thead>\n\
         <tbody>"
    );
    for (platform, start) in &item.starts {
        let (how, runner) = match start {
            Some(start) if !start.build.launch.is_empty() => {
                let mut how = format!("<code>{}</code>", esc(&command(*platform, item)));
                if is_plain_id(&item.entry.id) {
                    let ext = if *platform == Platform::WindowsX64 {
                        "cmd"
                    } else {
                        "sh"
                    };
                    let name = format!("{}-{}", item.entry.slot.as_str(), item.entry.id);
                    let path = script_path(*platform, &name, ext);
                    let _ = write!(
                        how,
                        "<br><span class=\"muted\">or <a href=\"{}\">{}</a></span>",
                        href(&path),
                        esc(&path)
                    );
                }
                (how, runner_label(start))
            }
            Some(start) => {
                let dir = variant_dir(
                    start.entry.slot,
                    &start.entry.id,
                    &start.variant.id,
                    Some(*platform),
                );
                let files: Vec<String> = start
                    .build
                    .files
                    .iter()
                    .map(|file| {
                        let path = format!("{dir}/{}", file.path);
                        format!("<a href=\"{}\">{}</a>", href(&path), esc(&path))
                    })
                    .collect();
                (
                    format!("No launch command, open the files: {}", files.join(", ")),
                    runner_label(start),
                )
            }
            None => (
                "Not on this kit for this computer".to_owned(),
                "&ndash;".to_owned(),
            ),
        };
        let _ = writeln!(
            html,
            "<tr><td>{}</td><td>{how}</td><td>{runner}</td></tr>",
            platform_name(*platform)
        );
    }
    let _ = writeln!(html, "</tbody></table></div>");
}

fn license(html: &mut String, entry: &Entry, paths: Option<&Vec<&str>>) {
    let note = format!("LICENSES/{}.txt", entry.id);
    let mut links = vec![format!("<a href=\"{}\">{}</a>", href(&note), esc(&note))];
    links.extend(
        license_files(paths.map_or(&[][..], Vec::as_slice))
            .into_iter()
            .map(|path| format!("<a href=\"{}\">{}</a>", href(path), esc(path))),
    );
    let _ = writeln!(
        html,
        "<p class=\"license\">License <a href=\"{}\">{}</a>. On this kit: {}</p>",
        esc(&entry.license_url),
        esc(&entry.license),
        links.join(", ")
    );
}

/// The `svalbard launch` command for a platform, run from the kit folder.
fn command(platform: Platform, item: &Item) -> String {
    let bin = binary_path(platform);
    if platform == Platform::WindowsX64 {
        format!("{} launch {}", bin.replace('/', "\\"), item.entry.id)
    } else {
        format!("./{bin} launch {}", item.entry.id)
    }
}

/// The variant's label, which names the runner, or the runner's name and version.
fn runner_label(start: &Start) -> String {
    match &start.variant.label {
        Some(label) => esc(label),
        None => format!("{} {}", esc(&start.entry.name), esc(&start.variant.id)),
    }
}

fn script_path(platform: Platform, name: &str, ext: &str) -> String {
    format!("start/{}/{name}.{ext}", platform.as_str())
}

/// Ids that are safe as a file name and as a shell and `cmd` argument.
fn is_plain_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

fn slot_title(slot: Slot) -> &'static str {
    match slot {
        Slot::Chat => "Chat",
        Slot::ChatUncensored => "Uncensored chat",
        Slot::Image => "Images",
        Slot::Video => "Video",
        Slot::Stt => "Speech to text",
        Slot::Tts => "Text to speech",
        Slot::Music => "Music",
        Slot::Library => "Library",
        Slot::Tool => "Tools",
        Slot::Runner => "Runners",
    }
}

/// Escapes text for HTML content and quoted attributes.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A kit-relative path as a link target: percent-encoded, `/` kept.
fn href(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

const HEAD: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>SvalbardDB kit</title>
<style>
:root {
  color-scheme: light dark;
  --bg: #ffffff; --fg: #1d2125; --muted: #5b6670; --line: #d5dae0; --code: #f1f3f5; --link: #0a5bb5;
}
@media (prefers-color-scheme: dark) {
  :root { --bg: #15181b; --fg: #e4e7ea; --muted: #9aa5b0; --line: #30363d; --code: #23282d; --link: #7cb7ff; }
}
body { margin: 0; background: var(--bg); color: var(--fg); font: 16px/1.55 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; }
main { max-width: 56rem; margin: 0 auto; padding: 2rem 1rem 4rem; }
h1 { font-size: 1.75rem; margin: 0 0 .5rem; }
h2 { font-size: 1.3rem; margin: 2.5rem 0 .5rem; padding-bottom: .3rem; border-bottom: 1px solid var(--line); }
h3 { font-size: 1.05rem; margin: 1.5rem 0 .2rem; }
p { margin: .2rem 0 .6rem; }
a { color: var(--link); overflow-wrap: anywhere; }
code { font: .9em ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; background: var(--code); padding: .1em .35em; border-radius: 4px; overflow-wrap: anywhere; }
.table { overflow-x: auto; }
table { width: 100%; border-collapse: collapse; margin: .4rem 0 .6rem; }
th, td { text-align: left; vertical-align: top; padding: .45rem .5rem; border-top: 1px solid var(--line); }
th { font-weight: 600; font-size: .9rem; color: var(--muted); }
.muted { color: var(--muted); font-size: .9rem; font-weight: normal; }
.license { font-size: .9rem; }
.footer { margin-top: 3rem; }
</style>
</head>
<body>
<main>
"#;
