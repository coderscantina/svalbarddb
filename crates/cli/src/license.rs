//! `svalbard activate` and `svalbard deactivate`: Pro licenses on this machine.

use std::path::PathBuf;

use anyhow::{Context, bail};
use svalbard_core::license::{self, Api, DEFAULT_API_URL, Error};
use svalbard_core::{host, trust};
use svalbard_schema::{LicenseKey, Timestamp};

/// Activate a Pro license key on this machine, up to 5 devices per key.
#[derive(clap::Args)]
pub struct ActivateArgs {
    /// The license key, SVAL-XXXX-XXXX-XXXX.
    key: String,
    /// Name for this device in the device list. Default: the host name.
    #[arg(long)]
    label: Option<String>,
    /// Also store the entitlement on this kit, so it carries Pro access to other machines.
    #[arg(long, value_name = "DIR")]
    kit: Option<PathBuf>,
    /// Licensing API base URL.
    #[arg(long, value_name = "URL", default_value = DEFAULT_API_URL)]
    api: String,
}

/// Free this machine's device slot and remove its entitlement.
#[derive(clap::Args)]
pub struct DeactivateArgs {
    /// The license key. Default: the key activated on this machine.
    #[arg(long)]
    key: Option<String>,
    /// Also remove this machine's entitlement from this kit.
    #[arg(long, value_name = "DIR")]
    kit: Option<PathBuf>,
    /// Licensing API base URL.
    #[arg(long, value_name = "URL", default_value = DEFAULT_API_URL)]
    api: String,
}

pub fn activate(args: &ActivateArgs) -> anyhow::Result<()> {
    let key = LicenseKey::parse(&args.key).context("check the license key for typos")?;
    if let Some(kit) = &args.kit
        && !kit.is_dir()
    {
        bail!("kit {} is not a directory", kit.display());
    }
    let label = args
        .label
        .clone()
        .unwrap_or_else(|| license::default_device_label(host::detect().hostname.as_deref()));
    let config = license::config_dir()?;
    let api = Api::new(&args.api)?;

    let entitlement = match license::activate(
        &api,
        &config,
        args.kit.as_deref(),
        &key,
        &label,
        &trust::key_ring(),
        Timestamp::now(),
    ) {
        Err(Error::DeviceLimit { active_devices }) => bail!(
            "{key} is active on {} devices: {}.\nRun `svalbard deactivate` on one of them, then activate again.",
            active_devices.len(),
            active_devices.join(", ")
        ),
        result => result?,
    };
    println!("Activated Pro on {}.", entitlement.device_label);
    println!("Entitlement saved in {}", config.display());
    if let Some(kit) = &args.kit {
        println!(
            "            and at {}",
            license::kit_token_path(kit).display()
        );
    }
    Ok(())
}

pub fn deactivate(args: &DeactivateArgs) -> anyhow::Result<()> {
    let key = args
        .key
        .as_deref()
        .map(LicenseKey::parse)
        .transpose()
        .context("check the license key for typos")?;
    let config = license::config_dir()?;
    let api = Api::new(&args.api)?;
    license::deactivate(&api, &config, args.kit.as_deref(), key.as_ref())?;
    println!("Deactivated this device. Its slot is free for another one.");
    Ok(())
}
