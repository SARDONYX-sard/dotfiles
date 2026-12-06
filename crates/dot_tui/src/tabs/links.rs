//! Links tab: the deploy plan of the active profile (state of every link).

use std::path::{Path, PathBuf};

use anyhow::Result;
use dot_core::{Action, PlanEntry};
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Cell, Row, Table, TableState};

use super::{Effect, Selection, header_style, highlight_style};
use crate::app::{Hover, Pending, Repo};

#[derive(Default)]
pub(crate) struct LinksTab {
    entries: Vec<PlanEntry>,
    /// Links into the repo that no package manages (`--prune` removes them).
    unmanaged: Vec<(PathBuf, PathBuf)>,
    state: TableState,
}

impl LinksTab {
    pub(crate) fn reload(&mut self, repo: &Repo) -> Result<()> {
        let plan = repo.plan()?;
        self.unmanaged = dot_core::plan::unmanaged_links(&plan, &repo.root);
        self.entries = plan.entries;
        self.state.clamp(self.entries.len());
        Ok(())
    }

    /// Number of links a deploy would change.
    pub(crate) fn pending_changes(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.action != Action::Ok)
            .count()
    }

    pub(crate) fn move_by(&mut self, delta: isize) {
        self.state.step(self.entries.len(), delta);
    }

    fn selected(&self) -> Option<&PlanEntry> {
        self.state.selected().and_then(|i| self.entries.get(i))
    }

    pub(crate) fn hover(&self) -> Option<Hover> {
        self.selected().map(|e| Hover {
            title: format!("link [{}]", e.pkg),
            lines: vec![
                format!("state: {}", e.action),
                format!("dst:   {}", e.dst.display()),
                format!("src:   {}", e.src.display()),
            ],
        })
    }

    pub(crate) fn on_key(&self, code: KeyCode) -> Effect {
        match code {
            KeyCode::Char('d' | 'f') if self.pending_changes() == 0 => {
                Effect::Message("nothing to deploy: every link is ok".into())
            }
            KeyCode::Char('d') => Effect::Confirm(Pending::Deploy { force: false }),
            KeyCode::Char('f') => Effect::Confirm(Pending::Deploy { force: true }),
            KeyCode::Char('u') => Effect::Confirm(Pending::Rollback),
            _ => Effect::None,
        }
    }

    pub(crate) fn draw(&mut self, f: &mut Frame, area: Rect, root: &Path) {
        let rows = self.entries.iter().map(|e| {
            let (label, color) = action_style(&e.action);
            Row::new(vec![
                Cell::from(label).style(Style::new().fg(color)),
                Cell::from(e.pkg.clone()),
                Cell::from(short(&e.dst, root)),
                Cell::from(short(&e.src, root)).style(Style::new().dark_gray()),
            ])
        });
        let unmanaged = if self.unmanaged.is_empty() {
            String::new()
        } else {
            format!(
                " · {} unmanaged link(s) into the repo (prune on deploy)",
                self.unmanaged.len()
            )
        };
        let title = format!(
            " Links: {} total, {} to change{unmanaged} ",
            self.entries.len(),
            self.pending_changes()
        );
        let table = Table::new(
            rows,
            [
                Constraint::Length(11),
                Constraint::Length(16),
                Constraint::Percentage(45),
                Constraint::Percentage(55),
            ],
        )
        .header(Row::new(["state", "pkg", "dst", "src"]).style(header_style()))
        .block(Block::bordered().title(title))
        .row_highlight_style(highlight_style());
        f.render_stateful_widget(table, area, &mut self.state);
    }
}

fn action_style(action: &Action) -> (&'static str, Color) {
    match action {
        Action::Ok => ("ok", Color::Green),
        Action::Create => ("create", Color::Cyan),
        Action::Relink { .. } => ("relink", Color::Yellow),
        Action::Dangling { .. } => ("dangling", Color::Magenta),
        Action::Conflict { .. } => ("CONFLICT", Color::Red),
        Action::MissingSrc => ("missing src", Color::DarkGray),
    }
}

/// `~` for the home dir, repo-relative for files in the repo.
fn short(path: &Path, root: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(root) {
        return rel.display().to_string();
    }
    match std::env::home_dir().and_then(|h| path.strip_prefix(&h).ok().map(Path::to_path_buf)) {
        Some(rel) => format!("~{}{}", std::path::MAIN_SEPARATOR, rel.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode;

    use crate::test_util::{app, keys, screen};

    #[test]
    fn lists_links_of_the_active_profile() {
        let mut app = app();
        let text = screen(&mut app);
        assert!(
            text.contains("1 Links") && text.contains("profile: sardonyx"),
            "{text}"
        );
        assert!(text.contains("git_local"), "profile link listed:\n{text}");
    }

    #[test]
    fn vim_motions() {
        let mut app = app();
        let last = app.links.entries.len() - 1;

        app.on_key(KeyCode::Char('G'));
        assert_eq!(app.links.state.selected(), Some(last));
        keys(&mut app, &[KeyCode::Char('g'), KeyCode::Char('j')]); // `g` then `j`: not `gg`
        assert_eq!(app.links.state.selected(), Some(last));
        keys(&mut app, &[KeyCode::Char('g'), KeyCode::Char('g')]);
        assert_eq!(app.links.state.selected(), Some(0));
    }

    #[test]
    fn hover_shows_full_paths() {
        let mut app = app();
        app.on_key(KeyCode::Char('K'));
        let hover = app.hover.clone().expect("hover");
        let dst = app.links.entries[0].dst.display().to_string();
        assert!(hover.lines.iter().any(|l| l.contains(&dst)), "{hover:?}");
    }
}
