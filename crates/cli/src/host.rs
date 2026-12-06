//! `svalbard host`: the current machine as a host profile, catalog templates and storage targets.

use std::path::PathBuf;

use anyhow::Context;
use serde::de::DeserializeOwned;
use svalbard_core::host::{self, Detection, Overrides, Vram};
use svalbard_core::storage;
use svalbard_schema::{Catalog, CatalogProfile, Gpu, HostProfile, Platform};

/// Show this machine as a host profile, the catalog templates and the storage targets.
#[derive(clap::Args)]
pub struct Args {
    /// Print only the host profile as JSON.
    #[arg(long)]
    json: bool,
    /// Compiled catalog JSON to read templates from.
    #[arg(long, value_name = "FILE")]
    catalog: Option<PathBuf>,
    /// Use a catalog template instead of this machine (needs --catalog).
    #[arg(long, value_name = "ID", requires = "catalog")]
    template: Option<String>,
    /// Profile id. Default: the host name.
    #[arg(long)]
    id: Option<String>,
    /// Profile label. Default: the host name.
    #[arg(long)]
    label: Option<String>,
    /// macos-arm64, windows-x64, linux-x64 or linux-arm64.
    #[arg(long, value_parser = kebab::<Platform>)]
    platform: Option<Platform>,
    /// System RAM in GB.
    #[arg(long, value_name = "GB")]
    ram_gb: Option<u32>,
    /// Dedicated GPU memory in GB, 0 for none.
    #[arg(long, value_name = "GB")]
    vram_gb: Option<u32>,
    /// Unified memory in GB, 0 for none.
    #[arg(long, value_name = "GB")]
    unified_gb: Option<u32>,
    /// apple, nvidia, amd, intel or none.
    #[arg(long, value_parser = kebab::<Gpu>)]
    gpu: Option<Gpu>,
}

/// Parses a flag value with the schema's serde names, so flags and JSON spell values alike.
pub(crate) fn kebab<T: DeserializeOwned>(value: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(value.to_owned()))
        .map_err(|_| format!("unknown value `{value}`"))
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    let catalog = args.catalog.as_deref().map(read_catalog).transpose()?;
    let templates = catalog
        .as_ref()
        .map_or(&[][..], |catalog| &catalog.profiles);
    let template = args
        .template
        .as_deref()
        .map(|id| host::template(templates, id))
        .transpose()?;
    let detection = host::detect();
    let overrides = Overrides {
        id: args.id.clone(),
        label: args.label.clone(),
        platform: args.platform,
        ram_gb: args.ram_gb,
        vram_gb: args.vram_gb,
        unified_gb: args.unified_gb,
        gpu: args.gpu,
    };
    let profile = host::resolve(&detection, template, &overrides);

    if args.json {
        let profile = profile?;
        println!("{}", serde_json::to_string_pretty(&profile)?);
        return Ok(());
    }

    print_detection(&detection);
    println!();
    match &profile {
        Ok(profile) => print_profile(profile, templates, args.catalog.is_some()),
        Err(error) => println!("Profile\n  {error}"),
    }
    println!();
    print_templates(templates, args.catalog.is_some());
    println!();
    print_volumes(&storage::volumes().context("listing volumes")?);
    Ok(())
}

pub(crate) fn read_catalog(path: &std::path::Path) -> anyhow::Result<Catalog> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))
}

fn print_detection(detection: &Detection) {
    println!("This machine");
    row("host", detection.hostname.as_deref().unwrap_or("unknown"));
    let platform = detection.platform.map_or_else(
        || format!("unsupported ({} {})", detection.os, detection.arch),
        |platform| kebab_name(&platform),
    );
    row("platform", &platform);
    row("ram", &gb(detection.ram_gb));
    row(
        "gpu",
        &detection
            .gpu
            .map_or("unknown".into(), |gpu| kebab_name(&gpu)),
    );
    let vram = match detection.vram {
        Vram::None => "none".to_owned(),
        Vram::Gb(size) => format!("{size} GB"),
        Vram::Unknown => "unknown".to_owned(),
    };
    row("vram", &vram);
    row(
        "unified",
        &detection
            .unified_gb()
            .map_or("none".into(), |size| format!("{size} GB")),
    );
}

fn print_profile(profile: &HostProfile, templates: &[CatalogProfile], has_catalog: bool) {
    let source = profile
        .template
        .as_deref()
        .map_or("detected".to_owned(), |id| format!("template {id}"));
    println!("Profile ({source})");
    row("id", &profile.id);
    row("label", &profile.label);
    row("platform", &kebab_name(&profile.platform));
    row("ram", &format!("{} GB", profile.ram_gb));
    row("gpu", &kebab_name(&profile.gpu));
    row("vram", &gb_or_none(profile.vram_gb));
    row("unified", &gb_or_none(profile.unified_gb));
    if profile.template.is_none() && has_catalog {
        let nearest = host::nearest_template(profile, templates)
            .map_or("none on this platform".to_owned(), |template| {
                format!("{} ({})", template.id, template.label)
            });
        row("nearest", &nearest);
    }
}

fn print_templates(templates: &[CatalogProfile], has_catalog: bool) {
    println!("Templates");
    if !has_catalog {
        println!("  pass --catalog <FILE> to list them");
    }
    for template in templates {
        println!(
            "  {:<14} {:<12} {:>6} RAM  {:>6} VRAM  {:>6} unified  {}",
            template.id,
            kebab_name(&template.platform),
            format!("{} GB", template.ram_gb),
            gb_or_none(template.vram_gb),
            gb_or_none(template.unified_gb),
            template.label,
        );
    }
}

fn print_volumes(volumes: &[storage::Volume]) {
    println!("Storage targets");
    if volumes.is_empty() {
        println!("  none found");
    }
    for volume in volumes {
        println!(
            "  {:<24} {:>9} free of {:>9}  {:<6} {}{}",
            volume.mount_point.display(),
            bytes(volume.free_bytes),
            bytes(volume.capacity_bytes),
            volume.file_system,
            volume.name,
            if volume.removable { "  removable" } else { "" },
        );
    }
}

fn row(name: &str, value: &str) {
    println!("  {name:<9} {value}");
}

fn gb(size: Option<u32>) -> String {
    size.map_or("unknown".to_owned(), |size| format!("{size} GB"))
}

fn gb_or_none(size: Option<u32>) -> String {
    size.map_or("none".to_owned(), |size| format!("{size} GB"))
}

/// Decimal units, the way drive capacities are sold.
fn bytes(size: u64) -> String {
    format!("{:.1} GB", size as f64 / 1e9)
}

/// The serde name of a schema enum, such as `macos-arm64`.
pub(crate) fn kebab_name<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}
