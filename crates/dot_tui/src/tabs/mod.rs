//! One module per tab: its rows, selection, key handling, hover text and drawing.
//! A tab's key handler only touches its own state; anything else (confirmation,
//! running `dot`, the status line) goes back to `App` as an [`Effect`].

pub(crate) mod commands;
pub(crate) mod links;
pub(crate) mod profiles;

use ratatui::style::{Modifier, Style};
use ratatui::widgets::{ListState, TableState};

use crate::app::Pending;

/// What a tab's key handler asks `App` to do.
pub(crate) enum Effect {
    None,
    Confirm(Pending),
    /// Run `dot <args>` right away (no confirmation).
    Exec(Vec<String>),
    Message(String),
}

/// Selection API shared by `ListState` and `TableState`.
trait Selection {
    fn selected(&self) -> Option<usize>;
    fn select(&mut self, index: Option<usize>);

    /// Move by `delta` rows, clamped to the `len` rows.
    fn step(&mut self, len: usize, delta: isize) {
        if len == 0 {
            return;
        }
        let cur = self.selected().unwrap_or(0) as isize;
        self.select(Some((cur + delta).clamp(0, len as isize - 1) as usize));
    }

    /// Keep the selection valid after the rows changed (first row if none).
    fn clamp(&mut self, len: usize) {
        let index = match (self.selected(), len) {
            (_, 0) => None,
            (None, _) => Some(0),
            (Some(i), n) => Some(i.min(n - 1)),
        };
        self.select(index);
    }
}

impl Selection for ListState {
    fn selected(&self) -> Option<usize> {
        ListState::selected(self)
    }
    fn select(&mut self, index: Option<usize>) {
        ListState::select(self, index);
    }
}

impl Selection for TableState {
    fn selected(&self) -> Option<usize> {
        TableState::selected(self)
    }
    fn select(&mut self, index: Option<usize>) {
        TableState::select(self, index);
    }
}

fn header_style() -> Style {
    Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
}

fn highlight_style() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}
