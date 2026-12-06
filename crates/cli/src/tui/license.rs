//! Pro activation. The key's check symbol is validated offline as it is typed; only a valid
//! key goes to the licensing API. Maps to `svalbard activate`.

use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use svalbard_core::license::{DEFAULT_API_URL, Error};
use svalbard_schema::LicenseKey;

use super::app::App;
use super::review::quote;
use super::ui::{accent, bad, checkbox, dim, field, good, selected};
use super::worker::Task;

#[derive(Default)]
pub struct State {
    pub key: String,
    /// Also store the entitlement on the kit.
    pub on_kit: bool,
    /// The key input, then the kit option.
    pub focus: usize,
    pub status: Status,
}

#[derive(Default)]
pub enum Status {
    #[default]
    Idle,
    Activating,
    /// The device label.
    Done(String),
    Failed(String),
}

impl State {
    pub fn typing(&self) -> bool {
        self.focus == 0
    }

    fn is_done(&self) -> bool {
        matches!(self.status, Status::Done(_))
    }
}

/// An activation error worded as `svalbard activate` words it.
pub fn error_text(key: &LicenseKey, error: Error) -> String {
    match error {
        Error::DeviceLimit { active_devices } => format!(
            "{key} is active on {} devices: {}.\nRun `svalbard deactivate` on one of them, then activate again.",
            active_devices.len(),
            active_devices.join(", ")
        ),
        error => error.to_string(),
    }
}

impl App {
    pub(super) fn license_key(&mut self, key: KeyEvent) {
        let kit = self.license_kit().is_some();
        let state = &mut self.license;
        match key.code {
            KeyCode::Up => state.focus = 0,
            KeyCode::Down | KeyCode::Tab if kit => state.focus = 1,
            KeyCode::Char(' ') if state.focus == 1 => state.on_kit = !state.on_kit,
            KeyCode::Char(c) if state.focus == 0 => state.key.push(c),
            KeyCode::Backspace if state.focus == 0 => {
                state.key.pop();
            }
            KeyCode::Esc => self.screen = self.back,
            KeyCode::Enter => self.activate(),
            _ => {}
        }
    }

    /// The kit folder the entitlement can go to: the chosen one, once it exists.
    fn license_kit(&self) -> Option<PathBuf> {
        self.storage
            .resolved
            .as_ref()
            .map(|resolved| resolved.kit.clone())
            .filter(|kit| kit.is_dir())
    }

    fn activate(&mut self) {
        if matches!(self.license.status, Status::Activating) {
            return;
        }
        let Ok(key) = LicenseKey::parse(&self.license.key) else {
            return;
        };
        let kit = self.license_kit().filter(|_| self.license.on_kit);
        self.license.status = Status::Activating;
        self.queue(Task::Activate {
            api: self.config.api.clone(),
            config_dir: self.config.config_dir.clone(),
            kit,
            key,
            label: self
                .config
                .detection
                .hostname
                .clone()
                .unwrap_or_else(|| "svalbard device".to_owned()),
        });
    }

    pub(super) fn activated(&mut self, result: Result<String, String>) {
        self.license.status = match result {
            Ok(label) => Status::Done(label),
            Err(error) => Status::Failed(error),
        };
        self.refresh_pro();
        if self.license.is_done() && !self.catalog_url_given() {
            // Pro entries live in the Pro catalog, which the licensing API hands out.
            let config_dir = self.config.config_dir.clone();
            let kit = self
                .storage
                .resolved
                .as_ref()
                .map_or_else(|| config_dir.clone(), |resolved| resolved.kit.clone());
            self.queue(Task::FetchProCatalog {
                api: self.config.api.clone(),
                config_dir,
                kit,
            });
        }
    }

    /// `svalbard activate` with the same key, kit and API.
    fn activate_command(&self, key: &LicenseKey) -> String {
        let mut command = format!("svalbard activate {key}");
        if let Some(kit) = self.license_kit().filter(|_| self.license.on_kit) {
            command.push_str(&format!(" --kit {}", quote(&kit.display().to_string())));
        }
        if self.config.api != DEFAULT_API_URL {
            command.push_str(&format!(" --api {}", quote(&self.config.api)));
        }
        command
    }
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let state = &app.license;
    let parsed = LicenseKey::parse(&state.key);
    let mut key_line = field("License key", &state.key, state.focus == 0, "");
    key_line.spans.push(Span::raw("   "));
    key_line
        .spans
        .push(match (&parsed, state.key.trim().is_empty()) {
            (_, true) => Span::styled("SVAL-XXXX-XXXX-XXXX", dim()),
            (Ok(_), false) => Span::styled("ok, the check symbol matches", good()),
            (Err(error), false) => Span::styled(error.to_string(), bad()),
        });
    let mut lines = vec![
        Line::raw("Pro unlocks the Pro entries of the catalog on this machine, and on the kit"),
        Line::raw("when the entitlement is stored there. Keys are checked offline before"),
        Line::raw("anything is sent."),
        Line::raw(""),
        key_line,
    ];
    if let Some(kit) = app.license_kit() {
        let mut line = Line::from(vec![
            Span::raw("  "),
            checkbox(state.on_kit),
            Span::raw(format!(
                "Also store the entitlement on the kit at {}",
                kit.display()
            )),
        ]);
        if state.focus == 1 {
            line = line.patch_style(selected());
        }
        lines.push(line);
    }
    lines.push(Line::raw(""));
    if let Ok(key) = &parsed {
        lines.push(Line::from(vec![
            Span::styled("Same as  $ ", dim()),
            Span::styled(app.activate_command(key), accent()),
        ]));
        lines.push(Line::raw(""));
    }
    match &state.status {
        Status::Idle => {}
        Status::Activating => lines.push(Line::styled("Activating...", dim())),
        Status::Done(label) => {
            lines.push(Line::styled(format!("Activated Pro on {label}."), good()));
            lines.push(Line::styled(
                format!("Entitlement saved in {}", app.config.config_dir.display()),
                dim(),
            ));
        }
        Status::Failed(error) => lines.extend(
            error
                .lines()
                .map(|line| Line::styled(line.to_owned(), bad())),
        ),
    }
    lines.push(Line::raw(""));
    lines.push(if app.pro {
        Line::styled("Pro is active: Pro entries are offered.", good())
    } else {
        Line::styled("Pro is not active on this machine.", dim())
    });
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}
