//! Step 1: the machines the kit serves. Maps to `--profile`, `--template` and
//! `--extra-platform`.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use svalbard_schema::{Gpu, HostProfile, Platform};

use super::app::{App, Load, Notice, Screen};
use super::ui::{self, accent, bad, checkbox, dim, heading, selected};
use super::worker::Task;
use crate::host::kebab_name;
use crate::plan::shared_id;

pub struct State {
    pub machine: bool,
    /// One per catalog template, in catalog order.
    pub templates: Vec<bool>,
    /// One per [`Platform::ALL`].
    pub extra: [bool; 4],
    pub cursor: usize,
}

impl State {
    pub fn new(machine: bool) -> Self {
        Self {
            machine,
            templates: Vec::new(),
            extra: [false; 4],
            cursor: 0,
        }
    }

    /// This machine, the templates, then the extra platforms.
    fn rows(&self) -> usize {
        1 + self.templates.len() + Platform::ALL.len()
    }
}

impl App {
    pub(super) fn profiles_key(&mut self, key: KeyEvent) {
        let rows = self.profiles.rows();
        let state = &mut self.profiles;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => state.cursor = state.cursor.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => state.cursor = (state.cursor + 1).min(rows - 1),
            KeyCode::Char(' ') => {
                let templates = state.templates.len();
                match state.cursor {
                    0 if self.this_machine.is_ok() => state.machine = !state.machine,
                    0 => {}
                    n if n <= templates => state.templates[n - 1] = !state.templates[n - 1],
                    n => state.extra[n - 1 - templates] = !state.extra[n - 1 - templates],
                }
            }
            KeyCode::Char('r') if matches!(self.catalog, Load::Failed(_)) => {
                self.catalog = Load::Loading;
                self.queue(Task::FetchCatalog {
                    url: self.config.catalog_url.clone(),
                });
            }
            KeyCode::Enter => self.profiles_next(),
            _ => {}
        }
    }

    fn profiles_next(&mut self) {
        if self.signed().is_none() {
            self.notice = Some(Notice::Error("wait for the catalog to load".to_owned()));
            return;
        }
        let profiles = self.chosen_profiles();
        if profiles.is_empty() {
            self.notice = Some(Notice::Error("pick at least one profile".to_owned()));
        } else if let Some(id) = shared_id(&profiles) {
            self.notice = Some(Notice::Error(format!(
                "two profiles share the id `{id}`, pick only one of them"
            )));
        } else {
            self.screen = Screen::Storage;
        }
    }
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let state = &app.profiles;
    let mut lines = vec![
        Line::raw("Who uses this kit? Pick every machine it should run on."),
        Line::raw(""),
        heading("This machine"),
    ];
    let row = |n: usize, spans: Vec<Span<'static>>| {
        let line = Line::from(spans);
        if n == state.cursor {
            line.patch_style(selected())
        } else {
            line
        }
    };
    let mut cursor_line = 0;
    let mut push = |lines: &mut Vec<Line<'static>>, n: usize, spans| {
        if n == state.cursor {
            cursor_line = lines.len();
        }
        lines.push(row(n, spans));
    };
    match &app.this_machine {
        Ok(profile) => {
            let mut spans = vec![
                Span::raw("  "),
                checkbox(state.machine),
                Span::raw(format!("{:<16}", profile.id)),
            ];
            spans.extend(profile_spans(profile));
            push(&mut lines, 0, spans);
        }
        Err(error) => push(
            &mut lines,
            0,
            vec![
                Span::raw("  "),
                Span::styled("[-] ", dim()),
                Span::styled(error.clone(), bad()),
            ],
        ),
    }
    lines.push(Line::raw(""));
    lines.push(heading("Catalog templates"));
    match &app.catalog {
        Load::Loading => lines.push(Line::styled(
            format!("  Loading the catalog from {}", app.config.catalog_url),
            dim(),
        )),
        Load::Failed(error) => {
            lines.push(Line::styled(format!("  {error}"), bad()));
            lines.push(Line::styled("  Press r to try again.", dim()));
        }
        Load::Ready(signed) => {
            for (n, template) in signed.catalog.profiles.iter().enumerate() {
                let profile = HostProfile {
                    id: template.id.clone(),
                    template: Some(template.id.clone()),
                    label: template.label.clone(),
                    platform: template.platform,
                    ram_gb: template.ram_gb,
                    vram_gb: template.vram_gb,
                    unified_gb: template.unified_gb,
                    gpu: template.gpu,
                };
                let mut spans = vec![
                    Span::raw("  "),
                    checkbox(state.templates[n]),
                    Span::raw(format!("{:<16}", template.id)),
                ];
                spans.extend(profile_spans(&profile));
                push(&mut lines, n + 1, spans);
            }
        }
    }
    lines.push(Line::raw(""));
    lines.push(heading("Extra platforms"));
    lines.push(Line::styled(
        "  Runners and svalbard builds only, for machines you do not know yet.",
        dim(),
    ));
    let covered: Vec<Platform> = app
        .chosen_profiles()
        .iter()
        .map(|profile| profile.platform)
        .collect();
    for (n, platform) in Platform::ALL.into_iter().enumerate() {
        let mut spans = vec![
            Span::raw("  "),
            checkbox(state.extra[n]),
            Span::raw(format!("{:<16}", kebab_name(&platform))),
        ];
        if covered.contains(&platform) {
            spans.push(Span::styled("covered by a profile", dim()));
        }
        push(&mut lines, 1 + state.templates.len() + n, spans);
    }
    ui::render_lines(frame, area, lines, cursor_line);
}

/// Platform, memory and GPU of a profile, then its label.
pub fn profile_spans(profile: &HostProfile) -> Vec<Span<'static>> {
    let memory = match (profile.vram_gb, profile.unified_gb) {
        (Some(vram), _) => format!("{vram} GB VRAM"),
        (None, Some(unified)) => format!("{unified} GB unified"),
        (None, None) => "no GPU memory".to_owned(),
    };
    let gpu = match profile.gpu {
        Gpu::None => "no GPU".to_owned(),
        gpu => kebab_name(&gpu),
    };
    vec![
        Span::styled(format!("{:<13}", kebab_name(&profile.platform)), accent()),
        Span::raw(format!("{:>6} RAM  ", format!("{} GB", profile.ram_gb))),
        Span::raw(format!("{memory:<15} {gpu:<7} ")),
        Span::styled(profile.label.clone(), dim()),
    ]
}
