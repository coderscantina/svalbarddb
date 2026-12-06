//! Test-only SVG export of a rendered buffer, with a dark and a light terminal palette.

use std::fmt::Write;

use ratatui::buffer::{Buffer, Cell};
use ratatui::style::{Color, Modifier};

pub struct Palette {
    pub name: &'static str,
    fg: &'static str,
    bg: &'static str,
    /// The 16 ANSI colors, normal then bright.
    ansi: [&'static str; 16],
}

pub const DARK: Palette = Palette {
    name: "dark",
    fg: "#cccccc",
    bg: "#1e1e1e",
    ansi: [
        "#000000", "#cd3131", "#0dbc79", "#e5e510", "#2472c8", "#bc3fbc", "#11a8cd", "#e5e5e5",
        "#666666", "#f14c4c", "#23d18b", "#f5f543", "#3b8eea", "#d670d6", "#29b8db", "#ffffff",
    ],
};

pub const LIGHT: Palette = Palette {
    name: "light",
    fg: "#333333",
    bg: "#ffffff",
    ansi: [
        "#000000", "#cd3131", "#00bc00", "#949800", "#0451a5", "#bc05bc", "#0598bc", "#555555",
        "#666666", "#cd3131", "#14ce14", "#b5ba00", "#0451a5", "#bc05bc", "#0598bc", "#a5a5a5",
    ],
};

const CELL_WIDTH: f64 = 8.4;
const CELL_HEIGHT: f64 = 18.0;

impl Palette {
    fn color(&self, color: Color, default: &'static str) -> &'static str {
        let index = match color {
            Color::Reset => return default,
            Color::Black => 0,
            Color::Red => 1,
            Color::Green => 2,
            Color::Yellow => 3,
            Color::Blue => 4,
            Color::Magenta => 5,
            Color::Cyan => 6,
            Color::Gray => 7,
            Color::DarkGray => 8,
            Color::LightRed => 9,
            Color::LightGreen => 10,
            Color::LightYellow => 11,
            Color::LightBlue => 12,
            Color::LightMagenta => 13,
            Color::LightCyan => 14,
            Color::White => 15,
            other => panic!("the wizard uses only named colors, found {other:?}"),
        };
        self.ansi[index]
    }

    /// Foreground, background and whether the cell's background differs from the terminal's.
    fn resolve(&self, cell: &Cell) -> (&'static str, &'static str) {
        let fg = self.color(cell.fg, self.fg);
        let bg = self.color(cell.bg, self.bg);
        if cell.modifier.contains(Modifier::REVERSED) {
            (bg, fg)
        } else {
            (fg, bg)
        }
    }
}

/// The buffer as an SVG of monospace text runs on their background.
pub fn render(buffer: &Buffer, palette: &Palette) -> String {
    let area = buffer.area;
    let width = f64::from(area.width) * CELL_WIDTH;
    let height = f64::from(area.height) * CELL_HEIGHT;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n\
         <style>text{{font-family:Menlo,'DejaVu Sans Mono',monospace;font-size:14px;white-space:pre}}</style>\n\
         <rect width=\"100%\" height=\"100%\" fill=\"{}\"/>\n",
        palette.bg
    );
    for y in 0..area.height {
        let mut x = 0;
        while x < area.width {
            let first = &buffer[(x, y)];
            let key = (palette.resolve(first), first.modifier);
            let start = x;
            let mut text = String::new();
            while x < area.width {
                let cell = &buffer[(x, y)];
                if (palette.resolve(cell), cell.modifier) != key {
                    break;
                }
                text.push_str(cell.symbol());
                x += 1;
            }
            let ((fg, bg), modifier) = key;
            let left = f64::from(start) * CELL_WIDTH;
            let top = f64::from(y) * CELL_HEIGHT;
            let run = f64::from(x - start) * CELL_WIDTH;
            if bg != palette.bg {
                let _ = writeln!(
                    svg,
                    "<rect x=\"{left}\" y=\"{top}\" width=\"{run}\" height=\"{CELL_HEIGHT}\" fill=\"{bg}\"/>"
                );
            }
            if text.trim().is_empty() {
                continue;
            }
            let weight = if modifier.contains(Modifier::BOLD) {
                " font-weight=\"bold\""
            } else {
                ""
            };
            let opacity = if modifier.contains(Modifier::DIM) {
                " fill-opacity=\"0.6\""
            } else {
                ""
            };
            let _ = writeln!(
                svg,
                "<text xml:space=\"preserve\" x=\"{left}\" y=\"{}\" textLength=\"{run}\" lengthAdjust=\"spacingAndGlyphs\" fill=\"{fg}\"{weight}{opacity}>{}</text>",
                top + 14.0,
                escape(&text)
            );
        }
    }
    svg.push_str("</svg>\n");
    svg
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
