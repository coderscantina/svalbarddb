//! `svalbard plan`: which variant each profile gets, what the kit holds and what does not fit.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use svalbard_core::host::{self, Overrides};
use svalbard_core::license::{self, Access, DEFAULT_API_URL};
use svalbard_core::plan::{self, Hidden, Input, Item, Outcome, Pick, Plan, Suggestion, Unpinned};
use svalbard_core::{catalog, storage, trust, update};
use svalbard_schema::{Catalog, HostProfile, Platform, Selection, Slot, Storage, Tier, Timestamp};

use crate::host::{kebab, kebab_name, read_catalog};
use crate::sync::reqwest_client;

/// Plan a kit: pick a variant per profile for each entry and check that it fits the drive.
#[derive(clap::Args)]
#[command(group = clap::ArgGroup::new("drive").required(true))]
pub struct Args {
    /// Catalog entry ids to put on the kit. `ENTRY:VARIANT` pins a variant: profiles it fits
    /// get it, the others their best fitting one.
    #[arg(required = true, value_name = "ENTRY")]
    entries: Vec<String>,
    /// Signed catalog JSON with its `.sig` next to it, such as a kit's
    /// `.svalbard/catalog-free.json`.
    #[arg(long, value_name = "FILE", conflicts_with = "catalog_url")]
    catalog: Option<PathBuf>,
    /// Signed catalog to download and verify. Without this or `--catalog`: the free
    /// catalog, or with a Pro license on this machine or `--target` the Pro catalog the
    /// licensing API hands out.
    #[arg(long, value_name = "URL")]
    catalog_url: Option<String>,
    /// Licensing API base URL.
    #[arg(long, value_name = "URL", default_value = DEFAULT_API_URL)]
    api: String,
    /// Host profile JSON, as `svalbard host --json` writes it. Repeatable.
    #[arg(long, value_name = "FILE")]
    profile: Vec<PathBuf>,
    /// Catalog template to plan for. Repeatable. Without profiles or templates the kit
    /// plans for this machine.
    #[arg(long, value_name = "ID")]
    template: Vec<String>,
    /// Another platform to carry runners and svalbard builds for. Repeatable.
    #[arg(long, value_name = "PLATFORM", value_parser = kebab::<Platform>)]
    extra_platform: Vec<Platform>,
    /// Drive capacity, such as 1TB, 500GB or a byte count.
    #[arg(long, value_name = "SIZE", value_parser = size, group = "drive")]
    capacity: Option<u64>,
    /// Mounted drive to plan for; its capacity is used.
    #[arg(long, value_name = "PATH", group = "drive")]
    target: Option<PathBuf>,
    /// Space kept free for runner caches and user data. Default: 2% of capacity.
    #[arg(long, value_name = "SIZE", value_parser = size)]
    reserve: Option<u64>,
    /// Kit language, such as de. Repeatable. Default: the locale's language and en.
    #[arg(long, value_name = "LANG")]
    lang: Vec<String>,
    /// Fail when the plan places an entry that is not redistributable. For prebuilt drives
    /// we copy ourselves ([0004](../decisions/0004-no-mirror.md)).
    #[arg(long)]
    redistributable_only: bool,
    /// Print the plan as a new kit's svalbard.lock.json.
    #[arg(long)]
    json: bool,
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    let (catalog, source) = load_catalog(args)?;
    let profiles = profiles(args, &catalog)?;
    let selection = args
        .entries
        .iter()
        .map(|arg| {
            let (id, variant) = match arg.split_once(':') {
                Some((id, variant)) => (id, Some(variant)),
                None => (arg.as_str(), None),
            };
            let entry = catalog
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .with_context(|| format!("no entry `{id}` in {source}"))?;
            if let Some(variant) = variant
                && !entry.variants.contains(variant)
            {
                bail!("no variant `{variant}` of `{id}` in {source}");
            }
            Ok(Selection {
                slot: entry.slot,
                entry: id.to_owned(),
                variant: variant.map(str::to_owned),
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let capacity_bytes = match (args.capacity, &args.target) {
        (Some(capacity), _) => capacity,
        (None, Some(target)) => drive_capacity(target)?,
        (None, None) => unreachable!("clap requires --capacity or --target"),
    };
    let languages = if args.lang.is_empty() {
        default_languages()
    } else {
        args.lang.clone()
    };
    let input = Input {
        catalog: &catalog,
        profiles: &profiles,
        extra_platforms: &args.extra_platform,
        storage: Storage {
            capacity_bytes,
            reserve_bytes: args.reserve.unwrap_or(capacity_bytes / 50),
        },
        selection: &selection,
        languages: &languages,
        pro: has_pro(&license::config_dir()?, &catalog, args.target.as_deref())?,
        client_build_bytes: std::env::current_exe()
            .and_then(std::fs::metadata)
            .map_or(0, |meta| meta.len()),
    };
    let plan = plan::plan(&input);
    if args.redistributable_only {
        refuse_non_redistributable(&plan, &catalog)?;
    }

    if args.json {
        let lock = plan.lock(
            &input,
            kit_id(),
            Timestamp::now(),
            env!("CARGO_PKG_VERSION").to_owned(),
        );
        println!("{}", serde_json::to_string_pretty(&lock)?);
        for line in problems(&plan) {
            eprintln!("{line}");
        }
    } else {
        print_plan(&plan, &input);
    }
    let missing = plan.items.iter().filter(|item| !is_placed(item)).count();
    if missing > 0 {
        bail!(
            "{missing} of {} selected entries are not on the kit",
            plan.items.len()
        );
    }
    Ok(())
}

/// Fails naming every entry on the plan, selected or added as a runner, that the catalog
/// does not mark redistributable. The `chat-uncensored` slot never ships on prebuilt drives
/// ([0011](../decisions/0011-uncensored-slot.md)), even if an entry in it were marked so.
fn refuse_non_redistributable(plan: &Plan, catalog: &Catalog) -> anyhow::Result<()> {
    let mut ids: Vec<&str> = Vec::new();
    for file in &plan.files {
        let blocked = catalog.entries.iter().any(|entry| {
            entry.id == file.entry && (!entry.redistributable || entry.slot == Slot::ChatUncensored)
        });
        if blocked && !ids.contains(&file.entry.as_str()) {
            ids.push(&file.entry);
        }
    }
    if ids.is_empty() {
        return Ok(());
    }
    bail!(
        "not redistributable, so not allowed on a prebuilt drive: {}",
        ids.join(", ")
    )
}

/// The catalog to plan from, and its name for error messages.
fn load_catalog(args: &Args) -> anyhow::Result<(Catalog, String)> {
    if let Some(path) = &args.catalog {
        return Ok((read_catalog(path)?, path.display().to_string()));
    }
    let runtime = tokio::runtime::Runtime::new().context("starting the async runtime")?;
    let client = reqwest_client()?;
    if let Some(url) = &args.catalog_url {
        let signed = runtime.block_on(catalog::fetch(&client, url))?;
        return Ok((signed.catalog, url.clone()));
    }
    let config_dir = license::config_dir()?;
    let target = args.target.as_deref();
    let token = license::pro_token(&config_dir, target, &trust::key_ring(), Timestamp::now())?;
    let (tier, name) = match token {
        Some(_) => (Tier::Pro, "the Pro catalog"),
        None => (Tier::Free, "the free catalog"),
    };
    let source = update::Source {
        catalog_url: None,
        api_url: &args.api,
        config_dir: &config_dir,
    };
    // Without a target there is no kit, only this machine's entitlement.
    let kit = target.unwrap_or(&config_dir);
    let signed = runtime.block_on(update::fetch_catalog(&client, kit, tier, &source))?;
    Ok((signed.catalog, name.to_owned()))
}

fn profiles(args: &Args, catalog: &Catalog) -> anyhow::Result<Vec<HostProfile>> {
    let mut profiles = args
        .profile
        .iter()
        .map(|path| {
            let bytes =
                std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))
        })
        .collect::<anyhow::Result<Vec<HostProfile>>>()?;
    let detection = host::detect();
    for id in &args.template {
        let template = host::template(&catalog.profiles, id)?;
        profiles.push(host::resolve(
            &detection,
            Some(template),
            &Overrides::default(),
        )?);
    }
    if profiles.is_empty() {
        profiles.push(host::resolve(&detection, None, &Overrides::default())?);
    }
    if let Some(id) = shared_id(&profiles) {
        bail!("two profiles share the id `{id}`");
    }
    Ok(profiles)
}

/// The first profile id that two profiles share.
pub(crate) fn shared_id(profiles: &[HostProfile]) -> Option<&str> {
    profiles.iter().enumerate().find_map(|(n, profile)| {
        profiles[..n]
            .iter()
            .any(|other| other.id == profile.id)
            .then_some(profile.id.as_str())
    })
}

/// Whether the entitlement in `config` or on the kit unlocks Pro entries.
pub(crate) fn has_pro(
    config: &Path,
    catalog: &Catalog,
    kit: Option<&Path>,
) -> anyhow::Result<bool> {
    let access = license::access(
        config,
        kit,
        &trust::key_ring(),
        Some(catalog),
        Timestamp::now(),
    )?;
    Ok(matches!(access, Access::Pro(_)))
}

/// The capacity of the mounted volume that holds `target`. On macOS the read-only system
/// volume is mounted at `/`, so paths on the startup disk belong to its `Data` volume.
pub(crate) fn drive_capacity(target: &Path) -> anyhow::Result<u64> {
    let target = target
        .canonicalize()
        .with_context(|| format!("reading {}", target.display()))?;
    let volumes = storage::volumes().context("listing volumes")?;
    volumes
        .iter()
        .filter(|volume| target.starts_with(&volume.mount_point))
        .max_by_key(|volume| volume.mount_point.as_os_str().len())
        .or_else(|| {
            volumes
                .iter()
                .find(|volume| volume.mount_point == Path::new("/System/Volumes/Data"))
        })
        .map(|volume| volume.capacity_bytes)
        .with_context(|| format!("no writable volume holds {}", target.display()))
}

/// The locale's language plus English.
pub(crate) fn default_languages() -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty());
    let mut languages: Vec<String> = locale
        .as_deref()
        .and_then(|locale| locale.split(['_', '.', '-']).next())
        .filter(|lang| lang.len() == 2 && lang.chars().all(|c| c.is_ascii_lowercase()))
        .map(str::to_owned)
        .into_iter()
        .collect();
    if !languages.iter().any(|lang| lang == "en") {
        languages.push("en".to_owned());
    }
    languages
}

/// A random version 4 UUID.
pub(crate) fn kit_id() -> String {
    let mut bytes: [u8; 16] = rand::random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// A byte count with an optional decimal unit: B, KB, MB, GB or TB.
pub(crate) fn size(value: &str) -> Result<u64, String> {
    let value = value.trim();
    let split = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let scale: f64 = match unit.trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        other => return Err(format!("unknown unit `{other}`, use B, KB, MB, GB or TB")),
    };
    let number: f64 = number
        .parse()
        .map_err(|_| format!("`{value}` is not a size"))?;
    Ok((number * scale).round() as u64)
}

fn print_plan(plan: &Plan, input: &Input) {
    let platforms: Vec<String> = plan.platforms.iter().map(kebab_name).collect();
    println!(
        "Kit for {} on {}",
        count(input.profiles.len(), "profile"),
        platforms.join(", ")
    );
    println!();

    let mut rows = vec![
        std::iter::once("slot".to_owned())
            .chain(std::iter::once("entry".to_owned()))
            .chain(input.profiles.iter().map(|profile| profile.id.clone()))
            .chain(std::iter::once("adds".to_owned()))
            .collect::<Vec<_>>(),
    ];
    for item in &plan.items {
        let adds = match &item.outcome {
            Outcome::Placed { bytes } => bytes_text(*bytes),
            Outcome::TooBig { .. } => "does not fit".to_owned(),
            Outcome::NoFit => "no fit".to_owned(),
            Outcome::Hidden(_) => "not offered".to_owned(),
        };
        let cells = input.profiles.iter().map(|profile| {
            item.picks
                .iter()
                .find(|pick| pick.profile == profile.id)
                .map_or("-".to_owned(), pick_text)
        });
        rows.push(
            [
                kebab_name(&item.selection.slot),
                item.selection.entry.clone(),
            ]
            .into_iter()
            .chain(cells)
            .chain(std::iter::once(adds))
            .collect(),
        );
    }
    let mut svalbard = vec!["svalbard".to_owned(), count(plan.platforms.len(), "build")];
    svalbard.extend(input.profiles.iter().map(|_| String::new()));
    svalbard.push(bytes_text(plan.client_bytes));
    rows.push(svalbard);
    print_table(&rows);

    println!();
    println!(
        "Uses {} of {} ({} drive, {} reserved)",
        bytes_text(plan.used_bytes()),
        bytes_text(plan.budget_bytes),
        bytes_text(input.storage.capacity_bytes),
        bytes_text(input.storage.reserve_bytes),
    );
    let problems = problems(plan);
    if !problems.is_empty() {
        println!();
        for line in problems {
            println!("{line}");
        }
    }
}

/// What did not make it onto the kit, and what would help.
pub(crate) fn problems(plan: &Plan) -> Vec<String> {
    let mut lines = Vec::new();
    let too_big = plan
        .items
        .iter()
        .filter(|item| matches!(item.outcome, Outcome::TooBig { .. }));
    for item in too_big {
        if lines.is_empty() {
            lines.push("Does not fit".to_owned());
        }
        lines.extend(item_problems(item));
    }
    if !lines.is_empty()
        && let Some(capacity) = plan.needed_capacity_bytes
    {
        lines.push(format!(
            "  A {} drive holds all of it.",
            bytes_text(capacity)
        ));
    }

    let unpinned: Vec<String> = plan.items.iter().filter_map(unpinned_text).collect();
    if !unpinned.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("Pinned variant not used".to_owned());
        lines.extend(unpinned.iter().map(|line| format!("  {line}")));
    }

    let left_out: Vec<String> = plan
        .items
        .iter()
        .filter(|item| matches!(item.outcome, Outcome::NoFit | Outcome::Hidden(_)))
        .flat_map(item_problems)
        .collect();
    if !left_out.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("Not on the kit".to_owned());
        lines.extend(left_out);
    }
    lines
}

/// Why one item is not on the kit and what would help, indented as [`problems`] lists it.
/// Empty for a placed item.
pub(crate) fn item_problems(item: &Item) -> Vec<String> {
    let reason = match &item.outcome {
        Outcome::Placed { .. } => return Vec::new(),
        Outcome::NoFit => "no variant fits any profile".to_owned(),
        Outcome::Hidden(hidden) => hidden_text(*hidden),
        Outcome::TooBig {
            bytes,
            available,
            suggestions,
        } => {
            let mut lines = vec![format!(
                "  {} needs {}, {} left: {} short",
                name(&item.selection),
                bytes_text(*bytes),
                bytes_text(*available),
                bytes_text(bytes - available),
            )];
            lines.extend(suggestions.iter().map(|suggestion| match suggestion {
                Suggestion::SmallerVariant { picks, bytes } => format!(
                    "    a smaller variant fits: {}, needs {}",
                    picks
                        .iter()
                        .filter_map(|pick| {
                            pick.variant
                                .as_ref()
                                .map(|variant| format!("{variant} on {}", pick.profile))
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                    bytes_text(*bytes),
                ),
                Suggestion::Drop { selection, frees } => format!(
                    "    dropping {} frees {}",
                    name(selection),
                    bytes_text(*frees)
                ),
            }));
            return lines;
        }
    };
    vec![format!("  {}: {reason}", name(&item.selection))]
}

/// Which profiles do not get the item's pinned variant, and why.
pub(crate) fn unpinned_text(item: &Item) -> Option<String> {
    let pin = item.selection.variant.as_deref()?;
    let entry = &item.selection.entry;
    Some(match item.unpinned.as_ref()? {
        Unpinned::Gone => format!("{entry}: {pin} is no longer in the catalog, using the best fit"),
        Unpinned::NoFit(profiles) => format!(
            "{entry}: {pin} does not fit {}, using the best fit there",
            profiles.join(", ")
        ),
    })
}

pub(crate) fn hidden_text(hidden: Hidden) -> String {
    match hidden {
        Hidden::Unknown => "not in the catalog".to_owned(),
        Hidden::WrongSlot(slot) => format!("the catalog lists it under {}", kebab_name(&slot)),
        Hidden::Runner => "a runner, it comes with the models that need it".to_owned(),
        Hidden::Deprecated => "deprecated, no longer offered for new kits".to_owned(),
        Hidden::Vanished => "gone upstream".to_owned(),
        Hidden::Pro => "needs Pro".to_owned(),
        Hidden::Language => "not in a kit language".to_owned(),
    }
}

pub(crate) fn is_placed(item: &Item) -> bool {
    matches!(item.outcome, Outcome::Placed { .. })
}

fn name(selection: &Selection) -> String {
    format!("{} {}", kebab_name(&selection.slot), selection.entry)
}

pub(crate) fn pick_text(pick: &Pick) -> String {
    match (&pick.variant, &pick.runner) {
        (Some(variant), Some(runner)) => format!("{variant} ({runner})"),
        (Some(variant), None) => variant.clone(),
        (None, _) => "-".to_owned(),
    }
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// Left-aligned columns, the last one right-aligned.
fn print_table(rows: &[Vec<String>]) {
    let columns = rows[0].len();
    let widths: Vec<usize> = (0..columns)
        .map(|column| rows.iter().map(|row| row[column].len()).max().unwrap_or(0))
        .collect();
    for row in rows {
        let mut line = String::from(" ");
        for (column, cell) in row.iter().enumerate() {
            let width = widths[column];
            if column + 1 == columns {
                line.push_str(&format!(" {cell:>width$}"));
            } else {
                line.push_str(&format!(" {cell:<width$}"));
            }
        }
        println!("{}", line.trim_end());
    }
}

/// Decimal units, the way drive capacities are sold.
pub(crate) fn bytes_text(size: u64) -> String {
    let units = [(1e12, "TB"), (1e9, "GB"), (1e6, "MB"), (1e3, "KB")];
    units
        .iter()
        .find(|(scale, _)| size as f64 >= *scale)
        .map_or(format!("{size} B"), |(scale, unit)| {
            format!("{:.1} {unit}", size as f64 / scale)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_take_decimal_units() {
        assert_eq!(size("1TB"), Ok(1_000_000_000_000));
        assert_eq!(size("1.5 GB"), Ok(1_500_000_000));
        assert_eq!(size("300000"), Ok(300_000));
        assert!(size("2 GiB").is_err());
        assert!(size("lots").is_err());
    }
}
