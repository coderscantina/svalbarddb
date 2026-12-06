//! The update diff of an existing kit: what the newest catalog adds, changes, keeps and
//! leaves alone, then the download through the sync screen. Maps to `svalbard update`.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use svalbard_core::license::DEFAULT_API_URL;
use svalbard_core::update::Diff;
use svalbard_schema::LockedFile;

use super::app::{App, Screen};
use super::review::quote;
use super::sync;
use super::ui::{accent, bad, bold, dim, heading, warn};
use super::worker::{Checked, Task, UpdateRequest};
use crate::plan::bytes_text;

pub struct State {
    pub kit: PathBuf,
    pub phase: Phase,
    scroll: u16,
}

pub enum Phase {
    Checking,
    Failed(String),
    Ready(Box<Checked>),
}

impl State {
    pub fn new(kit: PathBuf) -> Self {
        Self {
            kit,
            phase: Phase::Checking,
            scroll: 0,
        }
    }

    pub fn checked(&mut self, result: Result<Box<Checked>, String>) {
        self.phase = match result {
            Ok(checked) => Phase::Ready(checked),
            Err(error) => Phase::Failed(error),
        };
    }

    pub fn ready(&self) -> bool {
        matches!(self.phase, Phase::Ready(_))
    }

    #[cfg(test)]
    pub fn diff(&self) -> Option<&Diff> {
        match &self.phase {
            Phase::Ready(checked) => Some(&checked.diff),
            _ => None,
        }
    }
}

impl App {
    /// Starts the catalog check for the open kit and shows the update screen.
    pub(super) fn check_updates(&mut self) {
        let Some(kit) = &self.kit else {
            return;
        };
        let request = UpdateRequest {
            lock: kit.lock.clone(),
            kit: kit.path.clone(),
            catalog_url: self
                .catalog_url_given()
                .then(|| self.config.catalog_url.clone()),
            api: self.config.api.clone(),
            config_dir: self.config.config_dir.clone(),
            client_build_bytes: self.config.client_build_bytes,
        };
        self.update = Some(State::new(kit.path.clone()));
        self.queue(Task::CheckUpdate(Box::new(request)));
        self.screen = Screen::Update;
    }

    pub(super) fn update_key(&mut self, key: KeyEvent) {
        let Some(state) = &mut self.update else {
            return;
        };
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => state.scroll = state.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                if let Phase::Ready(checked) = &state.phase {
                    let last = lines(&checked.diff, checked.revoked)
                        .len()
                        .saturating_sub(1);
                    state.scroll = (state.scroll + 1).min(last as u16);
                }
            }
            KeyCode::Esc => self.screen = Screen::Kit,
            KeyCode::Enter => {
                if let Phase::Ready(checked) = &state.phase {
                    let kit = state.kit.clone();
                    let task = Task::ApplyUpdate {
                        kit: kit.clone(),
                        diff: Box::new(checked.diff.clone()),
                        catalog: checked.signed.clone(),
                    };
                    self.sync = Some(sync::State::new(kit));
                    self.queue(task);
                    self.screen = Screen::Sync;
                }
            }
            _ => {}
        }
    }

    /// `svalbard update` for the same kit, catalog and API.
    fn update_command(&self, kit: &Path) -> String {
        let mut command = format!(
            "svalbard update --kit {}",
            quote(&kit.display().to_string())
        );
        if self.catalog_url_given() {
            command.push_str(&format!(
                " --catalog-url {}",
                quote(&self.config.catalog_url)
            ));
        }
        if self.config.api != DEFAULT_API_URL {
            command.push_str(&format!(" --api {}", quote(&self.config.api)));
        }
        command
    }
}

/// A heading with count and size, then one line per file with an optional note.
fn group(lines: &mut Vec<Line<'static>>, title: &str, files: &[(&LockedFile, String)]) {
    let total: u64 = files.iter().map(|(file, _)| file.size).sum();
    lines.push(heading(&format!(
        "{title}: {} files, {}",
        files.len(),
        bytes_text(total)
    )));
    for (file, note) in files {
        lines.push(Line::from(vec![
            Span::raw(format!("  {}  {}", file.path, bytes_text(file.size))),
            Span::styled(note.clone(), dim()),
        ]));
    }
    lines.push(Line::raw(""));
}

/// Files with no note.
fn plain(files: &[LockedFile]) -> Vec<(&LockedFile, String)> {
    files.iter().map(|file| (file, String::new())).collect()
}

fn lines(diff: &Diff, revoked: bool) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if revoked {
        lines.push(Line::styled(
            "This Pro license is revoked. Pro entries stay on the kit but no longer update.",
            warn(),
        ));
        lines.push(Line::raw(""));
    }
    lines.push(Line::from(vec![
        Span::raw("Catalog "),
        Span::styled(diff.from_revision.clone(), bold()),
        Span::raw("  to  "),
        Span::styled(diff.to_revision.clone(), bold()),
    ]));
    lines.push(Line::raw(""));
    group(&mut lines, "Added", &plain(&diff.added));
    group(&mut lines, "Changed", &plain(&diff.changed));
    let kept: Vec<_> = diff
        .kept
        .iter()
        .map(|kept| (&kept.file, format!(", {}", kept.reason)))
        .collect();
    group(&mut lines, "Kept", &kept);
    let unchanged: u64 = diff.unchanged.iter().map(|file| file.size).sum();
    lines.push(heading(&format!(
        "Unchanged: {} files, {}",
        diff.unchanged.len(),
        bytes_text(unchanged)
    )));
    lines
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let Some(state) = &app.update else {
        return;
    };
    let checked = match &state.phase {
        Phase::Checking => {
            frame.render_widget(Line::styled("Checking the catalog...", dim()), area);
            return;
        }
        Phase::Failed(error) => {
            let lines = vec![
                Line::styled("The update check failed:", bad()),
                Line::styled(error.clone(), bad()),
                Line::raw(""),
                Line::styled("Esc goes back to the kit.", dim()),
            ];
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
            return;
        }
        Phase::Ready(checked) => checked,
    };
    let diff = &checked.diff;
    let [body, tail] = Layout::vertical([Constraint::Fill(1), Constraint::Length(4)]).areas(area);
    frame.render_widget(
        Paragraph::new(lines(diff, checked.revoked))
            .wrap(Wrap { trim: false })
            .scroll((state.scroll, 0)),
        body,
    );
    let tail_lines = vec![
        Line::styled(
            format!(
                "To download: {} files, {}",
                diff.added.len() + diff.changed.len(),
                bytes_text(diff.download_bytes())
            ),
            bold(),
        ),
        Line::from(vec![
            Span::styled("Same as  $ ", dim()),
            Span::styled(app.update_command(&state.kit), accent()),
        ]),
        Line::styled(
            "Enter applies the update. Kept files stay until `svalbard prune`.",
            dim(),
        ),
    ];
    frame.render_widget(Paragraph::new(tail_lines).wrap(Wrap { trim: false }), tail);
}
