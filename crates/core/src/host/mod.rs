//! Host profiles: what the current machine is, which catalog template it is closest to, and
//! the profile a kit plans for once flags and templates are applied.
//!
//! Detection never guesses. A value the OS does not report stays unknown, and turning a
//! detection into a [`HostProfile`] fails until a flag or template supplies it.

mod detect;

use std::cmp::Reverse;

use svalbard_schema::{CatalogProfile, Gpu, HostProfile, Platform};

pub use detect::{detect, platform};

/// What the current machine reports. `None` means unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub hostname: Option<String>,
    /// `std::env::consts::OS`, shown when `platform` is unsupported.
    pub os: &'static str,
    pub arch: &'static str,
    pub platform: Option<Platform>,
    pub ram_gb: Option<u32>,
    pub gpu: Option<Gpu>,
    pub vram: Vram,
}

/// Dedicated GPU memory, which can be known to be absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vram {
    None,
    Gb(u32),
    Unknown,
}

impl Detection {
    /// Unified memory is the system RAM on Apple silicon and absent elsewhere.
    pub fn unified_gb(&self) -> Option<u32> {
        (self.gpu == Some(Gpu::Apple))
            .then_some(self.ram_gb)
            .flatten()
    }
}

/// Values given on the command line. They win over the template and the detection.
/// A memory size of `0` means none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrides {
    pub id: Option<String>,
    pub label: Option<String>,
    pub platform: Option<Platform>,
    pub ram_gb: Option<u32>,
    pub vram_gb: Option<u32>,
    pub unified_gb: Option<u32>,
    pub gpu: Option<Gpu>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("could not detect {}; pass {}", .0.join(", "), flags(.0))]
    Unknown(Vec<&'static str>),
    #[error("no template `{0}` in the catalog")]
    NoTemplate(String),
}

fn flags(fields: &[&'static str]) -> String {
    fields
        .iter()
        .map(|field| format!("--{}", field.replace('_', "-")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Builds the profile a kit plans for. With a template the machine's own values are ignored
/// and `template` names it; without one the profile describes the detected machine.
pub fn resolve(
    detection: &Detection,
    template: Option<&CatalogProfile>,
    overrides: &Overrides,
) -> Result<HostProfile, ProfileError> {
    let base = match template {
        Some(template) => Base {
            id: template.id.clone(),
            label: template.label.clone(),
            platform: Some(template.platform),
            ram_gb: Some(template.ram_gb),
            vram: template.vram_gb.map_or(Vram::None, Vram::Gb),
            unified_gb: template.unified_gb,
            gpu: Some(template.gpu),
        },
        None => Base {
            id: detection
                .hostname
                .as_deref()
                .map(slug)
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| "this-machine".to_owned()),
            label: detection
                .hostname
                .clone()
                .unwrap_or_else(|| "This machine".to_owned()),
            platform: detection.platform,
            ram_gb: detection.ram_gb,
            vram: detection.vram,
            unified_gb: detection.unified_gb(),
            gpu: detection.gpu,
        },
    };

    let platform = overrides.platform.or(base.platform);
    let ram_gb = overrides.ram_gb.or(base.ram_gb);
    let gpu = overrides.gpu.or(base.gpu);
    let vram = overrides.vram_gb.map_or(
        base.vram,
        |gb| if gb == 0 { Vram::None } else { Vram::Gb(gb) },
    );
    let unified_gb = overrides
        .unified_gb
        .map_or(base.unified_gb, |gb| (gb > 0).then_some(gb));

    let vram_gb = match vram {
        Vram::Gb(gb) => Some(Some(gb)),
        Vram::None => Some(None),
        Vram::Unknown => None,
    };
    let (Some(platform), Some(ram_gb), Some(gpu), Some(vram_gb)) = (platform, ram_gb, gpu, vram_gb)
    else {
        let missing = [
            ("platform", platform.is_none()),
            ("ram_gb", ram_gb.is_none()),
            ("gpu", gpu.is_none()),
            ("vram_gb", vram_gb.is_none()),
        ];
        return Err(ProfileError::Unknown(
            missing
                .into_iter()
                .filter_map(|(field, missing)| missing.then_some(field))
                .collect(),
        ));
    };

    Ok(HostProfile {
        id: overrides.id.clone().unwrap_or(base.id),
        template: template.map(|template| template.id.clone()),
        label: overrides.label.clone().unwrap_or(base.label),
        platform,
        ram_gb,
        vram_gb,
        unified_gb,
        gpu,
    })
}

struct Base {
    id: String,
    label: String,
    platform: Option<Platform>,
    ram_gb: Option<u32>,
    vram: Vram,
    unified_gb: Option<u32>,
    gpu: Option<Gpu>,
}

/// Looks a template up by id.
pub fn template<'a>(
    templates: &'a [CatalogProfile],
    id: &str,
) -> Result<&'a CatalogProfile, ProfileError> {
    templates
        .iter()
        .find(|template| template.id == id)
        .ok_or_else(|| ProfileError::NoTemplate(id.to_owned()))
}

/// The template closest to a machine, on the same platform only because runners differ per
/// platform. Ranked by matching GPU vendor, then by not asking for more memory than the
/// machine has (a bigger template plans models that do not fit), then by memory distance.
pub fn nearest_template<'a>(
    profile: &HostProfile,
    templates: &'a [CatalogProfile],
) -> Option<&'a CatalogProfile> {
    templates
        .iter()
        .filter(|template| template.platform == profile.platform)
        .min_by_key(|template| {
            let pairs = [
                (template.ram_gb, profile.ram_gb),
                (template.vram_gb.unwrap_or(0), profile.vram_gb.unwrap_or(0)),
                (
                    template.unified_gb.unwrap_or(0),
                    profile.unified_gb.unwrap_or(0),
                ),
            ];
            let fits = pairs.iter().all(|(want, have)| want <= have);
            let distance: u32 = pairs.iter().map(|(want, have)| want.abs_diff(*have)).sum();
            (
                Reverse(template.gpu == profile.gpu),
                Reverse(fits),
                distance,
            )
        })
}

/// Lowercase ASCII letters and digits joined by single dashes, for profile ids.
fn slug(name: &str) -> String {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac() -> Detection {
        Detection {
            hostname: Some("Mike's MacBook Pro.local".to_owned()),
            os: "macos",
            arch: "aarch64",
            platform: Some(Platform::MacosArm64),
            ram_gb: Some(24),
            gpu: Some(Gpu::Apple),
            vram: Vram::None,
        }
    }

    fn templates() -> Vec<CatalogProfile> {
        let profile = |id: &str, platform, ram_gb, vram_gb, unified_gb, gpu| CatalogProfile {
            id: id.to_owned(),
            label: id.to_owned(),
            platform,
            ram_gb,
            vram_gb,
            unified_gb,
            gpu,
        };
        vec![
            profile("m-16", Platform::MacosArm64, 16, None, Some(16), Gpu::Apple),
            profile("m-24", Platform::MacosArm64, 24, None, Some(24), Gpu::Apple),
            profile("m-64", Platform::MacosArm64, 64, None, Some(64), Gpu::Apple),
            profile(
                "rtx-16-32",
                Platform::WindowsX64,
                32,
                Some(16),
                None,
                Gpu::Nvidia,
            ),
            profile("cpu-32", Platform::WindowsX64, 32, None, None, Gpu::None),
        ]
    }

    #[test]
    fn detected_mac_becomes_a_profile() {
        let profile = resolve(&mac(), None, &Overrides::default()).unwrap();
        assert_eq!(
            profile,
            HostProfile {
                id: "mike-s-macbook-pro-local".to_owned(),
                template: None,
                label: "Mike's MacBook Pro.local".to_owned(),
                platform: Platform::MacosArm64,
                ram_gb: 24,
                vram_gb: None,
                unified_gb: Some(24),
                gpu: Gpu::Apple,
            }
        );
    }

    #[test]
    fn unknown_values_fail_and_name_their_flags() {
        let detection = Detection {
            platform: None,
            gpu: None,
            vram: Vram::Unknown,
            ..mac()
        };
        let error = resolve(&detection, None, &Overrides::default()).unwrap_err();
        assert_eq!(
            error.to_string(),
            "could not detect platform, gpu, vram_gb; pass --platform, --gpu, --vram-gb"
        );
    }

    #[test]
    fn flags_fill_unknown_values_and_win_over_detection() {
        let detection = Detection {
            gpu: Some(Gpu::Intel),
            vram: Vram::Unknown,
            platform: Some(Platform::LinuxX64),
            ..mac()
        };
        let overrides = Overrides {
            id: Some("lab".to_owned()),
            vram_gb: Some(0),
            ram_gb: Some(32),
            ..Overrides::default()
        };
        let profile = resolve(&detection, None, &overrides).unwrap();
        assert_eq!(profile.id, "lab");
        assert_eq!(profile.ram_gb, 32);
        assert_eq!(profile.vram_gb, None);
        assert_eq!(profile.unified_gb, None);
    }

    #[test]
    fn a_template_replaces_the_machine() {
        let templates = templates();
        let rtx = template(&templates, "rtx-16-32").unwrap();
        let overrides = Overrides {
            ram_gb: Some(64),
            ..Overrides::default()
        };
        let profile = resolve(&mac(), Some(rtx), &overrides).unwrap();
        assert_eq!(profile.template.as_deref(), Some("rtx-16-32"));
        assert_eq!(profile.platform, Platform::WindowsX64);
        assert_eq!((profile.ram_gb, profile.vram_gb), (64, Some(16)));
        assert_eq!(profile.unified_gb, None);
        assert!(template(&templates, "missing").is_err());
    }

    #[test]
    fn nearest_template_fits_the_machine_on_its_platform() {
        let templates = templates();
        let at = |ram_gb| {
            let detection = Detection {
                ram_gb: Some(ram_gb),
                ..mac()
            };
            let profile = resolve(&detection, None, &Overrides::default()).unwrap();
            nearest_template(&profile, &templates).map(|template| template.id.as_str())
        };
        assert_eq!(at(24), Some("m-24"));
        assert_eq!(at(36), Some("m-24"));
        assert_eq!(at(8), Some("m-16"));

        let linux = resolve(
            &Detection {
                platform: Some(Platform::LinuxX64),
                ..mac()
            },
            None,
            &Overrides::default(),
        )
        .unwrap();
        assert_eq!(nearest_template(&linux, &templates), None);
    }

    #[test]
    fn nearest_template_prefers_the_same_gpu_vendor() {
        let templates = templates();
        let pc = Detection {
            platform: Some(Platform::WindowsX64),
            ram_gb: Some(32),
            gpu: Some(Gpu::Nvidia),
            vram: Vram::Gb(12),
            ..mac()
        };
        let profile = resolve(&pc, None, &Overrides::default()).unwrap();
        let nearest = nearest_template(&profile, &templates).unwrap();
        assert_eq!(nearest.id, "rtx-16-32");
    }
}
