//! A list in parts with a title, where the arrows choose: the one of the launcher, and the one of what was copied.

use std::ops::Range;

use super::start::Marks;
use crate::theme::metrics;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line<I> {
    pub item: I,
    pub marks: Marks,
}

impl<I> From<I> for Line<I> {
    fn from(item: I) -> Self {
        let marks = Vec::new();
        Self { item, marks }
    }
}

/// What the list has, from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row<I, T> {
    Title(T),
    Line(Line<I>),
}

impl<I, T> Row<I, T> {
    fn height(&self) -> f32 {
        match self {
            Row::Title(_) => metrics::LAUNCHER_TITLE,
            Row::Line(_) => metrics::LAUNCHER_LINE,
        }
    }
}

#[derive(Debug)]
pub struct List<I, T> {
    pub(super) rows: Vec<Row<I, T>>,
    /// The row of each line.
    lines: Vec<usize>,
    /// Where each row starts, and the end of the last one.
    tops: Vec<f32>,
    pub selected: usize,
}

impl<I, T> Default for List<I, T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            lines: Vec::new(),
            tops: Vec::new(),
            selected: 0,
        }
    }
}

impl<I: Copy + PartialEq, T> List<I, T> {
    /// Each part with its title. The ones without lines are not there.
    pub fn with(sections: impl IntoIterator<Item = (T, Vec<Line<I>>)>) -> Self {
        let mut list = Self::default();
        for (title, lines) in sections {
            if !lines.is_empty() {
                list.rows.push(Row::Title(title));
            }
            for line in lines {
                list.lines.push(list.rows.len());
                list.rows.push(Row::Line(line));
            }
        }
        let mut top = 0.0;
        list.tops.push(top);
        for row in &list.rows {
            top += row.height();
            list.tops.push(top);
        }
        list
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn chosen(&self) -> Option<I> {
        let row = self.lines.get(self.selected)?;
        match &self.rows[*row] {
            Row::Line(line) => Some(line.item),
            Row::Title(_) => None,
        }
    }

    /// The next line, or the one before. After the last one comes the first.
    pub fn step(&mut self, down: bool) {
        let count = self.lines.len().max(1);
        self.selected = match down {
            true => (self.selected + 1) % count,
            false => (self.selected + count - 1) % count,
        };
    }

    /// Selects the same thing as in another list, when it is still there.
    pub fn select(&mut self, item: Option<I>) {
        let is =
            |row: &usize| matches!(&self.rows[*row], Row::Line(line) if Some(line.item) == item);
        self.selected = self.lines.iter().position(is).unwrap_or(0);
    }

    /// Selects the line that is in a place, or the last one.
    pub fn stay(&mut self, place: usize) {
        self.selected = place.min(self.lines.len().saturating_sub(1));
    }

    pub fn height(&self) -> f32 {
        self.tops.last().copied().unwrap_or_default()
    }

    /// Where the list has to start so the selected line is seen whole, in a place of that height. Nothing when it is.
    pub fn reveal(&self, from: f32, place: f32) -> Option<f32> {
        let row = *self.lines.get(self.selected)?;
        // The name of its part comes with the first one.
        let first = match row.checked_sub(1) {
            Some(before) if matches!(self.rows[before], Row::Title(_)) => before,
            _ => row,
        };
        let (top, end) = (self.tops[first], self.tops[row + 1]);
        if top < from {
            Some(top)
        } else if end > from + place {
            Some(end - place)
        } else {
            None
        }
    }

    /// The rows that are seen from there, each one with its place, and the line that it is.
    pub fn seen(&self, from: f32, place: f32) -> (Range<usize>, f32) {
        let first = self.tops.partition_point(|top| *top <= from);
        let first = first.saturating_sub(1).min(self.rows.len());
        let end = self.tops.partition_point(|top| *top < from + place);
        let end = end.clamp(first, self.rows.len());
        (first..end, self.tops[first])
    }

    pub fn row(&self, row: usize) -> &Row<I, T> {
        &self.rows[row]
    }

    /// Which one of the lines is in a row.
    pub fn line_at(&self, row: usize) -> Option<usize> {
        self.lines.binary_search(&row).ok()
    }
}
