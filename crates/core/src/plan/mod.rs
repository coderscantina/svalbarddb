//! The planner: which variant of each selected entry every host profile gets, which runner
//! builds and files that pulls onto the kit, and whether it all fits the drive.
//!
//! [`plan`] is a pure function of its [`Input`]. It never reads the disk or the network.

use std::collections::{HashMap, HashSet};

use svalbard_schema::{
    Catalog, CatalogRef, ClientInfo, Entry, FileRef, FileStatus, HardwareVariant, HostProfile,
    Lock, LockedFile, Platform, PlatformVariant, Selection, Slot, Status, Storage, Tier, Timestamp,
    Variants, variant_dir,
};

#[cfg(test)]
mod tests;

/// Everything a plan depends on.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    pub catalog: &'a Catalog,
    pub profiles: &'a [HostProfile],
    /// Platforms the kit serves beyond those of its profiles.
    pub extra_platforms: &'a [Platform],
    pub storage: Storage,
    pub selection: &'a [Selection],
    /// Kit languages. Entries with `languages` are offered only when they share one.
    pub languages: &'a [String],
    /// Whether a valid Pro entitlement unlocks `tier = "pro"` entries.
    pub pro: bool,
    /// Size of one `svalbard` build. The kit holds one per platform.
    pub client_build_bytes: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Every platform of the profiles plus the extra ones, sorted.
    pub platforms: Vec<Platform>,
    /// One per selection, in selection order.
    pub items: Vec<Item>,
    /// The unique files of the placed items, in selection order, all `pending`.
    pub files: Vec<LockedFile>,
    /// All `svalbard` builds together.
    pub client_bytes: u64,
    /// Capacity minus reserve.
    pub budget_bytes: u64,
    /// The drive capacity that would hold every item that fits the hardware, with the same
    /// reserve. Set when an item is [`Outcome::TooBig`].
    pub needed_capacity_bytes: Option<u64>,
}

impl Plan {
    /// Files plus `svalbard` builds.
    pub fn used_bytes(&self) -> u64 {
        self.client_bytes + self.files.iter().map(|file| file.size).sum::<u64>()
    }

    /// Whether every selected entry made it onto the kit.
    pub fn is_complete(&self) -> bool {
        self.items
            .iter()
            .all(|item| matches!(item.outcome, Outcome::Placed { .. }))
    }

    /// The plan as a new kit's lock: the placed selection and their files, all `pending`.
    pub fn lock(
        &self,
        input: &Input,
        kit_id: String,
        now: Timestamp,
        client_version: String,
    ) -> Lock {
        let mut languages = input.languages.to_vec();
        languages.sort();
        languages.dedup();
        Lock {
            lock_version: 1,
            kit_id,
            created_at: now,
            updated_at: now,
            catalog: CatalogRef {
                tier: input.catalog.tier,
                revision: input.catalog.revision.clone(),
            },
            storage: input.storage,
            profiles: input.profiles.to_vec(),
            languages,
            selection: self
                .items
                .iter()
                .filter(|item| matches!(item.outcome, Outcome::Placed { .. }))
                .map(|item| item.selection.clone())
                .collect(),
            files: self.files.clone(),
            client: ClientInfo {
                version: client_version,
                platforms: self.platforms.clone(),
            },
        }
    }
}

/// What became of one selected entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub selection: Selection,
    /// One per profile, in profile order. Empty when the entry is [`Outcome::Hidden`].
    pub picks: Vec<Pick>,
    pub outcome: Outcome,
    /// Why the selection's pinned variant is not used everywhere. `None` without a pin or
    /// when every profile gets it.
    pub unpinned: Option<Unpinned>,
}

/// Why a pinned variant gave way to the best fitting one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unpinned {
    /// The catalog no longer has the variant.
    Gone,
    /// The variant does not fit these profiles, in profile order.
    NoFit(Vec<String>),
}

/// The variant one profile gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub profile: String,
    /// `None` when no variant fits this profile.
    pub variant: Option<String>,
    /// The runner that loads the variant on this profile. `None` for tools.
    pub runner: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// On the kit. `bytes` counts the files it adds beyond earlier items.
    Placed { bytes: u64 },
    /// Fits the hardware but not the drive: it adds `bytes` and `available` are left.
    TooBig {
        bytes: u64,
        available: u64,
        suggestions: Vec<Suggestion>,
    },
    /// No variant fits any profile, or no runner or build exists for the kit's platforms.
    NoFit,
    /// Not offered for a new kit.
    Hidden(Hidden),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hidden {
    Unknown,
    /// The catalog files the entry under another slot.
    WrongSlot(Slot),
    /// Runners come with the models that need them.
    Runner,
    Deprecated,
    Vanished,
    /// A Pro entry without a Pro entitlement.
    Pro,
    /// Shares no language with the kit.
    Language,
}

/// A change that makes a [`Outcome::TooBig`] item fit on its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Suggestion {
    /// The smallest fitting variant per profile, which adds `bytes`.
    SmallerVariant { picks: Vec<Pick>, bytes: u64 },
    /// Drop the smallest placed item that makes room: it frees `frees` bytes this item does
    /// not need itself.
    Drop { selection: Selection, frees: u64 },
}

/// The hardware half of the [fit rule](../../../docs/contracts/catalog.md#fit-rule): enough
/// dedicated VRAM, or enough unified memory, or (without a VRAM minimum) enough system RAM.
/// The runner half needs the catalog and lives in [`plan`].
pub fn hardware_fits(variant: &HardwareVariant, profile: &HostProfile) -> bool {
    let at_least =
        |min: Option<u32>, have: Option<u32>| min.zip(have).is_some_and(|(min, have)| have >= min);
    at_least(variant.min_vram_gb, profile.vram_gb)
        || at_least(variant.min_unified_gb, profile.unified_gb)
        || (variant.min_vram_gb.is_none() && profile.ram_gb >= variant.min_ram_gb)
}

/// Plans a new kit. A selection's pinned variant goes to every profile it fits. When the
/// whole selection does not fit the drive at its best variants, library entries step down
/// on their unpinned profiles one variant at a time, a round over all of them in selection
/// order, until it fits or none can step further. Items are then placed greedily in
/// selection order: one that does not fit the space left is reported with suggestions, and
/// the items after it still get their turn.
pub fn plan(input: &Input) -> Plan {
    let planner = Planner::new(input);
    let budget_bytes = input
        .storage
        .capacity_bytes
        .saturating_sub(input.storage.reserve_bytes);
    let client_bytes = input.client_build_bytes * planner.platforms.len() as u64;
    let room = budget_bytes.saturating_sub(client_bytes);

    let mut resolved: Vec<_> = input
        .selection
        .iter()
        .map(|selection| planner.resolve(selection, 0))
        .collect();
    let mut demand = Demand::default();
    for (_, files) in resolved.iter().flatten() {
        demand.add(files);
    }
    let best_bytes = demand.bytes;
    let mut steps = vec![0; resolved.len()];
    let mut stepping: Vec<usize> = (0..resolved.len())
        .filter(|&i| input.selection[i].slot == Slot::Library)
        .filter(|&i| {
            resolved[i]
                .as_ref()
                .is_ok_and(|(_, files)| !files.is_empty())
        })
        .collect();
    while demand.bytes > room && !stepping.is_empty() {
        stepping.retain(|&i| {
            if demand.bytes <= room {
                return true;
            }
            let Ok((picks, files)) = &mut resolved[i] else {
                return false;
            };
            let Ok((smaller_picks, smaller)) = planner.resolve(&input.selection[i], steps[i] + 1)
            else {
                return false;
            };
            if smaller_picks == *picks {
                return false;
            }
            demand.remove(files);
            demand.add(&smaller);
            steps[i] += 1;
            *picks = smaller_picks;
            *files = smaller;
            true
        });
    }

    let mut kit = Kit {
        files: Vec::new(),
        paths: HashSet::new(),
        remaining: room,
    };
    let mut items = Vec::with_capacity(input.selection.len());
    let mut wanted: Vec<Vec<LockedFile>> = Vec::with_capacity(input.selection.len());
    for (selection, resolved) in input.selection.iter().zip(resolved) {
        let unpinned = resolved
            .as_ref()
            .ok()
            .and_then(|(picks, _)| planner.unpinned(selection, picks));
        let (picks, files, outcome) = match resolved {
            Err(hidden) => (Vec::new(), Vec::new(), Outcome::Hidden(hidden)),
            Ok((picks, files)) if files.is_empty() => (picks, files, Outcome::NoFit),
            Ok((picks, files)) => {
                let outcome = kit.try_place(&files);
                (picks, files, outcome)
            }
        };
        items.push(Item {
            selection: selection.clone(),
            picks,
            outcome,
            unpinned,
        });
        wanted.push(files);
    }

    // Later items may have brought files an earlier too-big item shares, so retry those
    // once, then measure what is still missing against the final kit.
    for (item, files) in items.iter_mut().zip(&wanted) {
        if matches!(item.outcome, Outcome::TooBig { .. }) {
            item.outcome = kit.try_place(files);
        }
    }

    let needed_capacity_bytes = items
        .iter()
        .any(|item| matches!(item.outcome, Outcome::TooBig { .. }))
        .then_some(client_bytes + best_bytes + input.storage.reserve_bytes);

    let drops = DropCandidates::new(&items, &wanted);
    let advice: Vec<Vec<Suggestion>> = items
        .iter()
        .zip(&wanted)
        .map(|(item, files)| {
            let Outcome::TooBig {
                bytes, available, ..
            } = item.outcome
            else {
                return Vec::new();
            };
            let mut suggestions = Vec::new();
            let unpinned = Selection {
                variant: None,
                ..item.selection.clone()
            };
            if let Ok((picks, smaller)) = planner.resolve(&unpinned, SMALLEST)
                && picks != item.picks
            {
                let bytes = kit.added_bytes(&smaller);
                if bytes <= available {
                    suggestions.push(Suggestion::SmallerVariant { picks, bytes });
                }
            }
            if let Some((selection, frees)) = drops.best(files, bytes - available) {
                suggestions.push(Suggestion::Drop {
                    selection: selection.clone(),
                    frees,
                });
            }
            suggestions
        })
        .collect();
    for (item, advice) in items.iter_mut().zip(advice) {
        if let Outcome::TooBig { suggestions, .. } = &mut item.outcome {
            *suggestions = advice;
        }
    }

    Plan {
        platforms: planner.platforms,
        items,
        files: kit.files,
        client_bytes,
        budget_bytes,
        needed_capacity_bytes,
    }
}

/// The `step` that [`Planner::resolve`] turns into the smallest fitting variant.
const SMALLEST: usize = usize::MAX;

struct Planner<'a> {
    input: &'a Input<'a>,
    entries: HashMap<&'a str, &'a Entry>,
    platforms: Vec<Platform>,
}

impl<'a> Planner<'a> {
    fn new(input: &'a Input<'a>) -> Self {
        let mut platforms: Vec<Platform> = input
            .profiles
            .iter()
            .map(|profile| profile.platform)
            .chain(input.extra_platforms.iter().copied())
            .collect();
        platforms.sort();
        platforms.dedup();
        Self {
            input,
            entries: input
                .catalog
                .entries
                .iter()
                .map(|entry| (entry.id.as_str(), entry))
                .collect(),
            platforms,
        }
    }

    /// Why an entry is not offered for a new kit, if it is not.
    fn hidden(&self, entry: &Entry) -> Option<Hidden> {
        match entry.status {
            Status::Deprecated => return Some(Hidden::Deprecated),
            Status::Vanished => return Some(Hidden::Vanished),
            Status::Active => {}
        }
        if entry.tier == Tier::Pro && !self.input.pro {
            return Some(Hidden::Pro);
        }
        let languages = entry.languages.as_deref().unwrap_or_default();
        if !languages.is_empty()
            && !languages
                .iter()
                .any(|lang| self.input.languages.contains(lang))
        {
            return Some(Hidden::Language);
        }
        None
    }

    /// An offered runner entry and its newest variant, if that has a build for `platform`.
    fn runner(&self, id: &str, platform: Platform) -> Option<(&'a Entry, &'a PlatformVariant)> {
        let entry = *self.entries.get(id)?;
        let Variants::Platform(variants) = &entry.variants else {
            return None;
        };
        let variant = variants.first()?;
        (entry.slot == Slot::Runner
            && self.hidden(entry).is_none()
            && build(variant, platform).is_some())
        .then_some((entry, variant))
    }

    /// The picks and the files a selection needs. Files are empty when nothing fits. Each
    /// profile gets the pinned variant if it fits, or else the fitting variant `step` places
    /// below the best one in catalog order, or the smallest fitting one when fewer fit. Tools
    /// take the pinned variant if the catalog has it and ignore `step`.
    fn resolve(
        &self,
        selection: &Selection,
        step: usize,
    ) -> Result<(Vec<Pick>, Vec<LockedFile>), Hidden> {
        let entry = *self
            .entries
            .get(selection.entry.as_str())
            .ok_or(Hidden::Unknown)?;
        if entry.slot != selection.slot {
            return Err(Hidden::WrongSlot(entry.slot));
        }
        if entry.slot == Slot::Runner {
            return Err(Hidden::Runner);
        }
        if let Some(hidden) = self.hidden(entry) {
            return Err(hidden);
        }

        let mut files = FileSet::default();
        let picks = match &entry.variants {
            Variants::Hardware(variants) => {
                let mut runners: Vec<(&Entry, &PlatformVariant)> = Vec::new();
                let picks = self
                    .input
                    .profiles
                    .iter()
                    .map(|profile| {
                        let fitting = || {
                            variants.iter().filter_map(|variant| {
                                if !hardware_fits(variant, profile) {
                                    return None;
                                }
                                variant
                                    .runners
                                    .iter()
                                    .find_map(|id| self.runner(id, profile.platform))
                                    .map(|runner| (variant, runner))
                            })
                        };
                        let pinned = selection
                            .variant
                            .as_deref()
                            .and_then(|pin| fitting().find(|(variant, _)| variant.id == pin));
                        let Some((variant, runner)) =
                            pinned.or_else(|| fitting().take(step.saturating_add(1)).last())
                        else {
                            return Pick {
                                profile: profile.id.clone(),
                                variant: None,
                                runner: None,
                            };
                        };
                        let dir = variant_dir(entry.slot, &entry.id, &variant.id, None);
                        files.add(&dir, &entry.id, &variant.id, &variant.files);
                        if !runners.iter().any(|(known, _)| known.id == runner.0.id) {
                            runners.push(runner);
                        }
                        Pick {
                            profile: profile.id.clone(),
                            variant: Some(variant.id.clone()),
                            runner: Some(runner.0.id.clone()),
                        }
                    })
                    .collect();
                for (runner, variant) in runners {
                    self.add_builds(&mut files, runner, variant);
                }
                picks
            }
            Variants::Platform(variants) => {
                let variant = selection
                    .variant
                    .as_deref()
                    .and_then(|pin| variants.iter().find(|variant| variant.id == pin))
                    .unwrap_or(&variants[0]);
                self.add_builds(&mut files, entry, variant);
                self.input
                    .profiles
                    .iter()
                    .map(|profile| Pick {
                        profile: profile.id.clone(),
                        variant: build(variant, profile.platform).map(|_| variant.id.clone()),
                        runner: None,
                    })
                    .collect()
            }
        };
        Ok((picks, files.files))
    }

    /// Why `picks` do not all carry the selection's pinned variant, if they do not.
    fn unpinned(&self, selection: &Selection, picks: &[Pick]) -> Option<Unpinned> {
        let pin = selection.variant.as_deref()?;
        let entry = self.entries.get(selection.entry.as_str())?;
        if !entry.variants.contains(pin) {
            return Some(Unpinned::Gone);
        }
        let missed: Vec<String> = picks
            .iter()
            .filter(|pick| pick.variant.as_deref() != Some(pin))
            .map(|pick| pick.profile.clone())
            .collect();
        (!missed.is_empty()).then_some(Unpinned::NoFit(missed))
    }

    /// The builds of a runner or tool variant for every kit platform it supports.
    fn add_builds(&self, files: &mut FileSet, entry: &Entry, variant: &PlatformVariant) {
        for &platform in &self.platforms {
            if let Some(build) = build(variant, platform) {
                let dir = variant_dir(entry.slot, &entry.id, &variant.id, Some(platform));
                files.add(&dir, &entry.id, &variant.id, build);
            }
        }
    }
}

fn build(variant: &PlatformVariant, platform: Platform) -> Option<&[FileRef]> {
    variant
        .platforms
        .iter()
        .find(|build| build.platform == platform)
        .map(|build| build.files.as_slice())
}

/// The files of one item, unique by kit path.
#[derive(Default)]
struct FileSet {
    files: Vec<LockedFile>,
    paths: HashSet<String>,
}

impl FileSet {
    fn add(&mut self, dir: &str, entry: &str, variant: &str, files: &[FileRef]) {
        for file in files {
            let path = format!("{dir}/{}", file.path);
            if self.paths.insert(path.clone()) {
                self.files.push(LockedFile {
                    path,
                    entry: entry.to_owned(),
                    variant: variant.to_owned(),
                    size: file.size,
                    sha256: file.sha256.clone(),
                    status: FileStatus::Pending,
                });
            }
        }
    }
}

/// The unique bytes a set of items needs, with each file counted once however many use it.
#[derive(Default)]
struct Demand {
    users: HashMap<String, usize>,
    bytes: u64,
}

impl Demand {
    fn add(&mut self, files: &[LockedFile]) {
        for file in files {
            let users = self.users.entry(file.path.clone()).or_default();
            if *users == 0 {
                self.bytes += file.size;
            }
            *users += 1;
        }
    }

    fn remove(&mut self, files: &[LockedFile]) {
        for file in files {
            if let Some(users) = self.users.get_mut(&file.path) {
                *users -= 1;
                if *users == 0 {
                    self.bytes -= file.size;
                }
            }
        }
    }
}

/// The files placed so far and the space left.
struct Kit {
    files: Vec<LockedFile>,
    paths: HashSet<String>,
    remaining: u64,
}

impl Kit {
    fn added_bytes(&self, files: &[LockedFile]) -> u64 {
        files
            .iter()
            .filter(|file| !self.paths.contains(&file.path))
            .map(|file| file.size)
            .sum()
    }

    fn try_place(&mut self, files: &[LockedFile]) -> Outcome {
        let bytes = self.added_bytes(files);
        if bytes > self.remaining {
            return Outcome::TooBig {
                bytes,
                available: self.remaining,
                suggestions: Vec::new(),
            };
        }
        self.remaining -= bytes;
        for file in files {
            if self.paths.insert(file.path.clone()) {
                self.files.push(file.clone());
            }
        }
        Outcome::Placed { bytes }
    }
}

/// Placed items ranked by the bytes only they use, which dropping them frees.
struct DropCandidates<'p> {
    /// (exclusive bytes, selection, files), smallest first.
    ranked: Vec<(u64, &'p Selection, &'p [LockedFile])>,
    users: HashMap<&'p str, usize>,
}

impl<'p> DropCandidates<'p> {
    fn new(items: &'p [Item], wanted: &'p [Vec<LockedFile>]) -> Self {
        let placed: Vec<(&Selection, &[LockedFile])> = items
            .iter()
            .zip(wanted)
            .filter(|(item, _)| matches!(item.outcome, Outcome::Placed { .. }))
            .map(|(item, files)| (&item.selection, files.as_slice()))
            .collect();
        let mut users: HashMap<&str, usize> = HashMap::new();
        for file in placed.iter().flat_map(|(_, files)| files.iter()) {
            *users.entry(file.path.as_str()).or_default() += 1;
        }
        let mut ranked: Vec<_> = placed
            .into_iter()
            .map(|(selection, files)| {
                let exclusive = files
                    .iter()
                    .filter(|file| users[file.path.as_str()] == 1)
                    .map(|file| file.size)
                    .sum();
                (exclusive, selection, files)
            })
            .collect();
        ranked.sort_by_key(|(exclusive, ..)| *exclusive);
        Self { ranked, users }
    }

    /// The smallest placed item whose removal makes room for `files`, short by `shortfall`.
    /// Exclusive files that `files` needs too stay on the kit and free nothing.
    fn best(&self, files: &[LockedFile], shortfall: u64) -> Option<(&'p Selection, u64)> {
        let needed: HashSet<&str> = files.iter().map(|file| file.path.as_str()).collect();
        let start = self
            .ranked
            .partition_point(|(exclusive, ..)| *exclusive < shortfall);
        self.ranked[start..]
            .iter()
            .find_map(|(exclusive, selection, placed)| {
                let kept: u64 = placed
                    .iter()
                    .filter(|file| {
                        self.users[file.path.as_str()] == 1 && needed.contains(file.path.as_str())
                    })
                    .map(|file| file.size)
                    .sum();
                let frees = exclusive - kept;
                (frees >= shortfall).then_some((*selection, frees))
            })
    }
}
