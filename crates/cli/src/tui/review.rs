//! Step 4: the plan in short, and the commands that build the same kit without the wizard.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::app::{App, Screen};
use super::sync;
use super::ui::{accent, bold, dim, heading};
use super::worker::Task;
use crate::host::kebab_name;
use crate::plan::bytes_text;
use svalbard_core::license::DEFAULT_API_URL;
use svalbard_schema::Tier;

#[derive(Default)]
pub struct State {
    pub scroll: u16,
}

impl App {
    pub(super) fn review_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.review.scroll = self.review.scroll.saturating_sub(1)
            }
            KeyCode::Down | KeyCode::Char('j') => self.review.scroll += 1,
            KeyCode::Esc => self.screen = Screen::Slots,
            KeyCode::Enter => self.start_sync(),
            _ => {}
        }
    }

    fn start_sync(&mut self) {
        let (Some(plan), Some(signed), Some(resolved)) = (
            self.planned_lock(),
            self.signed().cloned(),
            self.storage.resolved.as_ref(),
        ) else {
            return;
        };
        let kit = resolved.kit.clone();
        self.sync = Some(sync::State::new(kit.clone()));
        self.queue(Task::Sync {
            kit,
            plan: Some(Box::new(plan)),
            catalog: signed,
        });
        self.screen = Screen::Sync;
    }

    /// The CLI commands that make the same choices, one per line.
    pub fn commands(&self) -> Vec<String> {
        let Some(resolved) = &self.storage.resolved else {
            return Vec::new();
        };
        // The Pro catalog the API handed out has no fixed URL: `plan` and `sync` ask for it
        // themselves. Anything else is named, so a license on this machine changes nothing.
        let pro_from_api = !self.catalog_url_given()
            && self
                .signed()
                .is_some_and(|signed| signed.catalog.tier == Tier::Pro);
        let source = if !pro_from_api {
            vec!["--catalog-url".to_owned(), self.config.catalog_url.clone()]
        } else if self.config.api != DEFAULT_API_URL {
            vec!["--api".to_owned(), self.config.api.clone()]
        } else {
            Vec::new()
        };
        let templates: Vec<String> = self
            .chosen_profiles()
            .into_iter()
            .filter_map(|profile| profile.template)
            .collect();
        let machine = self.profiles.machine && self.this_machine.is_ok();
        // Without profiles or templates, `plan` plans for the machine it runs on.
        let machine_file = machine && !templates.is_empty();
        let kit = resolved.kit.display().to_string();
        let capacity = self.storage.capacity.trim();
        let reserve = self.storage.reserve.trim();

        let mut lines = Vec::new();
        if machine_file {
            lines.push("svalbard host --json > this-machine.json".to_owned());
        }
        if capacity.is_empty() && !resolved.kit.exists() {
            lines.push(format!("mkdir -p {}", quote(&kit)));
        }
        let mut plan: Vec<String> = vec!["svalbard".into(), "plan".into()];
        plan.extend(
            self.slots
                .selected
                .iter()
                .map(|selection| match &selection.variant {
                    Some(variant) => format!("{}:{variant}", selection.entry),
                    None => selection.entry.clone(),
                }),
        );
        plan.extend(source.iter().cloned());
        for template in templates {
            plan.extend(["--template".into(), template]);
        }
        if machine_file {
            plan.extend(["--profile".into(), "this-machine.json".into()]);
        }
        for platform in self.extra_platforms() {
            plan.extend(["--extra-platform".into(), kebab_name(&platform)]);
        }
        if capacity.is_empty() {
            plan.extend(["--target".into(), kit.clone()]);
        } else {
            plan.extend(["--capacity".into(), capacity.into()]);
        }
        if !reserve.is_empty() {
            plan.extend(["--reserve".into(), reserve.into()]);
        }
        for lang in &resolved.languages {
            plan.extend(["--lang".into(), lang.clone()]);
        }
        plan.push("--json".into());
        lines.push(format!("{} > plan.json", join(&plan)));
        let mut sync: Vec<String> = ["svalbard", "sync", "--kit"].map(String::from).into();
        sync.extend([kit, "--plan".into(), "plan.json".into()]);
        sync.extend(source);
        lines.push(join(&sync));
        lines
    }
}

fn join(args: &[String]) -> String {
    args.iter()
        .map(|arg| quote(arg))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Quotes `arg` for a POSIX shell when it needs it.
pub(super) fn quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if plain {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let (Some(plan), Some(resolved)) = (&app.slots.plan, &app.storage.resolved) else {
        return;
    };
    let profiles = app.chosen_profiles();
    let row = |label: &str, value: String| {
        Line::from(vec![
            Span::styled(format!("  {label:<12}"), dim()),
            Span::raw(value),
        ])
    };
    let mut lines = vec![
        Line::raw("Check the plan. Enter writes it to the kit folder and starts the downloads."),
        Line::raw(""),
        row("Kit folder", resolved.kit.display().to_string()),
        row(
            "Profiles",
            profiles
                .iter()
                .map(|profile| format!("{} ({})", profile.id, profile.label))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        row(
            "Platforms",
            plan.platforms
                .iter()
                .map(kebab_name)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        row(
            "Entries",
            plan.items
                .iter()
                .map(|item| item.selection.entry.clone())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        row(
            "Files",
            format!(
                "{} files and {} svalbard builds",
                plan.files.len(),
                plan.platforms.len()
            ),
        ),
        row(
            "Drive",
            format!(
                "{} of {} used ({} drive, {} reserved)",
                bytes_text(plan.used_bytes()),
                bytes_text(plan.budget_bytes),
                bytes_text(resolved.storage.capacity_bytes),
                bytes_text(resolved.storage.reserve_bytes)
            ),
        ),
        row("Languages", resolved.languages.join(", ")),
        Line::raw(""),
        heading("The same kit from the command line"),
    ];
    for command in app.commands() {
        lines.push(Line::from(vec![
            Span::styled("  $ ", dim()),
            Span::styled(command, accent()),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "Enter starts the sync. Nothing is written before that.",
        bold(),
    ));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((app.review.scroll, 0)),
        area,
    );
}
