//! Profiles tab: the profile list and, for the selected profile, every
//! effective value of a config file with the layer it comes from.

use std::path::Path;

use anyhow::Result;
use dot_core::config::{self, Origin};
use dot_core::profile;
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, List, ListItem, ListState, Row, Table, TableState};

use super::{Effect, Selection, header_style, highlight_style};
use crate::app::{Hover, Pending, Repo};

/// Config files whose values are shown (relative to each layer root); `t` cycles.
const FILES: [&str; 3] = ["dot.toml", "tools.toml", "shell/shared.toml"];

/// A row of the profile list; `name: None` = core only.
struct ProfileItem {
    name: Option<String>,
    description: String,
    extends: Vec<String>,
}

/// Focused pane.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Pane {
    #[default]
    List,
    Values,
}

#[derive(Default)]
pub(crate) struct ProfilesTab {
    profiles: Vec<ProfileItem>,
    profile_state: ListState,
    focus: Pane,
    /// Index into [`FILES`].
    file: usize,
    /// Layers of the selected profile (without core).
    chain: Vec<String>,
    /// Effective values of `FILES[file]` for the selected profile.
    values: Vec<Origin>,
    value_state: TableState,
}

impl ProfilesTab {
    /// Reload the list (keeping the selection; the active profile at first) and its values.
    pub(crate) fn reload(&mut self, repo: &Repo) -> Result<()> {
        let mut profiles = vec![ProfileItem {
            name: None,
            description: "base config only".into(),
            extends: Vec::new(),
        }];
        for name in profile::list(&repo.dots)? {
            let meta = profile::read_meta(&repo.dots, &name)?;
            profiles.push(ProfileItem {
                name: Some(name),
                description: meta.description.unwrap_or_default(),
                extends: meta.extends,
            });
        }
        self.profiles = profiles;
        if self.profile_state.selected().is_none() {
            let active = self.profiles.iter().position(|p| p.name == repo.active);
            self.profile_state.select(Some(active.unwrap_or(0)));
        }
        self.profile_state.clamp(self.profiles.len());
        self.reload_values(repo)
    }

    fn reload_values(&mut self, repo: &Repo) -> Result<()> {
        let name = self.selected().and_then(|p| p.name.clone());
        let layers = repo.layers(name.as_deref())?;
        self.values = config::provenance(&layers.files(FILES[self.file]))?;
        self.chain = layers.chain;
        self.value_state
            .select((!self.values.is_empty()).then_some(0));
        Ok(())
    }

    fn selected(&self) -> Option<&ProfileItem> {
        self.profile_state
            .selected()
            .and_then(|i| self.profiles.get(i))
    }

    /// Move in the focused pane; another profile reloads the values.
    pub(crate) fn move_by(&mut self, delta: isize, repo: &Repo) -> Result<()> {
        match self.focus {
            Pane::List => {
                self.profile_state.step(self.profiles.len(), delta);
                self.reload_values(repo)
            }
            Pane::Values => {
                self.value_state.step(self.values.len(), delta);
                Ok(())
            }
        }
    }

    pub(crate) fn hover(&self, dots: &Path) -> Option<Hover> {
        match self.focus {
            Pane::List => self.selected().map(|p| profile_hover(p, dots)),
            Pane::Values => self
                .value_state
                .selected()
                .and_then(|i| self.values.get(i))
                .map(|o| Hover {
                    title: format!("{} [{}]", FILES[self.file], o.key),
                    lines: vec![
                        format!("key:   {}", o.key),
                        format!("value: {}", o.value),
                        format!("from:  {}/{}", o.layer, FILES[self.file]),
                    ],
                }),
        }
    }

    pub(crate) fn on_key(&mut self, code: KeyCode, repo: &Repo) -> Result<Effect> {
        match code {
            KeyCode::Char('h') | KeyCode::Left => self.focus = Pane::List,
            KeyCode::Char('l') | KeyCode::Right => self.focus = Pane::Values,
            KeyCode::Char('t') => {
                let next = self.file.saturating_add(1);
                self.file = if next < FILES.len() { next } else { 0 };
                self.reload_values(repo)?;
            }
            KeyCode::Enter => {
                if let Some(p) = self.selected() {
                    return Ok(if p.name == repo.active {
                        Effect::Message("already active".into())
                    } else {
                        Effect::Confirm(Pending::UseProfile(p.name.clone()))
                    });
                }
            }
            _ => {}
        }
        Ok(Effect::None)
    }

    pub(crate) fn draw(&mut self, f: &mut Frame, area: Rect, active: Option<&str>) {
        let [left, right] =
            Layout::horizontal([Constraint::Percentage(30), Constraint::Percentage(70)])
                .areas(area);

        let items: Vec<ListItem> = self
            .profiles
            .iter()
            .map(|p| profile_list_item(p, p.name.as_deref() == active))
            .collect();
        f.render_stateful_widget(
            List::new(items)
                .block(pane(" Profiles ".into(), self.focus == Pane::List))
                .highlight_style(highlight_style()),
            left,
            &mut self.profile_state,
        );

        let chain: String = self.chain.iter().map(|l| format!(" -> {l}")).collect();
        let title = format!(" {} [t] · layers: core{chain} ", FILES[self.file]);
        let rows = self.values.iter().map(|o| {
            let layer_style = if o.layer == "core" {
                Style::new().dark_gray()
            } else {
                Style::new().cyan()
            };
            Row::new(vec![
                Cell::from(o.key.clone()),
                Cell::from(o.value.clone()),
                Cell::from(o.layer.clone()).style(layer_style),
            ])
        });
        let table = Table::new(
            rows,
            [
                Constraint::Percentage(40),
                Constraint::Percentage(40),
                Constraint::Percentage(20),
            ],
        )
        .header(Row::new(["key", "value", "from"]).style(header_style()))
        .block(pane(title, self.focus == Pane::Values))
        .row_highlight_style(highlight_style());
        f.render_stateful_widget(table, right, &mut self.value_state);
    }
}

fn profile_hover(p: &ProfileItem, dots: &Path) -> Hover {
    let name = p.name.as_deref().unwrap_or("(core only)");
    let (layers, dir) = match &p.name {
        Some(n) => (
            profile::chain(dots, n)
                .map(|c| format!("core -> {}", c.join(" -> ")))
                .unwrap_or_else(|e| format!("error: {e:#}")),
            profile::profile_dir(dots, n),
        ),
        None => ("core".into(), profile::core_dir(dots)),
    };
    Hover {
        title: format!("profile [{name}]"),
        lines: vec![
            format!("description: {}", p.description),
            format!("extends:     {}", p.extends.join(", ")),
            format!("layers:      {layers}"),
            format!("dir:         {}", dir.display()),
        ],
    }
}

fn profile_list_item(p: &ProfileItem, active: bool) -> ListItem<'static> {
    let mut spans = vec![
        if active {
            "* ".green().bold()
        } else {
            "  ".into()
        },
        Span::from(p.name.clone().unwrap_or_else(|| "(core only)".into())).bold(),
    ];
    if !p.extends.is_empty() {
        spans.push(format!(" <- {}", p.extends.join(", ")).dark_gray());
    }
    let mut lines = vec![Line::from(spans)];
    if !p.description.is_empty() {
        lines.push(Line::from(format!("    {}", p.description)).dark_gray());
    }
    ListItem::new(lines)
}

/// Border of a pane: highlighted when it has the focus.
fn pane(title: String, focused: bool) -> Block<'static> {
    let block = Block::bordered().title(title);
    if focused {
        block.border_style(Style::new().cyan())
    } else {
        block
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode;

    use crate::app::Pending;
    use crate::test_util::{app, keys, screen};

    #[test]
    fn lists_profiles_and_value_origins() {
        let mut app = app();
        app.on_key(KeyCode::Char('2'));
        let text = screen(&mut app);
        assert!(
            text.contains("(core only)") && text.contains("* sardonyx"),
            "{text}"
        );
        assert!(
            text.contains("profiles/sardonyx"),
            "provenance column:\n{text}"
        );

        // Switch file and move to "core only": no profile layer values remain.
        app.on_key(KeyCode::Char('t'));
        assert!(screen(&mut app).contains("tools.toml"));
        app.on_key(KeyCode::Char('k'));
        assert!(app.profiles.values.iter().all(|o| o.layer == "core"));
    }

    #[test]
    fn use_profile_needs_confirmation() {
        let mut app = app();
        keys(&mut app, &[KeyCode::Char('2'), KeyCode::Char('k')]);

        // Enter asks; `n` cancels without touching the saved profile.
        app.on_key(KeyCode::Enter);
        assert_eq!(app.confirm, Some(Pending::UseProfile(None)));
        assert!(screen(&mut app).contains("Confirm"));
        app.on_key(KeyCode::Char('n'));
        assert!(app.confirm.is_none());
        assert_eq!(app.repo.active.as_deref(), Some("sardonyx"));
    }

    #[test]
    fn hover_of_values_and_profiles() {
        let mut app = app();
        // `l` focuses the values; K shows the value and its layer.
        keys(
            &mut app,
            &[KeyCode::Char('2'), KeyCode::Char('l'), KeyCode::Char('G')],
        );
        assert_eq!(
            app.profiles.value_state.selected(),
            Some(app.profiles.values.len() - 1)
        );
        app.on_key(KeyCode::Char('K'));
        let hover = app.hover.take().expect("value hover");
        assert!(
            hover.lines.iter().any(|l| l.starts_with("from:")),
            "{hover:?}"
        );

        keys(&mut app, &[KeyCode::Char('h'), KeyCode::Char('K')]);
        assert!(
            app.hover
                .as_ref()
                .is_some_and(|h| h.title.starts_with("profile"))
        );
    }
}
