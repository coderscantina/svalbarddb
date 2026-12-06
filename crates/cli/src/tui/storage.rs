//! Step 2: the kit folder and the space it may use. Maps to `--target` or `--capacity`,
//! `--reserve` and `--lang`.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use svalbard_schema::Storage;

use super::app::{App, Config, Notice, Screen};
use super::ui::{self, dim, field, heading, selected};
use crate::plan::{bytes_text, drive_capacity, size};

const FIELDS: usize = 4;

pub struct State {
    pub folder: String,
    pub capacity: String,
    pub reserve: String,
    pub languages: String,
    /// A field, then the mounted volumes.
    pub focus: usize,
    /// Set when the step is done.
    pub resolved: Option<Resolved>,
}

/// The storage choices, checked.
pub struct Resolved {
    /// Absolute.
    pub kit: PathBuf,
    pub storage: Storage,
    pub languages: Vec<String>,
}

impl State {
    pub fn new(config: &Config) -> Self {
        Self {
            folder: config
                .kit
                .as_ref()
                .map(|kit| kit.display().to_string())
                .unwrap_or_default(),
            capacity: String::new(),
            reserve: String::new(),
            languages: config.languages.join(", "),
            focus: 0,
            resolved: None,
        }
    }

    pub fn typing(&self) -> bool {
        self.focus < FIELDS
    }

    fn input(&mut self) -> Option<&mut String> {
        match self.focus {
            0 => Some(&mut self.folder),
            1 => Some(&mut self.capacity),
            2 => Some(&mut self.reserve),
            3 => Some(&mut self.languages),
            _ => None,
        }
    }

    /// Checks every field. The capacity comes from the folder's volume unless one is typed.
    fn resolve(&self) -> Result<Resolved, String> {
        let folder = self.folder.trim();
        if folder.is_empty() {
            return Err("type a kit folder or pick a mounted volume".to_owned());
        }
        let kit = std::path::absolute(expand_home(folder))
            .map_err(|error| format!("kit folder: {error}"))?;
        let capacity_bytes = if self.capacity.trim().is_empty() {
            let existing = kit.ancestors().find(|dir| dir.exists()).unwrap_or(&kit);
            drive_capacity(existing).map_err(|error| format!("{error:#}"))?
        } else {
            size(&self.capacity).map_err(|error| format!("capacity: {error}"))?
        };
        let reserve_bytes = if self.reserve.trim().is_empty() {
            capacity_bytes / 50
        } else {
            size(&self.reserve).map_err(|error| format!("reserve: {error}"))?
        };
        if reserve_bytes >= capacity_bytes {
            return Err("the reserve takes the whole drive".to_owned());
        }
        let languages: Vec<String> = self
            .languages
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|lang| !lang.is_empty())
            .map(str::to_owned)
            .collect();
        if languages.is_empty() {
            return Err("name at least one kit language, such as en".to_owned());
        }
        Ok(Resolved {
            kit,
            storage: Storage {
                capacity_bytes,
                reserve_bytes,
            },
            languages,
        })
    }
}

/// `~` and `~/...` as the home folder.
fn expand_home(path: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    }
}

impl App {
    pub(super) fn storage_key(&mut self, key: KeyEvent) {
        let last = FIELDS + self.config.volumes.len() - 1;
        let state = &mut self.storage;
        match key.code {
            KeyCode::Up | KeyCode::BackTab => state.focus = state.focus.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => state.focus = (state.focus + 1).min(last),
            KeyCode::Char('k') if !state.typing() => state.focus -= 1,
            KeyCode::Char('j') if !state.typing() => state.focus = (state.focus + 1).min(last),
            KeyCode::Char(c) => {
                if let Some(input) = state.input() {
                    input.push(c);
                }
            }
            KeyCode::Backspace => {
                if let Some(input) = state.input() {
                    input.pop();
                }
            }
            KeyCode::Esc => self.screen = Screen::Profiles,
            KeyCode::Enter if !state.typing() => {
                let volume = &self.config.volumes[state.focus - FIELDS];
                state.folder = volume.mount_point.display().to_string();
                state.focus = 0;
            }
            KeyCode::Enter => self.storage_next(),
            _ => {}
        }
    }

    fn storage_next(&mut self) {
        match self.storage.resolve() {
            Err(error) => self.notice = Some(Notice::Error(error)),
            Ok(resolved) if has_lock(&resolved.kit) => self.open_kit(resolved.kit),
            Ok(resolved) => {
                self.storage.resolved = Some(resolved);
                self.screen = Screen::Slots;
                self.refresh_pro();
            }
        }
    }
}

fn has_lock(kit: &Path) -> bool {
    kit.join(svalbard_core::sync::LOCK_FILE).is_file()
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let state = &app.storage;
    let mut lines = vec![
        Line::raw("Where does the kit go, and how much of the drive may it use?"),
        Line::raw(""),
        field(
            "Kit folder",
            &state.folder,
            state.focus == 0,
            "usually the drive root",
        ),
        field(
            "Capacity",
            &state.capacity,
            state.focus == 1,
            "empty: the folder's volume, or a size like 1TB",
        ),
        field(
            "Reserve",
            &state.reserve,
            state.focus == 2,
            "empty: 2% of capacity, kept free",
        ),
        field(
            "Languages",
            &state.languages,
            state.focus == 3,
            "kit languages, comma separated",
        ),
        Line::raw(""),
        heading("Mounted volumes"),
    ];
    if app.config.volumes.is_empty() {
        lines.push(Line::styled("  none found", dim()));
    }
    let mut cursor_line = 0;
    for (n, volume) in app.config.volumes.iter().enumerate() {
        let mut line = Line::from(vec![
            Span::raw(format!("  {:<28}", volume.mount_point.display())),
            Span::raw(format!(
                "{:>10} free of {:>10}  ",
                bytes_text(volume.free_bytes),
                bytes_text(volume.capacity_bytes)
            )),
            Span::styled(
                format!(
                    "{:<6} {}{}",
                    volume.file_system,
                    volume.name,
                    if volume.removable { "  removable" } else { "" }
                ),
                dim(),
            ),
        ]);
        if state.focus == FIELDS + n {
            line = line.patch_style(selected());
            cursor_line = lines.len();
        }
        lines.push(line);
    }
    ui::render_lines(frame, area, lines, cursor_line);
}
