//! The frame around every screen, and the styles. Colors are the terminal's own: `Reset` and
//! the named ANSI colors, so light and dark themes both stay readable.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::app::{App, Notice, Screen};
use super::{kit, license, profiles, review, slots, storage, sync, update};

pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

pub fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

pub fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

pub fn good() -> Style {
    Style::new().fg(Color::Green)
}

pub fn bad() -> Style {
    Style::new().fg(Color::Red)
}

pub fn warn() -> Style {
    Style::new().fg(Color::Yellow)
}

pub fn accent() -> Style {
    Style::new().fg(Color::Cyan)
}

pub fn selected() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

/// Draws the whole wizard.
pub fn render(app: &App, frame: &mut Frame) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        frame.render_widget(
            Paragraph::new(format!(
                "svalbard needs at least {MIN_WIDTH}x{MIN_HEIGHT}, this terminal is {}x{}",
                area.width, area.height
            ))
            .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let footer = footer_lines(app);
    let [header, body, foot] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Fill(1),
        Constraint::Length(footer.len() as u16),
    ])
    .areas(area);
    frame.render_widget(header_line(app), header);
    let body = body.inner(ratatui::layout::Margin::new(1, 0));
    match app.screen {
        Screen::Profiles => profiles::render(app, frame, body),
        Screen::Storage => storage::render(app, frame, body),
        Screen::Slots => slots::render(app, frame, body),
        Screen::Review => review::render(app, frame, body),
        Screen::Sync => sync::render(app, frame, body),
        Screen::License => license::render(app, frame, body),
        Screen::Kit => kit::render(app, frame, body),
        Screen::Update => update::render(app, frame, body),
    }
    frame.render_widget(Paragraph::new(footer), foot);
}

fn header_line(app: &App) -> Line<'static> {
    let mut spans = vec![Span::styled(" svalbard ", bold()), Span::raw("  ")];
    if Screen::STEPS.contains(&app.screen) {
        for (n, step) in Screen::STEPS.into_iter().enumerate() {
            if n > 0 {
                spans.push(Span::styled(" › ", dim()));
            }
            let style = if step == app.screen {
                bold().add_modifier(Modifier::REVERSED)
            } else {
                dim()
            };
            spans.push(Span::styled(format!(" {} ", step.title()), style));
        }
    } else {
        spans.push(Span::styled(
            format!(" {} ", app.screen.title()),
            bold().add_modifier(Modifier::REVERSED),
        ));
    }
    if app.pro {
        spans.push(Span::raw("  "));
        spans.push(Span::styled("Pro", good()));
    }
    Line::from(spans)
}

fn footer_lines(app: &App) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    match &app.notice {
        Some(Notice::Error(text)) => lines.push(Line::styled(format!(" {text}"), bad())),
        None => {}
    }
    if app.help {
        lines.push(Line::styled(
            " Every choice maps to a `svalbard plan` flag; the review step prints the commands.",
            dim(),
        ));
        lines.push(Line::styled(
            " Nothing is written before the sync starts. A cut sync resumes on the next run.",
            dim(),
        ));
    }
    let mut keys: Vec<(&str, &str)> = match app.screen {
        Screen::Profiles => vec![("↑↓", "move"), ("space", "toggle"), ("enter", "next")],
        Screen::Storage if app.typing() => vec![
            ("↑↓", "field"),
            ("type", "edit"),
            ("enter", "next"),
            ("esc", "back"),
        ],
        Screen::Storage => vec![("↑↓", "move"), ("enter", "use volume"), ("esc", "back")],
        Screen::Slots => vec![
            ("↑↓", "move"),
            ("space", "toggle"),
            ("enter", "review"),
            ("esc", "back"),
        ],
        Screen::Review => vec![("↑↓", "scroll"), ("enter", "sync"), ("esc", "back")],
        Screen::Sync if app.sync.as_ref().is_some_and(sync::State::finished) => {
            vec![("enter", "open kit")]
        }
        Screen::Sync => vec![],
        Screen::License => vec![
            ("↑↓", "move"),
            ("space", "toggle"),
            ("enter", "activate"),
            ("esc", "back"),
        ],
        Screen::Kit => vec![("↑↓", "move"), ("enter", "run")],
        Screen::Update if app.update.as_ref().is_some_and(update::State::ready) => {
            vec![("↑↓", "scroll"), ("enter", "apply"), ("esc", "back")]
        }
        Screen::Update => vec![("esc", "back")],
    };
    if app.license_reachable() && !app.typing() {
        keys.push(("L", "license"));
    }
    if app.typing() {
        keys.push(("ctrl-c", "quit"));
    } else {
        keys.push(("?", "help"));
        keys.push((
            "q",
            if app.screen == Screen::Sync && !app.sync.as_ref().is_some_and(sync::State::finished) {
                "quit, sync resumes next run"
            } else {
                "quit"
            },
        ));
    }
    let mut spans = vec![Span::raw(" ")];
    for (key, action) in keys {
        spans.push(Span::styled(key.to_owned(), bold()));
        spans.push(Span::styled(format!(" {action}   "), dim()));
    }
    lines.push(Line::from(spans));
    lines
}

/// `[x]` or `[ ]`.
pub fn checkbox(on: bool) -> Span<'static> {
    if on {
        Span::styled("[x] ", accent())
    } else {
        Span::raw("[ ] ")
    }
}

/// A labelled text input. The focused one shows a block cursor.
pub fn field(label: &str, value: &str, focused: bool, hint: &str) -> Line<'static> {
    let marker = if focused { "› " } else { "  " };
    let label_style = if focused { bold() } else { Style::new() };
    let mut spans = vec![
        Span::styled(marker.to_owned(), accent()),
        Span::styled(format!("{label:<13}"), label_style),
        Span::styled(
            value.to_owned(),
            if focused { bold() } else { Style::new() },
        ),
    ];
    if focused {
        spans.push(Span::styled(" ", selected()));
    }
    if !hint.is_empty() {
        spans.push(Span::styled(format!("   {hint}"), dim()));
    }
    Line::from(spans)
}

/// A heading inside a screen.
pub fn heading(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), bold())
}

/// Rows of `lines` that keep `cursor` in view within `height`.
pub fn scroll_offset(cursor: usize, height: usize) -> usize {
    (cursor + 1).saturating_sub(height)
}

/// Renders `lines` as a paragraph, scrolled so line `cursor` is visible.
pub fn render_lines(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>, cursor: usize) {
    let offset = scroll_offset(cursor, area.height as usize) as u16;
    frame.render_widget(Paragraph::new(lines).scroll((offset, 0)), area);
}
