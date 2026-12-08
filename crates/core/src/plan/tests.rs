use std::path::Path;
use std::time::{Duration, Instant};

use svalbard_schema::{
    CatalogProfile, Gpu, HostProfile, Lock, PlatformBuild, Selection, Slot, Storage,
};

use super::*;

fn fixture_catalog(tier: &str) -> Catalog {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../fixtures/catalog/dist/catalog-{tier}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn profile(template: &CatalogProfile) -> HostProfile {
    HostProfile {
        id: template.id.clone(),
        template: Some(template.id.clone()),
        label: template.label.clone(),
        platform: template.platform,
        ram_gb: template.ram_gb,
        vram_gb: template.vram_gb,
        unified_gb: template.unified_gb,
        gpu: template.gpu,
    }
}

fn select(catalog: &Catalog, ids: &[&str]) -> Vec<Selection> {
    ids.iter()
        .map(|id| Selection {
            slot: catalog
                .entries
                .iter()
                .find(|entry| entry.id == *id)
                .map_or(Slot::Chat, |entry| entry.slot),
            entry: (*id).to_owned(),
            variant: None,
        })
        .collect()
}

fn input<'a>(
    catalog: &'a Catalog,
    profiles: &'a [HostProfile],
    selection: &'a [Selection],
    languages: &'a [String],
    capacity_bytes: u64,
) -> Input<'a> {
    Input {
        catalog,
        profiles,
        extra_platforms: &[],
        storage: Storage {
            capacity_bytes,
            reserve_bytes: 0,
        },
        selection,
        languages,
        pro: false,
        client_build_bytes: 0,
    }
}

fn variants(item: &Item) -> Vec<Option<&str>> {
    item.picks
        .iter()
        .map(|pick| pick.variant.as_deref())
        .collect()
}

fn english() -> Vec<String> {
    vec!["en".to_owned()]
}

#[test]
fn fit_rule_needs_vram_or_unified_or_ram_without_a_vram_minimum() {
    let catalog = fixture_catalog("free");
    let [mac, rtx] = [&catalog.profiles[0], &catalog.profiles[1]].map(profile);
    let Variants::Hardware(qwen) = &catalog.entries[1].variants else {
        unreachable!()
    };
    let [q4, mlx, q3] = [&qwen[0], &qwen[1], &qwen[2]];
    // q4: 20 GB VRAM or 24 GB unified. The RTX has 32 GB RAM, which a VRAM minimum ignores.
    assert!(hardware_fits(q4, &mac));
    assert!(!hardware_fits(q4, &rtx));
    // mlx: no VRAM minimum, so 24 GB RAM is enough on its own.
    assert!(hardware_fits(mlx, &rtx));
    assert!(hardware_fits(q3, &rtx));
}

#[test]
fn two_profiles_get_different_chat_variants_and_share_files_once() {
    let catalog = fixture_catalog("free");
    let profiles: Vec<_> = catalog.profiles.iter().map(profile).collect();
    let selection = select(&catalog, &["qwen3.8-27b", "qwen3.8-4b", "wikipedia-en"]);
    let languages = english();
    let input = Input {
        client_build_bytes: 1000,
        ..input(&catalog, &profiles, &selection, &languages, 10_000_000)
    };
    let plan = plan(&input);

    assert!(plan.is_complete());
    assert_eq!(plan.platforms, [Platform::MacosArm64, Platform::WindowsX64]);
    // The RTX gets Q3, not the MLX build its RAM allows: mlx-lm has no Windows build.
    assert_eq!(variants(&plan.items[0]), [Some("q4-k-m"), Some("q3-k-m")]);
    assert_eq!(variants(&plan.items[1]), [Some("q8-0"), Some("q8-0")]);
    assert_eq!(variants(&plan.items[2]), [Some("nopic"), Some("nopic")]);

    let paths: Vec<&str> = plan.files.iter().map(|file| file.path.as_str()).collect();
    let mut unique = paths.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), paths.len());
    for shared in [
        "models/chat/qwen3.8-4b/q8-0/qwen3.8-4b-q8_0.gguf",
        "library/wikipedia-en/nopic/wikipedia_en_all_nopic_2026-11.zim",
        "runners/macos-arm64/llama-cpp/b5123/llama-b5123-bin-macos-arm64.zip",
        "runners/windows-x64/llama-cpp/b5123/llama-b5123-bin-windows-x64.zip",
    ] {
        assert!(paths.contains(&shared), "{shared} missing");
    }
    assert!(!paths.iter().any(|path| path.contains("mlx")));
    // The second chat entry reuses llama.cpp and adds only its model file.
    assert_eq!(plan.items[1].outcome, Outcome::Placed { bytes: 1600 });
    assert_eq!(
        plan.used_bytes(),
        2000 + plan.files.iter().map(|file| file.size).sum::<u64>()
    );
}

#[test]
fn an_item_that_exceeds_the_drive_says_by_how_much_and_what_would_help() {
    let catalog = fixture_catalog("free");
    let profiles: Vec<_> = catalog.profiles.iter().map(profile).collect();
    let selection = select(&catalog, &["qwen3.8-4b", "wikipedia-en", "qwen3.8-27b"]);
    let languages = english();
    // qwen3.8-4b with llama.cpp: 1600 + 3700. wikipedia-en with kiwix: 262144 + 4500 for
    // nopic, but the selection overflows, so it steps down to mini (4096).
    let placed = 1600 + 3700 + 4096 + 4500;
    let input = input(&catalog, &profiles, &selection, &languages, placed + 5000);
    let plan = plan(&input);

    assert!(!plan.is_complete());
    assert_eq!(variants(&plan.items[1]), [Some("mini"), Some("mini")]);
    // Q4 for the Mac (5620) and Q3 for the RTX (3420), llama.cpp is already on the kit.
    let Outcome::TooBig {
        bytes,
        available,
        suggestions,
    } = &plan.items[2].outcome
    else {
        panic!("{:?}", plan.items[2].outcome);
    };
    assert_eq!((*bytes, *available), (9040, 5000));
    assert_eq!(
        suggestions[0],
        Suggestion::SmallerVariant {
            picks: vec![
                Pick {
                    profile: "m-series-24".to_owned(),
                    variant: Some("q3-k-m".to_owned()),
                    runner: Some("llama-cpp".to_owned()),
                },
                Pick {
                    profile: "rtx-16-32".to_owned(),
                    variant: Some("q3-k-m".to_owned()),
                    runner: Some("llama-cpp".to_owned()),
                },
            ],
            bytes: 3420,
        }
    );
    // Dropping qwen3.8-4b frees only its 1600 bytes, since qwen3.8-27b needs llama.cpp too.
    assert_eq!(
        suggestions[1],
        Suggestion::Drop {
            selection: selection[1].clone(),
            frees: 4096 + 4500,
        }
    );
    // A drive this size holds every item at its best variant, nopic included.
    assert_eq!(
        plan.needed_capacity_bytes,
        Some(1600 + 3700 + 262_144 + 4500 + 9040)
    );

    let now: Timestamp = "2026-12-06T12:00:00Z".parse().unwrap();
    let lock = plan.lock(&input, "kit-1".to_owned(), now, "2026.12.0".to_owned());
    let lock: Lock = serde_json::from_str(&serde_json::to_string(&lock).unwrap()).unwrap();
    assert_eq!(lock.selection, selection[..2]);
    assert_eq!(lock.files, plan.files);
    assert!(
        lock.files
            .iter()
            .all(|file| file.status == FileStatus::Pending)
    );
    assert_eq!(lock.client.platforms, plan.platforms);
}

#[test]
fn library_entries_step_down_only_as_far_as_the_drive_needs() {
    let catalog = fixture_catalog("free");
    let profiles: Vec<_> = catalog.profiles.iter().map(profile).collect();
    let selection = select(&catalog, &["wikipedia-en", "qwen3.8-4b"]);
    let languages = english();
    let plan_for = |capacity_bytes| {
        plan(&input(
            &catalog,
            &profiles,
            &selection,
            &languages,
            capacity_bytes,
        ))
    };

    // nopic (262144) with kiwix (4500) and qwen3.8-4b with llama.cpp (1600 + 3700).
    let roomy = plan_for(262_144 + 4500 + 1600 + 3700);
    assert!(roomy.is_complete());
    assert_eq!(variants(&roomy.items[0]), [Some("nopic"), Some("nopic")]);

    // One byte less and the library takes mini, so the chat model still fits behind it.
    let tight = plan_for(262_144 + 4500 + 1600 + 3700 - 1);
    assert!(tight.is_complete());
    assert_eq!(variants(&tight.items[0]), [Some("mini"), Some("mini")]);
    assert_eq!(variants(&tight.items[1]), [Some("q8-0"), Some("q8-0")]);
    assert_eq!(tight.needed_capacity_bytes, None);
}

#[test]
fn a_pinned_variant_beats_the_best_fit_and_the_library_step_down() {
    let catalog = fixture_catalog("free");
    let profiles: Vec<_> = catalog.profiles.iter().map(profile).collect();
    let mut selection = select(&catalog, &["wikipedia-en", "qwen3.8-4b"]);
    selection[0].variant = Some("nopic".to_owned());
    selection[1].variant = Some("q4-k-m".to_owned());
    let languages = english();
    // nopic (262144) with kiwix (4500) and q4-k-m (1100) with llama.cpp (3700), one byte
    // short: unpinned, wikipedia-en would step down to mini.
    let input = input(
        &catalog,
        &profiles,
        &selection,
        &languages,
        262_144 + 4500 + 1100 + 3700 - 1,
    );
    let plan = plan(&input);

    assert_eq!(variants(&plan.items[0]), [Some("nopic"), Some("nopic")]);
    assert_eq!(variants(&plan.items[1]), [Some("q4-k-m"), Some("q4-k-m")]);
    assert!(matches!(plan.items[1].outcome, Outcome::TooBig { .. }));
    assert!(plan.items.iter().all(|item| item.unpinned.is_none()));

    let now: Timestamp = "2026-12-06T12:00:00Z".parse().unwrap();
    let lock = plan.lock(&input, "kit-1".to_owned(), now, "2026.12.0".to_owned());
    assert_eq!(lock.selection, selection[..1]);
}

#[test]
fn a_pin_that_does_not_fit_falls_back_to_the_best_fit_and_says_why() {
    let catalog = fixture_catalog("free");
    let profiles: Vec<_> = catalog.profiles.iter().map(profile).collect();
    let mut selection = select(&catalog, &["qwen3.8-27b", "qwen3.8-4b"]);
    // Q4 needs 20 GB VRAM, which the RTX lacks. q2 is not in the catalog.
    selection[0].variant = Some("q4-k-m".to_owned());
    selection[1].variant = Some("q2-k".to_owned());
    let languages = english();
    let plan = plan(&input(
        &catalog, &profiles, &selection, &languages, 10_000_000,
    ));

    assert!(plan.is_complete());
    assert_eq!(variants(&plan.items[0]), [Some("q4-k-m"), Some("q3-k-m")]);
    assert_eq!(
        plan.items[0].unpinned,
        Some(Unpinned::NoFit(vec!["rtx-16-32".to_owned()]))
    );
    assert_eq!(variants(&plan.items[1]), [Some("q8-0"), Some("q8-0")]);
    assert_eq!(plan.items[1].unpinned, Some(Unpinned::Gone));
}

#[test]
fn new_plans_hide_deprecated_vanished_locked_and_foreign_entries() {
    let catalog = fixture_catalog("pro");
    let profiles: Vec<_> = catalog.profiles.iter().map(profile).collect();
    let mut selection = select(
        &catalog,
        &[
            "mistral-nemo-12b",
            "chroma1-hd",
            "z-image-turbo",
            "wikipedia-de",
            "llama-cpp",
            "missing",
        ],
    );
    selection.push(Selection {
        slot: Slot::Image,
        entry: "qwen3.8-4b".to_owned(),
        variant: None,
    });
    let languages = english();
    let hidden = |pro| {
        let input = Input {
            pro,
            ..input(&catalog, &profiles, &selection, &languages, u64::MAX)
        };
        plan(&input)
            .items
            .into_iter()
            .map(|item| match item.outcome {
                Outcome::Hidden(hidden) => Some(hidden),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        hidden(false),
        [
            Some(Hidden::Deprecated),
            Some(Hidden::Vanished),
            Some(Hidden::Pro),
            Some(Hidden::Pro),
            Some(Hidden::Runner),
            Some(Hidden::Unknown),
            Some(Hidden::WrongSlot(Slot::Chat)),
        ]
    );
    let with_pro = hidden(true);
    assert_eq!(with_pro[2], None);
    assert_eq!(with_pro[3], Some(Hidden::Language));
}

#[test]
fn tools_ship_a_build_for_every_kit_platform() {
    let catalog = fixture_catalog("pro");
    let profiles = vec![profile(&catalog.profiles[0])];
    let selection = select(&catalog, &["ghidra"]);
    let languages = english();
    let input = Input {
        pro: true,
        extra_platforms: &[Platform::LinuxX64],
        ..input(&catalog, &profiles, &selection, &languages, u64::MAX)
    };
    let plan = plan(&input);
    assert_eq!(variants(&plan.items[0]), [Some("11.4")]);
    let mut platforms: Vec<&str> = plan
        .files
        .iter()
        .map(|file| file.path.split('/').nth(1).unwrap())
        .collect();
    platforms.dedup();
    assert_eq!(platforms, ["macos-arm64", "linux-x64"]);
}

/// A catalog of `count` model entries over 12 runners, three variants each, and the three
/// profiles of the capacity test.
fn generated_catalog(count: usize) -> (Catalog, Vec<HostProfile>) {
    let mut catalog = fixture_catalog("free");
    let file = |name: String, size| FileRef {
        url: format!("https://example.invalid/{name}"),
        path: name,
        size,
        sha256: "0".repeat(64),
    };
    let platforms = [
        Platform::MacosArm64,
        Platform::WindowsX64,
        Platform::LinuxX64,
        Platform::LinuxArm64,
    ];
    let template = catalog.entries[0].clone();
    let mut entries: Vec<Entry> = (0..12)
        .map(|runner| Entry {
            id: format!("runner-{runner}"),
            slot: Slot::Runner,
            variants: Variants::Platform(vec![PlatformVariant {
                id: "1".to_owned(),
                label: None,
                platforms: platforms
                    .iter()
                    .skip(runner % 2)
                    .map(|&platform| PlatformBuild {
                        platform,
                        files: vec![file(format!("runner-{runner}.zip"), 50_000_000)],
                        extract: Vec::new(),
                        setup: Vec::new(),
                        env: Default::default(),
                        launch: Vec::new(),
                        open: None,
                    })
                    .collect(),
            }]),
            status: Status::Active,
            ..template.clone()
        })
        .collect();
    let slots = [Slot::Chat, Slot::Image, Slot::Stt, Slot::Library];
    entries.extend((0..count).map(|n| {
        Entry {
            id: format!("entry-{n}"),
            slot: slots[n % slots.len()],
            status: Status::Active,
            languages: None,
            variants: Variants::Hardware(
                [(48, Some(24), 2), (24, Some(12), 1), (8, None, 0)]
                    .into_iter()
                    .enumerate()
                    .map(|(v, (ram, vram, extra_files))| HardwareVariant {
                        id: format!("v{v}"),
                        label: format!("Variant {v}"),
                        min_ram_gb: ram,
                        min_vram_gb: vram,
                        min_unified_gb: Some(ram),
                        runners: vec![
                            format!("runner-{}", n % 12),
                            format!("runner-{}", (n + 1) % 12),
                        ],
                        tested_profiles: Vec::new(),
                        files: (0..=extra_files)
                            .map(|f| file(format!("entry-{n}-v{v}-{f}.bin"), 4_000_000_000 >> v))
                            .collect(),
                        launch: Default::default(),
                    })
                    .collect(),
            ),
            ..template.clone()
        }
    }));
    catalog.entries = entries;

    let profiles = [
        ("mac", Platform::MacosArm64, 36, None, Some(36), Gpu::Apple),
        ("rtx", Platform::WindowsX64, 32, Some(16), None, Gpu::Nvidia),
        ("cpu", Platform::LinuxX64, 16, None, None, Gpu::None),
    ]
    .map(
        |(id, platform, ram_gb, vram_gb, unified_gb, gpu)| HostProfile {
            id: id.to_owned(),
            template: None,
            label: id.to_owned(),
            platform,
            ram_gb,
            vram_gb,
            unified_gb,
            gpu,
        },
    );
    (catalog, profiles.to_vec())
}

#[test]
fn plans_the_generated_large_catalog_with_three_profiles_quickly() {
    let (catalog, profiles) = generated_catalog(5000);
    let selection: Vec<Selection> = catalog
        .entries
        .iter()
        .filter(|entry| entry.slot != Slot::Runner)
        .map(|entry| Selection {
            slot: entry.slot,
            entry: entry.id.clone(),
            variant: None,
        })
        .collect();
    let languages = english();
    // Room for about a third of the selection, so the too-big path and its suggestions run.
    let input = Input {
        client_build_bytes: 20_000_000,
        ..input(
            &catalog,
            &profiles,
            &selection,
            &languages,
            8_000_000_000_000,
        )
    };

    let started = Instant::now();
    let plan = plan(&input);
    let elapsed = started.elapsed();
    eprintln!(
        "planned {} entries for 3 profiles in {elapsed:?}",
        selection.len()
    );

    let placed = plan
        .items
        .iter()
        .filter(|item| matches!(item.outcome, Outcome::Placed { .. }))
        .count();
    assert!(placed > 0 && placed < selection.len(), "{placed} placed");
    assert!(plan.used_bytes() <= plan.budget_bytes);
    // The target is for the shipped, optimized build. Run with `--release` to check it.
    if !cfg!(debug_assertions) {
        assert!(elapsed < Duration::from_millis(200), "took {elapsed:?}");
    }
}
