//! Reads the current machine through sysinfo and classifies what it reports.

use svalbard_schema::{Gpu, Platform};
use sysinfo::{Gpus, System};

use super::{Detection, Vram};

const GIB: u64 = 1 << 30;

/// Reads RAM, GPU and platform of the machine this process runs on.
pub fn detect() -> Detection {
    let ram_gb = System::new().ok().and_then(|mut system| {
        system.refresh_memory();
        gib_ceil(system.total_memory())
    });

    let platform = platform(std::env::consts::OS, std::env::consts::ARCH);
    let (gpu, vram) = if platform == Some(Platform::MacosArm64) {
        // Apple silicon always has an Apple GPU sharing system memory.
        (Some(Gpu::Apple), Vram::None)
    } else {
        match Gpus::new_with_refreshed_list() {
            Ok(gpus) => classify(&gpus.iter().map(GpuReading::from).collect::<Vec<_>>()),
            Err(_) => (None, Vram::Unknown),
        }
    };

    Detection {
        hostname: System::host_name().ok().filter(|name| !name.is_empty()),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        platform,
        ram_gb,
        gpu,
        vram,
    }
}

/// Maps `std::env::consts` values to a kit platform, `None` outside the four supported ones.
pub fn platform(os: &str, arch: &str) -> Option<Platform> {
    match (os, arch) {
        ("macos", "aarch64") => Some(Platform::MacosArm64),
        ("windows", "x86_64") => Some(Platform::WindowsX64),
        ("linux", "x86_64") => Some(Platform::LinuxX64),
        ("linux", "aarch64") => Some(Platform::LinuxArm64),
        _ => None,
    }
}

/// Whole GiB, rounded up. Operating systems report a little less than the installed memory
/// (firmware and kernel reservations), never more, so rounding up recovers the module size.
/// `None` for zero, which means the OS reported nothing.
fn gib_ceil(bytes: u64) -> Option<u32> {
    (bytes > 0).then(|| u32::try_from(bytes.div_ceil(GIB)).unwrap_or(u32::MAX))
}

/// What sysinfo reports for one GPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GpuReading {
    pub vendor: Option<String>,
    /// PCI bus, device, function.
    pub pci: (u32, u32, u32),
    pub total_memory: Option<u64>,
}

impl From<&sysinfo::Gpu> for GpuReading {
    fn from(gpu: &sysinfo::Gpu) -> Self {
        let pci = gpu.pci();
        Self {
            vendor: gpu.vendor().map(str::to_owned),
            pci: (pci.bus, pci.device, pci.function),
            total_memory: gpu.total_memory(),
        }
    }
}

/// Dedicated memory below this is an integrated GPU's carve-out, not VRAM to plan models for.
const MIN_DEDICATED: u64 = GIB;

/// Picks the GPU a model would run on: a known vendor, discrete before integrated, then the
/// most dedicated memory. An empty list is a machine without a GPU; a list with only unknown
/// vendors leaves the GPU unknown.
pub(crate) fn classify(readings: &[GpuReading]) -> (Option<Gpu>, Vram) {
    if readings.is_empty() {
        return (Some(Gpu::None), Vram::None);
    }
    let best = readings
        .iter()
        .filter_map(|reading| Some((vendor(reading.vendor.as_deref()?)?, reading)))
        .max_by_key(|(gpu, reading)| (vendor_rank(*gpu), reading.total_memory));
    let Some((gpu, reading)) = best else {
        return (None, Vram::Unknown);
    };
    let vram = match reading.total_memory {
        Some(bytes) if bytes >= MIN_DEDICATED => gib_ceil(bytes).map_or(Vram::Unknown, Vram::Gb),
        Some(_) => Vram::None,
        // Intel's integrated GPU always sits at PCI 00:02.0; its drivers report no memory.
        None if gpu == Gpu::Intel && reading.pci == (0, 2, 0) => Vram::None,
        None => Vram::Unknown,
    };
    (Some(gpu), vram)
}

/// Vendor names come from the PCI id database, for example "NVIDIA Corporation" or
/// "Advanced Micro Devices, Inc. [AMD/ATI]".
fn vendor(name: &str) -> Option<Gpu> {
    let name = name.to_ascii_lowercase();
    if name.contains("nvidia") {
        Some(Gpu::Nvidia)
    } else if name.contains("amd") || name.contains("ati technologies") {
        Some(Gpu::Amd)
    } else if name.contains("intel") {
        Some(Gpu::Intel)
    } else if name.contains("apple") {
        Some(Gpu::Apple)
    } else {
        None
    }
}

fn vendor_rank(gpu: Gpu) -> u8 {
    match gpu {
        Gpu::Nvidia => 3,
        Gpu::Amd => 2,
        Gpu::Apple | Gpu::Intel => 1,
        Gpu::None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(vendor: &str, pci: (u32, u32, u32), memory: Option<u64>) -> GpuReading {
        GpuReading {
            vendor: Some(vendor.to_owned()),
            pci,
            total_memory: memory,
        }
    }

    #[test]
    fn rounds_reported_memory_up_to_whole_gib() {
        assert_eq!(gib_ceil(24 * GIB), Some(24));
        assert_eq!(gib_ceil(31 * GIB + GIB / 3), Some(32));
        assert_eq!(gib_ceil(0), None);
    }

    #[test]
    fn maps_supported_platforms_only() {
        assert_eq!(platform("macos", "aarch64"), Some(Platform::MacosArm64));
        assert_eq!(platform("linux", "aarch64"), Some(Platform::LinuxArm64));
        assert_eq!(platform("windows", "x86_64"), Some(Platform::WindowsX64));
        assert_eq!(platform("macos", "x86_64"), None);
        assert_eq!(platform("freebsd", "x86_64"), None);
    }

    #[test]
    fn prefers_the_discrete_gpu_over_the_integrated_one() {
        let readings = [
            reading("Intel Corporation", (0, 2, 0), None),
            reading("NVIDIA Corporation", (1, 0, 0), Some(16_376 * 1024 * 1024)),
        ];
        assert_eq!(classify(&readings), (Some(Gpu::Nvidia), Vram::Gb(16)));
    }

    #[test]
    fn integrated_gpus_have_no_dedicated_vram() {
        let carve_out = [reading("Intel Corporation", (0, 2, 0), Some(128 << 20))];
        assert_eq!(classify(&carve_out), (Some(Gpu::Intel), Vram::None));
        let linux_igpu = [reading("Intel Corporation", (0, 2, 0), None)];
        assert_eq!(classify(&linux_igpu), (Some(Gpu::Intel), Vram::None));
    }

    #[test]
    fn unreported_memory_stays_unknown() {
        let arc = [reading("Intel Corporation", (3, 0, 0), None)];
        assert_eq!(classify(&arc), (Some(Gpu::Intel), Vram::Unknown));
        let amd = [reading(
            "Advanced Micro Devices, Inc. [AMD/ATI]",
            (3, 0, 0),
            Some(24 * GIB),
        )];
        assert_eq!(classify(&amd), (Some(Gpu::Amd), Vram::Gb(24)));
    }

    #[test]
    fn unknown_vendors_leave_the_gpu_unknown() {
        assert_eq!(classify(&[]), (Some(Gpu::None), Vram::None));
        let other = [reading("Matrox Electronics Systems Ltd.", (2, 0, 0), None)];
        assert_eq!(classify(&other), (None, Vram::Unknown));
    }
}
