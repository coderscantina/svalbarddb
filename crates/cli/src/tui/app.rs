//! The wizard's state machine. It takes key events and worker results, calls the fast pure
//! core functions directly and queues everything slow as a [`Task`].

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use svalbard_core::catalog::Signed;
use svalbard_core::host::{self, Detection, Overrides};
use svalbard_core::plan::{self, Input, Plan};
use svalbard_core::storage::Volume;
use svalbard_schema::{HostProfile, Platform, Selection, Timestamp};

use super::worker::{Msg, Task};
use super::{kit, license, profiles, review, slots, storage, sync, update};
use crate::plan::{has_pro, kit_id};

/// What the wizard needs from the machine it runs on. Tests pass their own.
pub struct Config {
    /// The catalog to plan from: the `--catalog-url` or the default.
    pub catalog_url: String,
    /// Whether `catalog_url` came from the user. Without it Pro kits ask the licensing API.
    pub catalog_url_given: bool,
    pub api: String,
    /// The `--kit` folder.
    pub kit: Option<PathBuf>,
    /// Where the entitlement lives, as `license::config_dir` finds it.
    pub config_dir: PathBuf,
    pub detection: Detection,
    pub volumes: Vec<Volume>,
    /// Size of one `svalbard` build, as `plan` counts it.
    pub client_build_bytes: u64,
    /// Kit languages to start with.
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Profiles,
    Storage,
    Slots,
    Review,
    Sync,
    License,
    Kit,
    Update,
}

impl Screen {
    /// The wizard steps in order, for the header.
    pub const STEPS: [Screen; 5] = [
        Screen::Profiles,
        Screen::Storage,
        Screen::Slots,
        Screen::Review,
        Screen::Sync,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Screen::Profiles => "Profiles",
            Screen::Storage => "Storage",
            Screen::Slots => "Slots",
            Screen::Review => "Review",
            Screen::Sync => "Sync",
            Screen::License => "License",
            Screen::Kit => "Kit",
            Screen::Update => "Update",
        }
    }
}

pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(String),
}

/// One line above the footer until the next key.
pub enum Notice {
    Error(String),
}

pub struct App {
    pub(super) config: Config,
    pub(super) screen: Screen,
    /// Where the license screen returns to.
    pub(super) back: Screen,
    pub(super) catalog: Load<Signed>,
    pub(super) pro: bool,
    pub(super) this_machine: Result<HostProfile, String>,
    pub(super) profiles: profiles::State,
    pub(super) storage: storage::State,
    pub(super) slots: slots::State,
    pub(super) review: review::State,
    pub(super) license: license::State,
    pub(super) sync: Option<sync::State>,
    pub(super) kit: Option<kit::State>,
    pub(super) update: Option<update::State>,
    pub(super) notice: Option<Notice>,
    pub(super) help: bool,
    quit: bool,
    tasks: Vec<Task>,
}

impl App {
    pub fn new(config: Config) -> Self {
        let this_machine = host::resolve(&config.detection, None, &Overrides::default())
            .map_err(|error| error.to_string());
        let storage = storage::State::new(&config);
        let mut app = Self {
            profiles: profiles::State::new(this_machine.is_ok()),
            this_machine,
            storage,
            screen: Screen::Profiles,
            back: Screen::Profiles,
            catalog: Load::Loading,
            pro: false,
            slots: slots::State::default(),
            review: review::State::default(),
            license: license::State::default(),
            sync: None,
            kit: None,
            update: None,
            notice: None,
            help: false,
            quit: false,
            tasks: vec![Task::FetchCatalog {
                url: config.catalog_url.clone(),
            }],
            config,
        };
        if let Some(dir) = app.config.kit.clone()
            && dir.join(svalbard_core::sync::LOCK_FILE).is_file()
        {
            app.open_kit(dir);
        }
        app
    }

    pub fn should_quit(&self) -> bool {
        self.quit
    }

    /// Work queued since the last call, for the [`Worker`](super::Worker).
    pub fn take_tasks(&mut self) -> Vec<Task> {
        std::mem::take(&mut self.tasks)
    }

    pub(super) fn queue(&mut self, task: Task) {
        self.tasks.push(task);
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        self.notice = None;
        if !self.typing() {
            match key.code {
                KeyCode::Char('q') => {
                    self.quit = true;
                    return;
                }
                KeyCode::Char('?') => {
                    self.help = !self.help;
                    return;
                }
                KeyCode::Char('L') if self.license_reachable() => {
                    self.back = self.screen;
                    self.screen = Screen::License;
                    return;
                }
                _ => {}
            }
        }
        match self.screen {
            Screen::Profiles => self.profiles_key(key),
            Screen::Storage => self.storage_key(key),
            Screen::Slots => self.slots_key(key),
            Screen::Review => self.review_key(key),
            Screen::Sync => self.sync_key(key),
            Screen::License => self.license_key(key),
            Screen::Kit => self.kit_key(key),
            Screen::Update => self.update_key(key),
        }
    }

    pub fn handle_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Catalog(Ok(signed)) => {
                self.profiles.templates = vec![false; signed.catalog.profiles.len()];
                self.catalog = Load::Ready(signed);
                self.refresh_pro();
            }
            Msg::Catalog(Err(error)) => self.catalog = Load::Failed(error),
            Msg::Activated(result) => self.activated(result),
            Msg::ProCatalog(Ok(signed)) => {
                self.profiles
                    .templates
                    .resize(signed.catalog.profiles.len(), false);
                self.catalog = Load::Ready(signed);
                self.refresh_pro();
            }
            Msg::ProCatalog(Err(error)) => {
                self.notice = Some(Notice::Error(format!("Pro catalog: {error}")))
            }
            Msg::Update(result) => {
                if let Some(update) = &mut self.update {
                    update.checked(result);
                }
            }
            Msg::SyncStarted { .. } | Msg::Sync(_) | Msg::Synced(_) => {
                if let Some(sync) = &mut self.sync {
                    sync.handle(msg);
                }
            }
            Msg::Verified(report) => match (&mut self.sync, &mut self.kit, self.screen) {
                (Some(sync), _, Screen::Sync) => sync.verified(report),
                (_, Some(kit), _) => kit.verified(report),
                _ => {}
            },
        }
    }

    /// Text inputs take every printable key, so the single-letter keys are off there.
    pub(super) fn typing(&self) -> bool {
        match self.screen {
            Screen::Storage => self.storage.typing(),
            Screen::License => self.license.typing(),
            _ => false,
        }
    }

    pub(super) fn license_reachable(&self) -> bool {
        matches!(
            self.screen,
            Screen::Profiles | Screen::Storage | Screen::Slots | Screen::Review
        )
    }

    pub(super) fn catalog_url_given(&self) -> bool {
        self.config.catalog_url_given
    }

    pub(super) fn signed(&self) -> Option<&Signed> {
        match &self.catalog {
            Load::Ready(signed) => Some(signed),
            _ => None,
        }
    }

    /// The chosen profiles: this machine first, then the templates in catalog order.
    pub(super) fn chosen_profiles(&self) -> Vec<HostProfile> {
        let machine = self
            .this_machine
            .as_ref()
            .ok()
            .filter(|_| self.profiles.machine)
            .cloned();
        let templates = self.signed().into_iter().flat_map(|signed| {
            signed
                .catalog
                .profiles
                .iter()
                .zip(&self.profiles.templates)
                .filter(|(_, on)| **on)
                .filter_map(|(template, _)| {
                    host::resolve(
                        &self.config.detection,
                        Some(template),
                        &Overrides::default(),
                    )
                    .ok()
                })
        });
        machine.into_iter().chain(templates).collect()
    }

    pub(super) fn extra_platforms(&self) -> Vec<Platform> {
        Platform::ALL
            .into_iter()
            .zip(self.profiles.extra)
            .filter_map(|(platform, on)| on.then_some(platform))
            .collect()
    }

    /// Plans `selection` with every other choice made so far. `None` until the catalog is
    /// loaded and the storage step is done.
    pub(super) fn plan_with<T>(
        &self,
        selection: &[Selection],
        then: impl FnOnce(&Plan, &Input) -> T,
    ) -> Option<T> {
        let signed = self.signed()?;
        let storage = self.storage.resolved.as_ref()?;
        let profiles = self.chosen_profiles();
        let extra = self.extra_platforms();
        let input = Input {
            catalog: &signed.catalog,
            profiles: &profiles,
            extra_platforms: &extra,
            storage: storage.storage,
            selection,
            languages: &storage.languages,
            pro: self.pro,
            client_build_bytes: self.config.client_build_bytes,
        };
        let plan = plan::plan(&input);
        Some(then(&plan, &input))
    }

    /// The planned kit as a new lock, for sync.
    pub(super) fn planned_lock(&self) -> Option<svalbard_schema::Lock> {
        self.plan_with(&self.slots.selected, |plan, input| {
            plan.lock(
                input,
                kit_id(),
                Timestamp::now(),
                env!("CARGO_PKG_VERSION").to_owned(),
            )
        })
    }

    /// Rereads Pro access from the config dir and the kit folder.
    pub(super) fn refresh_pro(&mut self) {
        let Some(signed) = self.signed() else {
            return;
        };
        let kit = self
            .storage
            .resolved
            .as_ref()
            .map(|resolved| resolved.kit.clone())
            .filter(|kit| kit.is_dir());
        match has_pro(&self.config.config_dir, &signed.catalog, kit.as_deref()) {
            Ok(pro) => self.pro = pro,
            Err(error) => self.notice = Some(Notice::Error(format!("{error:#}"))),
        }
        self.replan();
    }

    pub(super) fn open_kit(&mut self, dir: PathBuf) {
        match kit::State::open(dir) {
            Ok(state) => {
                self.kit = Some(state);
                self.screen = Screen::Kit;
            }
            Err(error) => self.notice = Some(Notice::Error(error)),
        }
    }
}
