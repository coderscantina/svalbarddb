//! Step 5: download progress, then the offline verify. Quitting is safe: the next sync
//! resumes where this one stopped.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{LineGauge, Paragraph, Wrap};
use svalbard_core::sync::{Event, Report};
use svalbard_core::verify;

use super::app::App;
use super::ui::{accent, bad, bold, dim, good, heading, warn};
use super::worker::Msg;
use crate::host::kebab_name;
use crate::plan::bytes_text;

/// Retries and failures shown at once.
const RECENT: usize = 4;

pub struct State {
    pub kit: PathBuf,
    files: usize,
    total: u64,
    received: u64,
    started: Option<Instant>,
    elapsed: Option<Duration>,
    /// Downloads in flight, with their sizes.
    active: Vec<(String, u64)>,
    done: usize,
    retries: Vec<String>,
    failed: Vec<String>,
    synced: Option<Result<Report, String>>,
    verified: Option<Result<verify::Report, String>>,
}

impl State {
    pub fn new(kit: PathBuf) -> Self {
        Self {
            kit,
            files: 0,
            total: 0,
            received: 0,
            started: None,
            elapsed: None,
            active: Vec::new(),
            done: 0,
            retries: Vec::new(),
            failed: Vec::new(),
            synced: None,
            verified: None,
        }
    }

    /// The sync stopped, or it finished and the kit is verified.
    pub fn finished(&self) -> bool {
        matches!(self.synced, Some(Err(_))) || self.verified.is_some()
    }

    /// Whether the kit verified valid.
    #[cfg(test)]
    pub fn is_valid(&self) -> bool {
        matches!(&self.verified, Some(Ok(report)) if report.is_valid())
    }

    pub fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::SyncStarted { files, bytes } => {
                self.files = files;
                self.total = bytes;
                self.started = Some(Instant::now());
            }
            Msg::Sync(event) => self.event(event),
            Msg::Synced(result) => {
                self.elapsed = self.started.map(|started| started.elapsed());
                self.active.clear();
                self.synced = Some(result);
            }
            _ => {}
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Start {
                path,
                size,
                resume_from,
            } => {
                self.received += resume_from;
                self.active.push((path, size));
            }
            Event::Bytes(count) => self.received += count,
            Event::Done { path } => {
                self.active.retain(|(active, _)| *active != path);
                self.done += 1;
            }
            Event::Retry {
                path,
                attempt,
                error,
            } => self
                .retries
                .push(format!("retry {attempt} {path}: {error}")),
            Event::Failed { path, error } => {
                self.active.retain(|(active, _)| *active != path);
                self.failed.push(format!("{path}: {error}"));
            }
        }
    }

    pub fn verified(&mut self, report: Result<verify::Report, String>) {
        self.verified = Some(report);
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
            .or_else(|| self.started.map(|started| started.elapsed()))
            .unwrap_or_default()
    }

    fn rate(&self) -> u64 {
        (self.received as f64 / self.elapsed().as_secs_f64().max(0.001)) as u64
    }
}

impl App {
    pub(super) fn sync_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Enter
            && let Some(sync) = self.sync.as_ref().filter(|sync| sync.finished())
        {
            self.open_kit(sync.kit.clone());
        }
    }
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let Some(state) = &app.sync else {
        return;
    };
    let [title, gauge, stats, body] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Fill(1),
    ])
    .areas(area);
    let verb = if state.synced.is_some() {
        "Synced"
    } else {
        "Syncing"
    };
    frame.render_widget(
        Line::from(vec![
            Span::raw(format!("{verb} ")),
            Span::styled(state.kit.display().to_string(), bold()),
        ]),
        title,
    );
    let ratio = if state.total == 0 {
        if state.synced.is_some() { 1.0 } else { 0.0 }
    } else {
        (state.received as f64 / state.total as f64).min(1.0)
    };
    frame.render_widget(
        LineGauge::default()
            .ratio(ratio)
            .label(format!(
                "{} of {} ",
                bytes_text(state.received.min(state.total)),
                bytes_text(state.total)
            ))
            .filled_style(accent())
            .unfilled_style(dim()),
        gauge,
    );
    frame.render_widget(
        Line::styled(
            format!(
                "{} of {} files, {}/s, {} retries, {} failed",
                state.done,
                state.files,
                bytes_text(state.rate()),
                state.retries.len(),
                state.failed.len()
            ),
            dim(),
        ),
        stats,
    );

    let mut lines = Vec::new();
    if !state.active.is_empty() {
        lines.push(heading("Downloading"));
        for (path, size) in &state.active {
            lines.push(Line::raw(format!("  {path}  {}", bytes_text(*size))));
        }
        lines.push(Line::raw(""));
    }
    if !state.retries.is_empty() {
        lines.push(heading("Retries"));
        let skip = state.retries.len().saturating_sub(RECENT);
        lines.extend(
            state.retries[skip..]
                .iter()
                .map(|retry| Line::styled(format!("  {retry}"), warn())),
        );
        lines.push(Line::raw(""));
    }
    if !state.failed.is_empty() {
        lines.push(heading("Failed"));
        let skip = state.failed.len().saturating_sub(RECENT);
        lines.extend(
            state.failed[skip..]
                .iter()
                .map(|failed| Line::styled(format!("  {failed}"), bad())),
        );
        lines.push(Line::raw(""));
    }
    lines.extend(outcome(state));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
}

/// The sync report and the verify result, worded as `svalbard sync` and `verify` print them.
fn outcome(state: &State) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let report = match &state.synced {
        None => return lines,
        Some(Err(error)) => {
            lines.push(Line::styled(format!("The sync stopped: {error}"), bad()));
            lines.push(again(state));
            return lines;
        }
        Some(Ok(report)) => report,
    };
    lines.push(Line::raw(format!(
        "Downloaded {} files, {} in {:.1} s, {}/s",
        report.downloaded.len(),
        bytes_text(state.received),
        state.elapsed().as_secs_f64(),
        bytes_text(state.rate()),
    )));
    if !report.found.is_empty() {
        lines.push(Line::raw(format!(
            "{} files were already on the kit",
            report.found.len()
        )));
    }
    if !report.missing_binaries.is_empty() {
        let names: Vec<String> = report.missing_binaries.iter().map(kebab_name).collect();
        lines.push(Line::styled(
            format!(
                "No svalbard build in bin/ for {}. Run sync from a machine of that platform to add it.",
                names.join(", ")
            ),
            warn(),
        ));
    }
    if !report.failed.is_empty() {
        lines.push(Line::styled(
            format!(
                "{} files failed. The rest of the kit is complete; run sync again to retry them",
                report.failed.len()
            ),
            bad(),
        ));
        lines.push(again(state));
    }
    match &state.verified {
        None => lines.push(Line::styled("Verifying the kit offline...", dim())),
        Some(Err(error)) => lines.push(Line::styled(format!("Verify failed: {error}"), bad())),
        Some(Ok(report)) => {
            let summary = format!(
                "Verified: {} files ok, {} missing, {} corrupt, {} pending, {} extra",
                report.ok,
                report.missing.len(),
                report.corrupt.len(),
                report.pending.len(),
                report.extra.len()
            );
            if report.is_valid() {
                lines.push(Line::styled(summary, good()));
                lines.push(Line::styled("The kit matches its lock.", good()));
            } else {
                lines.push(Line::styled(summary, bad()));
                lines.push(Line::styled(
                    "The kit does not match its lock. Bad files are marked for repair: sync the kit to download them again.",
                    bad(),
                ));
            }
        }
    }
    lines
}

fn again(state: &State) -> Line<'static> {
    Line::styled(
        format!(
            "Enter opens the kit to sync again, or run `svalbard sync --kit {}`.",
            state.kit.display()
        ),
        dim(),
    )
}
