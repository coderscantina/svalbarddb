//! A folder that already holds a kit: what its lock records, and what can be done with it.

use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use svalbard_core::{catalog, verify};
use svalbard_schema::{FileStatus, Lock, Tier};

use super::app::{App, Notice, Screen};
use super::ui::{accent, bad, bold, dim, good, heading, selected};
use super::{sync, worker::Task};
use crate::host::kebab_name;
use crate::plan::bytes_text;

pub struct State {
    pub path: PathBuf,
    pub lock: Lock,
    pub cursor: usize,
    verifying: bool,
    verified: Option<Result<verify::Report, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ContinueSync,
    CheckUpdates,
    Verify,
    NewKit,
}

/// What can be done with a kit.
pub fn actions(lock: &Lock) -> Vec<Action> {
    let pending = lock
        .files
        .iter()
        .any(|file| file.status == FileStatus::Pending);
    let mut actions = Vec::new();
    if pending {
        actions.push(Action::ContinueSync);
    }
    actions.extend([Action::CheckUpdates, Action::Verify, Action::NewKit]);
    actions
}

impl State {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let lock = svalbard_core::sync::read_lock(&path).map_err(|error| error.to_string())?;
        Ok(Self {
            path,
            lock,
            cursor: 0,
            verifying: false,
            verified: None,
        })
    }

    pub fn verified(&mut self, report: Result<verify::Report, String>) {
        self.verifying = false;
        self.verified = Some(report);
    }

    /// Count and bytes of the files with `status`.
    fn files(&self, status: FileStatus) -> (usize, u64) {
        self.lock
            .files
            .iter()
            .filter(|file| file.status == status)
            .fold((0, 0), |(count, bytes), file| {
                (count + 1, bytes + file.size)
            })
    }
}

impl App {
    pub(super) fn kit_key(&mut self, key: KeyEvent) {
        let Some(state) = &mut self.kit else {
            return;
        };
        let actions = actions(&state.lock);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => state.cursor = state.cursor.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                state.cursor = (state.cursor + 1).min(actions.len() - 1)
            }
            KeyCode::Enter => match actions[state.cursor.min(actions.len() - 1)] {
                Action::ContinueSync => self.continue_sync(),
                Action::CheckUpdates => self.check_updates(),
                Action::Verify if !state.verifying => {
                    state.verifying = true;
                    let kit = state.path.clone();
                    self.queue(Task::Verify { kit });
                }
                Action::Verify => {}
                Action::NewKit => {
                    self.storage.folder.clear();
                    self.screen = Screen::Profiles;
                }
            },
            _ => {}
        }
    }

    /// Syncs the pending files with the catalog cached on the kit, as `svalbard sync` does
    /// without `--catalog-url`, or with the loaded catalog when the kit has none.
    fn continue_sync(&mut self) {
        let Some(state) = &self.kit else {
            return;
        };
        let tier = state.lock.catalog.tier;
        let signed = catalog::cached(&state.path, tier).ok().or_else(|| {
            self.signed()
                .filter(|signed| signed.catalog.tier == tier)
                .cloned()
        });
        let Some(signed) = signed else {
            self.notice = Some(Notice::Error(
                "no verified catalog on the kit, run `svalbard sync --catalog-url <URL>`"
                    .to_owned(),
            ));
            return;
        };
        let kit = state.path.clone();
        self.sync = Some(sync::State::new(kit.clone()));
        self.queue(Task::Sync {
            kit,
            plan: None,
            catalog: signed,
        });
        self.screen = Screen::Sync;
    }
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let Some(state) = &app.kit else {
        return;
    };
    let lock = &state.lock;
    let row = |label: &str, value: String| {
        Line::from(vec![
            Span::styled(format!("  {label:<12}"), dim()),
            Span::raw(value),
        ])
    };
    let (present, present_bytes) = state.files(FileStatus::Present);
    let (pending, pending_bytes) = state.files(FileStatus::Pending);
    let (kept, _) = state.files(FileStatus::Kept);
    let tier = match lock.catalog.tier {
        Tier::Free => "free",
        Tier::Pro => "Pro",
    };
    let mut files = format!(
        "{present} present ({}), {pending} pending ({})",
        bytes_text(present_bytes),
        bytes_text(pending_bytes)
    );
    if kept > 0 {
        files.push_str(&format!(", {kept} kept"));
    }
    let mut lines = vec![
        Line::from(vec![
            Span::raw("Kit at "),
            Span::styled(state.path.display().to_string(), bold()),
        ]),
        Line::raw(""),
        row(
            "Catalog",
            format!("{tier}, revision {}", lock.catalog.revision),
        ),
        row(
            "Profiles",
            lock.profiles
                .iter()
                .map(|profile| format!("{} ({})", profile.id, profile.label))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        row(
            "Platforms",
            lock.client
                .platforms
                .iter()
                .map(kebab_name)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        row(
            "Entries",
            lock.selection
                .iter()
                .map(|selection| format!("{} {}", kebab_name(&selection.slot), selection.entry))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        row(
            "Storage",
            format!(
                "{} drive, {} reserved",
                bytes_text(lock.storage.capacity_bytes),
                bytes_text(lock.storage.reserve_bytes)
            ),
        ),
        row("Files", files),
        Line::raw(""),
        heading("Actions"),
    ];
    for (n, action) in actions(lock).into_iter().enumerate() {
        let text = match action {
            Action::ContinueSync => format!(
                "Continue the sync: {pending} pending files, {}",
                bytes_text(pending_bytes)
            ),
            Action::CheckUpdates => "Check for updates".to_owned(),
            Action::Verify => "Verify every file offline".to_owned(),
            Action::NewKit => "Plan a new kit in another folder".to_owned(),
        };
        let line = Line::from(vec![Span::styled("  › ", accent()), Span::raw(text)]);
        lines.push(if n == state.cursor {
            line.patch_style(selected())
        } else {
            line
        });
    }
    lines.push(Line::raw(""));
    match &state.verified {
        _ if state.verifying => lines.push(Line::styled("Verifying...", dim())),
        None => {}
        Some(Err(error)) => lines.push(Line::styled(format!("Verify failed: {error}"), bad())),
        Some(Ok(report)) => {
            let summary = format!(
                "{} files ok, {} missing, {} corrupt, {} pending, {} extra",
                report.ok,
                report.missing.len(),
                report.corrupt.len(),
                report.pending.len(),
                report.extra.len()
            );
            if report.is_valid() {
                lines.push(Line::styled(summary, good()));
            } else {
                lines.push(Line::styled(summary, bad()));
                lines.push(Line::styled(
                    "The kit does not match its lock. Bad files are marked for repair: sync the kit to download them again.",
                    bad(),
                ));
            }
        }
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}
