//! Commands tab: `dot gen` and the `[install.*]` / `[upgrade]` / `[clean]`
//! entries of tools.toml (active profile), run with the terminal handed back.

use anyhow::Result;
use dot_core::tools::{Task, Tools};
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Cell, Row, Table, TableState};

use super::{Effect, Selection, header_style, highlight_style};
use crate::app::{Hover, Pending, Repo};

/// `dot` subcommand of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Gen,
    Install,
    Upgrade,
    Clean,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Gen => "gen",
            Self::Install => "install",
            Self::Upgrade => "upgrade",
            Self::Clean => "clean",
        }
    }
}

/// What a row runs.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    /// The whole command.
    All,
    /// One group / entry (`--only <name>`).
    Entry(String),
    /// One package of an expanded install group.
    Package { group: String, entry: String },
}

#[derive(Debug, Clone)]
struct CommandRow {
    kind: Kind,
    scope: Scope,
    /// What it runs (packages, command lines).
    detail: Vec<String>,
}

impl CommandRow {
    /// Arguments after `dot` (without `--dry-run`).
    fn args(&self) -> Vec<String> {
        let kind = self.kind.name().to_string();
        match &self.scope {
            Scope::All => vec![kind],
            Scope::Entry(name) => vec![kind, "--only".into(), name.clone()],
            Scope::Package { group, entry } => install_args(&[(group.clone(), entry.clone())]),
        }
    }

    /// Install group of the row: a group row or one of its packages.
    fn install_group(&self) -> Option<&str> {
        match (self.kind, &self.scope) {
            (Kind::Install, Scope::Entry(group) | Scope::Package { group, .. }) => Some(group),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(crate) struct CommandsTab {
    /// tools.toml of the active profile, as last loaded.
    tools: Tools,
    rows: Vec<CommandRow>,
    state: TableState,
    /// Install groups whose packages are listed (`l` / `h`).
    expanded: Vec<String>,
    /// Packages marked with Space: `(group, package entry)`; `i` installs them.
    marked: Vec<(String, String)>,
}

impl CommandsTab {
    pub(crate) fn reload(&mut self, repo: &Repo) -> Result<()> {
        self.tools = Tools::load(&repo.layers(repo.active.as_deref())?)?;
        // Forget groups / packages no longer listed.
        let install = &self.tools.install;
        let listed = |group: &str| install.get(group).filter(|g| g.applies_here());
        self.expanded.retain(|g| listed(g).is_some());
        self.marked
            .retain(|(g, p)| listed(g).is_some_and(|grp| grp.packages.contains(p)));
        self.rebuild_rows();
        Ok(())
    }

    fn rebuild_rows(&mut self) {
        self.rows = build_rows(&self.tools, &self.expanded);
        self.state.clamp(self.rows.len());
    }

    fn selected(&self) -> Option<&CommandRow> {
        self.state.selected().and_then(|i| self.rows.get(i))
    }

    pub(crate) fn move_by(&mut self, delta: isize) {
        self.state.step(self.rows.len(), delta);
    }

    pub(crate) fn hover(&self) -> Option<Hover> {
        self.selected().map(|row| Hover {
            title: format!("dot {}", row.args().join(" ")),
            lines: row.detail.clone(),
        })
    }

    pub(crate) fn clear_marks(&mut self) {
        self.marked.clear();
    }

    pub(crate) fn on_key(&mut self, code: KeyCode) -> Effect {
        match code {
            KeyCode::Char('l') | KeyCode::Right => self.expand(),
            KeyCode::Char('h') | KeyCode::Left => self.collapse(),
            KeyCode::Char(' ') => return self.toggle_mark(),
            KeyCode::Char('i') => return self.install_marked(),
            KeyCode::Enter => {
                if let Some(row) = self.selected() {
                    return Effect::Confirm(Pending::Run(row.args()));
                }
            }
            // Dry run: harmless, no confirmation.
            KeyCode::Char('n') => {
                if let Some(row) = self.selected() {
                    let mut args = row.args();
                    args.push("--dry-run".into());
                    return Effect::Exec(args);
                }
            }
            _ => {}
        }
        Effect::None
    }

    /// `l`: list the packages of the selected install group.
    fn expand(&mut self) {
        let Some(group) = self
            .selected()
            .and_then(CommandRow::install_group)
            .map(str::to_string)
        else {
            return;
        };
        if !self.expanded.contains(&group) {
            self.expanded.push(group);
            self.rebuild_rows();
        }
    }

    /// `h`: hide the packages again; the selection moves to the group row.
    fn collapse(&mut self) {
        let Some(group) = self
            .selected()
            .and_then(CommandRow::install_group)
            .map(str::to_string)
        else {
            return;
        };
        self.expanded.retain(|g| *g != group);
        self.rebuild_rows();
        let group_row = Scope::Entry(group);
        let row = self
            .rows
            .iter()
            .position(|r| r.kind == Kind::Install && r.scope == group_row);
        self.state.select(row);
    }

    /// Space: mark/unmark a package, or every package of a group row.
    fn toggle_mark(&mut self) -> Effect {
        let Some(row) = self.selected() else {
            return Effect::None;
        };
        let entries: Vec<(String, String)> = match (&row.scope, row.install_group()) {
            (Scope::Package { group, entry }, _) => vec![(group.clone(), entry.clone())],
            (Scope::Entry(_), Some(group)) => self.tools.install[group]
                .packages
                .iter()
                .map(|p| (group.to_string(), p.clone()))
                .collect(),
            _ => return Effect::Message("Space marks install groups / packages".into()),
        };
        if entries.iter().all(|e| self.marked.contains(e)) {
            self.marked.retain(|e| !entries.contains(e));
        } else {
            for e in entries {
                if !self.marked.contains(&e) {
                    self.marked.push(e);
                }
            }
        }
        self.move_by(1);
        Effect::None
    }

    /// `i`: confirm installing the marked packages.
    fn install_marked(&self) -> Effect {
        if self.marked.is_empty() {
            return Effect::Message(
                "nothing marked: Space on a package or group (l lists packages)".into(),
            );
        }
        Effect::Confirm(Pending::InstallMarked(install_args(&self.marked)))
    }

    pub(crate) fn draw(&mut self, f: &mut Frame, area: Rect) {
        let rows = self.rows.iter().map(|row| {
            let kind = row.kind.name();
            let (kind, entry, style) = match &row.scope {
                Scope::All => (kind, "(all)".to_string(), Style::new().bold()),
                Scope::Package { group, entry } => {
                    let mark = if self.marked.contains(&(group.clone(), entry.clone())) {
                        "[x]"
                    } else {
                        "[ ]"
                    };
                    ("", format!("    {mark} {entry}"), Style::new())
                }
                Scope::Entry(group) if row.kind == Kind::Install => {
                    let arrow = if self.expanded.contains(group) {
                        "▾"
                    } else {
                        "▸"
                    };
                    let n = self.marked.iter().filter(|(g, _)| g == group).count();
                    let count = if n > 0 {
                        format!(" ({n} marked)")
                    } else {
                        String::new()
                    };
                    (kind, format!("{arrow} {group}{count}"), Style::new())
                }
                Scope::Entry(name) => (kind, format!("  {name}"), Style::new()),
            };
            let detail = match row.scope {
                Scope::Package { .. } => String::new(),
                _ => row.detail.join(" · "),
            };
            Row::new(vec![
                Cell::from(kind).style(Style::new().cyan()),
                Cell::from(entry).style(style),
                Cell::from(detail).style(Style::new().dark_gray()),
            ])
        });
        let marked = if self.marked.is_empty() {
            String::new()
        } else {
            format!(" · {} marked (i: install)", self.marked.len())
        };
        let table = Table::new(
            rows,
            [
                Constraint::Length(9),
                Constraint::Length(30),
                Constraint::Min(0),
            ],
        )
        .header(Row::new(["command", "entry", "runs"]).style(header_style()))
        .block(Block::bordered().title(format!(
            " Commands (tools.toml of the active profile){marked} "
        )))
        .row_highlight_style(highlight_style());
        f.render_stateful_widget(table, area, &mut self.state);
    }
}

/// An entry of a section; `packages` = rows listed under it (expanded install group).
struct Entry {
    name: String,
    detail: Vec<String>,
    packages: Vec<String>,
}

/// `gen`, then each section: its "all" row and one row per entry (+ packages).
fn build_rows(tools: &Tools, expanded: &[String]) -> Vec<CommandRow> {
    let mut rows = vec![CommandRow {
        kind: Kind::Gen,
        scope: Scope::All,
        detail: vec!["generate shell init scripts from shell/shared.toml".into()],
    }];
    let install = tools
        .install
        .iter()
        // Groups for another OS would do nothing here.
        .filter(|(_, g)| g.applies_here())
        .map(|(name, g)| {
            let how = match (&g.cmd, g.via) {
                (Some(cmd), _) => cmd.clone(),
                (None, Some(via)) => format!("{via:?}").to_lowercase(),
                (None, None) => "?".into(),
            };
            Entry {
                name: name.clone(),
                detail: vec![format!("{how}: {}", g.packages.join(" "))],
                packages: if expanded.contains(name) {
                    g.packages.clone()
                } else {
                    Vec::new()
                },
            }
        })
        .collect();
    push_section(&mut rows, Kind::Install, install);
    push_section(&mut rows, Kind::Upgrade, task_entries(&tools.upgrade));
    push_section(&mut rows, Kind::Clean, task_entries(&tools.clean));
    rows
}

fn task_entries<'a>(tasks: impl IntoIterator<Item = (&'a String, &'a Task)>) -> Vec<Entry> {
    tasks
        .into_iter()
        .map(|(name, task)| {
            let mut detail: Vec<String> = task.cmds().iter().map(|c| format!("$ {c}")).collect();
            detail.extend(task.paths().iter().map(|p| format!("rm -r {p}")));
            Entry {
                name: name.clone(),
                detail,
                packages: Vec::new(),
            }
        })
        .collect()
}

fn push_section(rows: &mut Vec<CommandRow>, kind: Kind, entries: Vec<Entry>) {
    let all: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    rows.push(CommandRow {
        kind,
        scope: Scope::All,
        detail: vec![format!("all: {}", all.join(", "))],
    });
    for Entry {
        name,
        detail,
        packages,
    } in entries
    {
        rows.push(CommandRow {
            kind,
            scope: Scope::Entry(name.clone()),
            detail,
        });
        rows.extend(packages.into_iter().map(|entry| CommandRow {
            kind,
            detail: vec![entry.clone()],
            scope: Scope::Package {
                group: name.clone(),
                entry,
            },
        }));
    }
}

/// `dot install --only <groups> --package <group:name,...>` for `(group, entry)` pairs.
fn install_args(pkgs: &[(String, String)]) -> Vec<String> {
    let mut groups: Vec<&str> = Vec::new();
    for (g, _) in pkgs {
        if !groups.contains(&g.as_str()) {
            groups.push(g);
        }
    }
    let specs: Vec<String> = pkgs
        .iter()
        .map(|(g, p)| format!("{g}:{}", p.split_whitespace().next().unwrap_or(p)))
        .collect();
    vec![
        "install".into(),
        "--only".into(),
        groups.join(","),
        "--package".into(),
        specs.join(","),
    ]
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode;

    use super::CommandsTab;
    use crate::test_util::{app, keys, screen};

    /// Row whose `dot` arguments are `args`.
    fn row(tab: &CommandsTab, args: &[&str]) -> Option<usize> {
        tab.rows.iter().position(|r| r.args() == args)
    }

    #[test]
    fn dry_run_and_confirmed_run() {
        let mut app = app();
        app.on_key(KeyCode::Char('3'));
        let text = screen(&mut app);
        assert!(
            text.contains("3 Commands") && text.contains("upgrade"),
            "{text}"
        );

        // `n`: dry run without confirmation.
        app.on_key(KeyCode::Char('n'));
        assert_eq!(
            app.exec.take(),
            Some(vec!["gen".into(), "--dry-run".into()])
        );

        // Enter: confirm first; `n` cancels, `y` queues the command.
        keys(&mut app, &[KeyCode::Char('j'), KeyCode::Enter]);
        assert!(screen(&mut app).contains("Confirm"));
        app.on_key(KeyCode::Char('n'));
        assert!(app.exec.is_none());
        keys(&mut app, &[KeyCode::Enter, KeyCode::Char('y')]);
        assert_eq!(app.exec.take(), Some(vec!["install".into()]));

        app.on_key(KeyCode::Char('K'));
        assert!(app.hover.as_ref().is_some_and(|h| h.title == "dot install"));
    }

    #[test]
    fn install_single_and_marked_packages() {
        let mut app = app();
        app.on_key(KeyCode::Char('3'));
        // cargo_bootstrap: of the core, not of a profile, and for every OS (scoop groups are hidden off Windows).
        let group = row(&app.commands, &["install", "--only", "cargo_bootstrap"]).unwrap();
        app.commands.state.select(Some(group));

        // `l` lists the packages; Enter on one installs only that package.
        app.on_key(KeyCode::Char('l'));
        let binstall = [
            "install",
            "--only",
            "cargo_bootstrap",
            "--package",
            "cargo_bootstrap:cargo-binstall",
        ];
        assert_eq!(row(&app.commands, &binstall), Some(group + 1));
        keys(
            &mut app,
            &[KeyCode::Char('j'), KeyCode::Enter, KeyCode::Char('y')],
        );
        assert_eq!(app.exec.take().unwrap(), binstall);

        // Space marks (and moves down); `i` installs the marked ones.
        keys(&mut app, &[KeyCode::Char(' '), KeyCode::Char(' ')]);
        assert!(screen(&mut app).contains("[x]"));
        keys(&mut app, &[KeyCode::Char('i'), KeyCode::Char('y')]);
        assert_eq!(
            app.exec.take().unwrap(),
            [
                "install",
                "--only",
                "cargo_bootstrap",
                "--package",
                "cargo_bootstrap:cargo-binstall,cargo_bootstrap:cargo-update"
            ]
        );
        assert!(app.commands.marked.is_empty(), "cleared after running");

        // `h` on a package collapses its group and selects the group row.
        app.commands.state.select(Some(group + 2));
        app.on_key(KeyCode::Char('h'));
        assert_eq!(app.commands.state.selected(), Some(group));
        assert!(app.commands.expanded.is_empty());
    }

    #[test]
    fn space_on_a_non_install_row_explains() {
        let mut app = app();
        keys(&mut app, &[KeyCode::Char('3'), KeyCode::Char(' ')]);
        assert!(app.message.starts_with("Space marks"), "{}", app.message);
    }
}
