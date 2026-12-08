//! Step 3: what goes on the kit. Every toggle replans, so each entry shows the variant every
//! profile gets, the space it adds and whether it fits. When a picked entry does not fit and
//! a smaller variant would, `v` pins that variant. Maps to `plan`'s entry arguments.

use std::collections::HashMap;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, LineGauge, Paragraph, Row, Table, TableState, Wrap};
use svalbard_core::plan::{Hidden, Item, Outcome, Plan, Suggestion};
use svalbard_schema::{Catalog, Entry, Selection, Slot, Status};

use super::app::{App, Notice, Screen};
use super::ui::{accent, bad, bold, dim, good, selected, warn};
use crate::host::kebab_name;
use crate::plan::{bytes_text, hidden_text, item_problems, pick_text, unpinned_text};

#[derive(Default)]
pub struct State {
    /// In the order they were picked, which is the order the planner places them.
    pub selected: Vec<Selection>,
    /// Index into [`offered`].
    pub cursor: usize,
    pub plan: Option<Plan>,
    /// What planning each unselected entry after the selection would do, by entry id.
    pub what_if: HashMap<String, Item>,
}

impl State {
    fn is_selected(&self, id: &str) -> bool {
        self.selected.iter().any(|selection| selection.entry == id)
    }

    /// The planned item of `id`, or what it would be once picked.
    fn item(&self, id: &str) -> Option<&Item> {
        self.plan
            .as_ref()
            .and_then(|plan| plan.items.iter().find(|item| item.selection.entry == id))
            .or_else(|| self.what_if.get(id))
    }
}

/// Entries a new kit can pick, grouped by slot. Runners come with the models that need them.
pub fn offered(catalog: &Catalog) -> Vec<&Entry> {
    let mut entries: Vec<&Entry> = catalog
        .entries
        .iter()
        .filter(|entry| entry.slot != Slot::Runner && entry.status == Status::Active)
        .collect();
    entries.sort_by_key(|entry| entry.slot);
    entries
}

impl App {
    pub(super) fn slots_key(&mut self, key: KeyEvent) {
        let count = self
            .signed()
            .map_or(0, |signed| offered(&signed.catalog).len());
        let state = &mut self.slots;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => state.cursor = state.cursor.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                state.cursor = (state.cursor + 1).min(count.saturating_sub(1))
            }
            KeyCode::Char(' ') => {
                let Some(entry) = self
                    .signed()
                    .and_then(|signed| offered(&signed.catalog).get(self.slots.cursor).copied())
                else {
                    return;
                };
                let selection = Selection {
                    slot: entry.slot,
                    entry: entry.id.clone(),
                    variant: None,
                };
                let selected = &mut self.slots.selected;
                match selected
                    .iter()
                    .position(|picked| picked.entry == selection.entry)
                {
                    Some(index) => {
                        selected.remove(index);
                    }
                    None => selected.push(selection),
                }
                self.replan();
            }
            KeyCode::Char('v') => {
                let Some(id) = self
                    .signed()
                    .and_then(|signed| offered(&signed.catalog).get(self.slots.cursor).copied())
                    .map(|entry| entry.id.clone())
                else {
                    return;
                };
                let Some(variant) = self.slots.item(&id).and_then(smaller_variant) else {
                    return;
                };
                if let Some(selection) = self
                    .slots
                    .selected
                    .iter_mut()
                    .find(|selection| selection.entry == id)
                {
                    selection.variant = Some(variant);
                    self.replan();
                }
            }
            KeyCode::Esc => self.screen = Screen::Storage,
            KeyCode::Enter => self.slots_next(),
            _ => {}
        }
    }

    fn slots_next(&mut self) {
        let Some(plan) = &self.slots.plan else {
            return;
        };
        let left_out: Vec<&str> = plan
            .items
            .iter()
            .filter(|item| !matches!(item.outcome, Outcome::Placed { .. }))
            .map(|item| item.selection.entry.as_str())
            .collect();
        if plan.items.is_empty() {
            self.notice = Some(Notice::Error("pick at least one entry".to_owned()));
        } else if !left_out.is_empty() {
            self.notice = Some(Notice::Error(format!(
                "not on the kit: {}. Drop it or change the storage first",
                left_out.join(", ")
            )));
        } else {
            self.review.scroll = 0;
            self.screen = Screen::Review;
        }
    }

    /// Replans the selection and every entry that could join it.
    pub(super) fn replan(&mut self) {
        let plan = self.plan_with(&self.slots.selected, |plan, _| plan.clone());
        let mut what_if = HashMap::new();
        if let Some(signed) = self.signed() {
            for entry in offered(&signed.catalog) {
                if self.slots.is_selected(&entry.id) {
                    continue;
                }
                let mut selection = self.slots.selected.clone();
                selection.push(Selection {
                    slot: entry.slot,
                    entry: entry.id.clone(),
                    variant: None,
                });
                if let Some(Some(item)) =
                    self.plan_with(&selection, |plan, _| plan.items.last().cloned())
                {
                    what_if.insert(entry.id.clone(), item);
                }
            }
        }
        self.slots.plan = plan;
        self.slots.what_if = what_if;
    }
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let (Some(signed), Some(plan)) = (app.signed(), &app.slots.plan) else {
        return;
    };
    let state = &app.slots;
    let entries = offered(&signed.catalog);
    let profiles = app.chosen_profiles();
    let [intro, table_area, detail_area, gauge_area] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Fill(1),
        Constraint::Length(6),
        Constraint::Length(2),
    ])
    .areas(area);
    frame.render_widget(
        Paragraph::new(
            "What goes on the kit? Space picks an entry; every profile gets the variant that fits it.",
        )
        .wrap(Wrap { trim: true }),
        intro,
    );

    let mut rows = Vec::new();
    let mut cursor_row = 0;
    let mut slot = None;
    for (n, entry) in entries.iter().enumerate() {
        if slot != Some(entry.slot) {
            slot = Some(entry.slot);
            rows.push(
                Row::new([Cell::from(""), Cell::from(kebab_name(&entry.slot))]).style(bold()),
            );
        }
        if n == state.cursor {
            cursor_row = rows.len();
        }
        rows.push(entry_row(state, entry, &profiles));
    }
    let mut widths = vec![Constraint::Length(3), Constraint::Fill(1)];
    widths.extend(
        profiles
            .iter()
            .map(|profile| Constraint::Length(profile.id.len().clamp(8, 14) as u16)),
    );
    widths.extend([Constraint::Length(9), Constraint::Length(13)]);
    let header = Row::new(
        ["", "entry"]
            .into_iter()
            .map(str::to_owned)
            .chain(profiles.iter().map(|profile| profile.id.clone()))
            .chain(["adds".to_owned(), "".to_owned()])
            .map(Cell::from),
    )
    .style(dim());
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(selected());
    let mut table_state = TableState::default().with_selected(Some(cursor_row));
    frame.render_stateful_widget(table, table_area, &mut table_state);

    if let Some(entry) = entries.get(state.cursor) {
        frame.render_widget(detail(state, entry), detail_area);
    }

    let [gauge, note] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(gauge_area);
    let used = plan.used_bytes();
    let storage = app
        .storage
        .resolved
        .as_ref()
        .map(|resolved| resolved.storage);
    let ratio = (used as f64 / plan.budget_bytes.max(1) as f64).min(1.0);
    frame.render_widget(
        LineGauge::default()
            .ratio(ratio)
            .label(format!(
                "Uses {} of {} ",
                bytes_text(used),
                bytes_text(plan.budget_bytes)
            ))
            .filled_style(if used > plan.budget_bytes {
                bad()
            } else {
                accent()
            })
            .unfilled_style(dim()),
        gauge,
    );
    let note_line = match (plan.needed_capacity_bytes, storage) {
        (Some(capacity), _) => Line::styled(
            format!("A {} drive holds all of it.", bytes_text(capacity)),
            warn(),
        ),
        (None, Some(storage)) if !app.pro && needs_pro(state) => Line::styled(
            format!(
                "{} drive, {} reserved. Pro entries need a license: press L.",
                bytes_text(storage.capacity_bytes),
                bytes_text(storage.reserve_bytes)
            ),
            dim(),
        ),
        (None, Some(storage)) => Line::styled(
            format!(
                "{} drive, {} reserved, {} for the svalbard builds.",
                bytes_text(storage.capacity_bytes),
                bytes_text(storage.reserve_bytes),
                bytes_text(plan.client_bytes)
            ),
            dim(),
        ),
        (None, None) => Line::raw(""),
    };
    frame.render_widget(note_line, note);
}

/// The one variant a too-big item's "smaller variant" suggestion gives every profile, which
/// pinning acts on. `None` when the profiles would need different variants.
fn smaller_variant(item: &Item) -> Option<String> {
    let Outcome::TooBig { suggestions, .. } = &item.outcome else {
        return None;
    };
    let picks = suggestions.iter().find_map(|suggestion| match suggestion {
        Suggestion::SmallerVariant { picks, .. } => Some(picks),
        Suggestion::Drop { .. } => None,
    })?;
    let mut variants = picks.iter().filter_map(|pick| pick.variant.as_deref());
    let first = variants.next()?;
    variants
        .all(|variant| variant == first)
        .then(|| first.to_owned())
}

fn needs_pro(state: &State) -> bool {
    state
        .what_if
        .values()
        .chain(state.plan.iter().flat_map(|plan| &plan.items))
        .any(|item| item.outcome == Outcome::Hidden(Hidden::Pro))
}

fn entry_row<'a>(
    state: &State,
    entry: &Entry,
    profiles: &[svalbard_schema::HostProfile],
) -> Row<'a> {
    let picked = state.is_selected(&entry.id);
    let item = state.item(&entry.id);
    let variant = |profile: &str| {
        item.and_then(|item| item.picks.iter().find(|pick| pick.profile == profile))
            .and_then(|pick| pick.variant.clone())
            .unwrap_or_else(|| "-".to_owned())
    };
    let (adds, status, style) = match item.map(|item| &item.outcome) {
        Some(Outcome::Placed { bytes }) if picked => (
            format!("+{}", bytes_text(*bytes)),
            "on the kit".to_owned(),
            good(),
        ),
        Some(Outcome::Placed { bytes }) => {
            (format!("+{}", bytes_text(*bytes)), "fits".to_owned(), dim())
        }
        Some(Outcome::TooBig { bytes, .. }) => (
            bytes_text(*bytes),
            "does not fit".to_owned(),
            if picked { bad() } else { warn() },
        ),
        Some(Outcome::NoFit) => ("".to_owned(), "no fit".to_owned(), warn()),
        Some(Outcome::Hidden(hidden)) => ("".to_owned(), short_hidden(*hidden), dim()),
        None => ("".to_owned(), "".to_owned(), Style::new()),
    };
    let check = if picked {
        Cell::from(Span::styled("[x]", accent()))
    } else {
        Cell::from("[ ]")
    };
    let mut cells = vec![check, Cell::from(entry.name.clone())];
    cells.extend(
        profiles
            .iter()
            .map(|profile| Cell::from(variant(&profile.id))),
    );
    cells.push(Cell::from(Line::from(adds).right_aligned()));
    cells.push(Cell::from(Span::styled(status, style)));
    Row::new(cells)
}

fn short_hidden(hidden: Hidden) -> String {
    match hidden {
        Hidden::Pro => "needs Pro".to_owned(),
        Hidden::Language => "language".to_owned(),
        hidden => hidden_text(hidden),
    }
}

/// The focused entry: its summary, the variant each profile gets and why it is not on the kit.
fn detail<'a>(state: &State, entry: &Entry) -> Paragraph<'a> {
    let picked = state.is_selected(&entry.id);
    let mut lines = vec![Line::styled(entry.summary.clone(), dim())];
    if let Some(item) = state.item(&entry.id) {
        if !item.picks.is_empty() {
            let picks: Vec<String> = item
                .picks
                .iter()
                .map(|pick| format!("{} {}", pick.profile, pick_text(pick)))
                .collect();
            lines.push(Line::raw(format!("Gets {}", picks.join(", "))));
        }
        let problems = item_problems(item);
        match (&item.outcome, picked) {
            (Outcome::Placed { bytes }, false) => lines.push(Line::raw(format!(
                "Picking it adds {}.",
                bytes_text(*bytes)
            ))),
            (Outcome::Placed { .. }, true) => {}
            (_, picked) => {
                let style = if picked { bad() } else { warn() };
                if !picked {
                    lines.push(Line::styled("If you pick it:", style));
                }
                lines.extend(problems.iter().map(|line| {
                    Line::styled(line.strip_prefix("  ").unwrap_or(line).to_owned(), style)
                }));
                if picked && let Some(variant) = smaller_variant(item) {
                    lines.push(Line::styled(format!("Press v to pin {variant}."), accent()));
                }
            }
        }
        if let Some(line) = unpinned_text(item) {
            lines.push(Line::styled(line, warn()));
        }
    }
    Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(dim())
            .title(Span::styled(
                format!(" {} ({}) ", entry.name, entry.id),
                bold(),
            )),
    )
}
