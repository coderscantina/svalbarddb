//! `svalbard activate`, `deactivate` and `license`: Pro licenses on this machine and on kits.

use std::path::PathBuf;

use anyhow::{Context, bail};
use svalbard_core::license::{self, Access, ActiveDevices, Api, DEFAULT_API_URL, Error, Freed};
use svalbard_core::{catalog, host, trust};
use svalbard_schema::{LicenseKey, Tier, Timestamp};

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

/// Free a device slot: this machine's, or a lost device's with --device.
#[derive(clap::Args)]
pub struct DeactivateArgs {
    /// The license key. Default: the key activated on this machine.
    #[arg(long)]
    key: Option<String>,
    /// Free this device instead of this machine. `svalbard activate` lists the ids when all
    /// slots are taken.
    #[arg(long, value_name = "ID")]
    device: Option<String>,
    /// Also remove the freed device's entitlement from this kit.
    #[arg(long, value_name = "DIR")]
    kit: Option<PathBuf>,
    /// Licensing API base URL.
    #[arg(long, value_name = "URL", default_value = DEFAULT_API_URL)]
    api: String,
}

/// Show whether Pro is active, from this machine or a kit. Works offline.
#[derive(clap::Args)]
pub struct StatusArgs {
    /// Also look for an entitlement on this kit.
    #[arg(long, value_name = "DIR")]
    kit: Option<PathBuf>,
}

pub fn status(args: &StatusArgs) -> anyhow::Result<()> {
    let kit = args.kit.as_deref();
    let config = license::config_dir()?;
    let ring = trust::key_ring();
    let now = Timestamp::now();
    // Only a catalog cached on the kit can say a license is revoked without the network.
    let cached = kit.and_then(|kit| catalog::cached(kit, Tier::Pro).ok());
    let revocations = cached.as_ref().map(|signed| &signed.catalog);
    let (state, entitlement) = match license::access(&config, kit, &ring, revocations, now)? {
        Access::Free => {
            println!("Pro is not active.");
            return Ok(());
        }
        Access::Pro(entitlement) => ("Pro is active", entitlement),
        Access::Revoked(entitlement) => ("Pro is not active, the license is revoked", entitlement),
    };
    let on_machine = matches!(
        license::access(&config, None, &ring, revocations, now),
        Ok(Access::Pro(found) | Access::Revoked(found)) if found == entitlement
    );
    let origin = if on_machine {
        "on this machine"
    } else {
        "from the kit"
    };
    println!("{state}, {origin}.");
    println!(
        "Device: {} ({})",
        entitlement.device_id, entitlement.device_label
    );
    Ok(())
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
        Err(Error::DeviceLimit { devices }) => {
            bail!("{}", device_limit_message(&key, &devices, &args.api))
        }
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

/// The active devices and how to free one, for `svalbard activate` and the wizard.
pub fn device_limit_message(key: &LicenseKey, devices: &ActiveDevices, api: &str) -> String {
    let labels = devices.labels();
    let count = labels.len();
    let ActiveDevices::Listed(devices) = devices else {
        return format!(
            "{key} is active on {count} devices: {}.\nRun `svalbard deactivate` on one of them, then activate again.",
            labels.join(", ")
        );
    };
    let mut message = format!("{key} is active on {count} devices:\n");
    for device in devices {
        message.push_str(&format!(
            "  {}  {}  {}\n",
            device.device_id,
            device.activated_at.strftime("%Y-%m-%d"),
            device.label
        ));
    }
    message.push_str(&format!(
        "Free one with its id, then activate again:\n  svalbard deactivate --device <ID> --key {key}"
    ));
    if api != DEFAULT_API_URL {
        message.push_str(&format!(" --api {api}"));
    }
    message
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
    let freed = license::deactivate(
        &api,
        &config,
        args.kit.as_deref(),
        key.as_ref(),
        args.device.as_deref(),
    )?;
    match (freed, &args.device) {
        (Freed::OtherDevice, Some(id)) => println!("Device {id} no longer holds a slot."),
        _ => println!("Deactivated this device. Its slot is free for another one."),
    }
    Ok(())
}
