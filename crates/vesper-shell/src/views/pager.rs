//! How a bar draws the desktops, in the way that the user chose. The settings draw them too, as a sample.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::Palette;
use vesper_core::bar::Pager;

use super::hint;
use crate::theme::metrics;

/// A desktop to draw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    /// Its number or its name.
    pub mark: String,
    pub active: bool,
    /// Its windows, each one over the ones before it, as parts of the screen.
    pub windows: Vec<Part>,
}

/// From the left, from the top, its width and its height.
pub type Part = (f32, f32, f32, f32);

/// How they are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub pager: Pager,
    /// How many times bigger than in the usual bar.
    pub scale: f32,
}

impl Look {
    /// A desktop without the space around it.
    fn size(&self, cell: &Cell, window: &Window) -> (f32, f32) {
        let (width, height): (f32, f32) = match self.pager {
            Pager::Pictures => (24.0, 14.0),
            Pager::Squares => (13.0, 13.0),
            Pager::Numbers => (20.0, 20.0),
            Pager::Dots if cell.active => (18.0, 6.0),
            Pager::Dots => (6.0, 6.0),
            Pager::One => (26.0, 18.0),
        };
        let (width, height) = ((width * self.scale).round(), (height * self.scale).round());
        // A name needs its own width.
        if !self.pager.writes() || cell.mark.chars().count() < 2 {
            return (width, height);
        }
        let text = hint::text_width(cell.mark.clone(), self.text(), FontWeight::SEMIBOLD, window);
        let least = f32::from(text.ceil()) + 2.0 * metrics::DESKTOP_PADDING;
        (
            least.clamp(width, metrics::DESKTOP_MAX * self.scale),
            height,
        )
    }

    fn text(&self) -> f32 {
        (11.0 * self.scale).round().min(13.0)
    }

    fn gap(&self) -> f32 {
        match self.pager {
            // Each dot has it in its button, which would be too small without it.
            Pager::Dots => 0.0,
            _ => metrics::BAR_GAP,
        }
    }

    /// What takes the pointer of a desktop.
    fn button(&self, cell: &Cell, window: &Window) -> (f32, f32) {
        let (width, height) = self.size(cell, window);
        match self.pager {
            Pager::Dots => (width + 5.0, 20.0 * self.scale),
            _ => (width, height),
        }
    }

    /// Which ones it shows, by their places.
    fn shown(&self, cells: &[Cell]) -> Vec<usize> {
        let places = 0..cells.len();
        match self.pager {
            Pager::One => places.filter(|place| cells[*place].active).collect(),
            _ => places.collect(),
        }
    }

    /// The places of each row.
    fn rows(&self, cells: &[Cell]) -> Vec<Vec<usize>> {
        let shown = self.shown(cells);
        let columns = match self.pager {
            Pager::Pictures | Pager::Squares => shown.len().div_ceil(2),
            _ => shown.len(),
        };
        shown
            .chunks(columns.max(1))
            .map(<[usize]>::to_vec)
            .collect()
    }

    /// How wide all of them are.
    pub fn width(&self, cells: &[Cell], window: &Window) -> f32 {
        let row = |row: &Vec<usize>| {
            let widths = row
                .iter()
                .map(|place| self.button(&cells[*place], window).0);
            widths.sum::<f32>() + row.len().saturating_sub(1) as f32 * self.gap()
        };
        self.rows(cells).iter().map(row).fold(0.0, f32::max)
    }

    /// All of them. `button` gets the place of each one, and the element that it makes a button.
    pub fn draw(
        &self,
        cells: &[Cell],
        window: &Window,
        palette: &Palette,
        button: impl Fn(usize, Div) -> AnyElement,
    ) -> Div {
        let rows = self.rows(cells).into_iter().map(|row| {
            let cells = row.into_iter().map(|place| {
                let cell = &cells[place];
                let (width, height) = self.button(cell, window);
                let space = h_flex()
                    .relative()
                    .flex_none()
                    .justify_center()
                    .w(px(width))
                    .h(px(height))
                    .child(self.cell(cell, self.size(cell, window), palette));
                button(place, space)
            });
            h_flex()
                .gap(px(self.gap()))
                .children(cells.collect::<Vec<_>>())
        });
        v_flex()
            .flex_none()
            .gap(px(metrics::BAR_GAP))
            .children(rows.collect::<Vec<_>>())
    }

    fn cell(&self, cell: &Cell, (width, height): (f32, f32), palette: &Palette) -> Div {
        let (active, full) = (cell.active, !cell.windows.is_empty());
        let (fill, line) = match (self.pager, active) {
            (Pager::Dots, true) | (Pager::Squares, true) => (Some(palette.accent), None),
            (Pager::Dots, false) if full => (Some(palette.fg_muted), None),
            (Pager::Dots, false) => (Some(palette.border_strong), None),
            (_, true) => (Some(palette.accent_subtle), Some(palette.accent)),
            (Pager::Squares, false) if full => (Some(palette.fg_subtle), None),
            (_, false) => (None, Some(palette.fg_subtle)),
        };
        let radius = match self.pager {
            Pager::Pictures | Pager::Squares => 2.0,
            Pager::Numbers => 5.0,
            Pager::Dots => height / 2.0,
            Pager::One => 4.0,
        };
        let windows = cell
            .windows
            .iter()
            .filter(|_| self.pager == Pager::Pictures);
        let windows = windows.map(|(left, top, wide, high)| {
            let (color, around) = match active {
                true => (palette.accent_text, palette.accent_subtle),
                false => (palette.fg_subtle, palette.surface),
            };
            // A line around it, so two that overlap are not one.
            let out = BoxShadow::new(px(0.0), px(0.0), around.opacity(1.0)).spread_radius(px(1.0));
            div()
                .absolute()
                .left(px(left * width))
                .top(px(top * height))
                .w(px((wide * width).max(2.0)))
                .h(px((high * height).max(2.0)))
                .rounded(px(1.0))
                .bg(color)
                .shadow(vec![out])
        });
        let text = match active {
            true => palette.accent_text,
            false => palette.fg_muted,
        };
        h_flex()
            .relative()
            .overflow_hidden()
            .justify_center()
            .w(px(width))
            .h(px(height))
            .rounded(px(radius))
            .when_some(fill, |cell, fill| cell.bg(fill))
            .children(windows.collect::<Vec<_>>())
            .when(self.pager.writes(), |space| {
                space
                    .text_size(px(self.text()))
                    .line_height(px(self.text() + 2.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text)
                    .child(
                        div()
                            .px(px(2.0))
                            .min_w_0()
                            .truncate()
                            .child(cell.mark.clone()),
                    )
            })
            .children(line.map(|line| {
                let wide = if active { 1.5 } else { 1.0 };
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(radius))
                    .border(px(wide))
                    .border_color(line)
            }))
    }
}

/// Some desktops as the ones of the user may be, for the settings.
pub fn sample() -> Vec<Cell> {
    let windows: [&[Part]; 4] = [
        &[
            (0.05, 0.06, 0.56, 0.62),
            (0.6, 0.05, 0.36, 0.4),
            (0.45, 0.38, 0.5, 0.55),
        ],
        &[(0.08, 0.12, 0.84, 0.76)],
        &[],
        &[(0.2, 0.18, 0.55, 0.6)],
    ];
    let cells = windows.into_iter().enumerate();
    let cells = cells.map(|(place, windows)| Cell {
        mark: (place + 1).to_string(),
        active: place == 0,
        windows: windows.to_vec(),
    });
    cells.collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::{Cell, Look, Pager};

    #[test]
    fn they_are_in_their_rows() {
        let rows = |pager, count: usize| {
            let mut cells = vec![Cell::default(); count];
            cells[1].active = true;
            Look { pager, scale: 1.0 }.rows(&cells)
        };
        assert_eq!(rows(Pager::Pictures, 4), [vec![0, 1], vec![2, 3]]);
        assert_eq!(rows(Pager::Squares, 5), [vec![0, 1, 2], vec![3, 4]]);
        assert_eq!(rows(Pager::Pictures, 2), [vec![0], vec![1]]);
        assert_eq!(rows(Pager::Dots, 3), [vec![0, 1, 2]]);
        assert_eq!(rows(Pager::One, 3), [vec![1]]);
    }
}
