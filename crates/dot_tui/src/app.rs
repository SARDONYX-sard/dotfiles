//! State shared by the tabs (popups, status line, the command to run) and the
//! actions that change the machine. All real work is in `dot_core`; each tab's
//! own state and keys are in `tabs::*`.

use std::path::{Path, PathBuf};

use anyhow::Result;
use dot_core::apply::{self, Options};
use dot_core::profile::{self, Layers};
use dot_core::{Manifest, Plan};
use ratatui::crossterm::event::KeyCode;

use crate::tabs::Effect;
use crate::tabs::commands::CommandsTab;
use crate::tabs::links::LinksTab;
use crate::tabs::profiles::ProfilesTab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Links,
    Profiles,
    Commands,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Links, Tab::Profiles, Tab::Commands];

    pub(crate) fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    /// Next (`delta = 1`) / previous (`-1`) tab, wrapping.
    fn cycle(self, delta: isize) -> Tab {
        let n = Self::ALL.len() as isize;
        let index = (self.index() as isize).saturating_add(delta);
        Self::ALL[index.rem_euclid(n) as usize]
    }
}

/// The dotfiles repo and the profile active on this machine.
pub(crate) struct Repo {
    pub(crate) root: PathBuf,
    pub(crate) dots: PathBuf,
    pub(crate) active: Option<String>,
}

impl Repo {
    pub(crate) fn layers(&self, profile: Option<&str>) -> Result<Layers> {
        Layers::new(&self.dots, profile)
    }

    /// Deploy plan of the active profile.
    pub(crate) fn plan(&self) -> Result<Plan> {
        let manifest = Manifest::load(&self.layers(self.active.as_deref())?)?;
        Plan::build(&manifest, &self.root, &self.dots)
    }
}

/// Full text of the selected row (`K`), for values cut off in a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hover {
    pub(crate) title: String,
    pub(crate) lines: Vec<String>,
}

/// An action waiting for y/n.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pending {
    Deploy {
        force: bool,
    },
    Rollback,
    UseProfile(Option<String>),
    /// Run `dot <args>`.
    Run(Vec<String>),
    /// Run `dot <args>` for the marked packages, then clear the marks.
    InstallMarked(Vec<String>),
}

pub(crate) struct App {
    pub(crate) repo: Repo,
    pub(crate) tab: Tab,
    pub(crate) links: LinksTab,
    pub(crate) profiles: ProfilesTab,
    pub(crate) commands: CommandsTab,
    pub(crate) confirm: Option<Pending>,
    pub(crate) hover: Option<Hover>,
    /// Status line; shown instead of the key help until the next key.
    pub(crate) message: String,
    /// `dot` arguments to run with the terminal handed back (taken by the run loop).
    pub(crate) exec: Option<Vec<String>>,
    pub(crate) quit: bool,
    /// First `g` of `gg` was pressed.
    pending_g: bool,
}

impl App {
    pub(crate) fn new(root: &Path, active: Option<String>) -> Self {
        let mut app = Self {
            repo: Repo {
                root: root.to_path_buf(),
                dots: root.join("dots"),
                active,
            },
            tab: Tab::Links,
            links: LinksTab::default(),
            profiles: ProfilesTab::default(),
            commands: CommandsTab::default(),
            confirm: None,
            hover: None,
            message: String::new(),
            exec: None,
            quit: false,
            pending_g: false,
        };
        app.reload();
        app
    }

    /// Reload every tab; errors go to the status line.
    pub(crate) fn reload(&mut self) {
        let result = self
            .links
            .reload(&self.repo)
            .and_then(|()| self.profiles.reload(&self.repo))
            .and_then(|()| self.commands.reload(&self.repo));
        self.report(result);
    }

    fn report(&mut self, result: Result<()>) {
        if let Err(e) = result {
            self.message = format!("error: {e:#}");
        }
    }

    pub(crate) fn on_key(&mut self, code: KeyCode) {
        // Popups take the key first.
        if self.hover.take().is_some() {
            return; // any key closes the hover
        }
        if let Some(pending) = self.confirm.take() {
            if matches!(code, KeyCode::Char('y' | 'Y')) {
                self.run_pending(pending);
            } else {
                self.message = "cancelled".into();
            }
            return;
        }
        self.message.clear();

        // `gg`: only when the previous key was `g`.
        let was_g = std::mem::take(&mut self.pending_g);
        match code {
            KeyCode::Char('g') if was_g => self.move_by(isize::MIN / 2),
            KeyCode::Char('g') => self.pending_g = true,
            KeyCode::Char('G') | KeyCode::End => self.move_by(isize::MAX / 2),
            KeyCode::Home => self.move_by(isize::MIN / 2),
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::PageDown => self.move_by(10),
            KeyCode::PageUp => self.move_by(-10),
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Tab => self.tab = self.tab.cycle(1),
            KeyCode::BackTab => self.tab = self.tab.cycle(-1),
            KeyCode::Char('1') => self.tab = Tab::Links,
            KeyCode::Char('2') => self.tab = Tab::Profiles,
            KeyCode::Char('3') => self.tab = Tab::Commands,
            KeyCode::Char('r') => {
                self.reload();
                if self.message.is_empty() {
                    self.message = "reloaded".into();
                }
            }
            KeyCode::Char('K') => self.open_hover(),
            _ => {
                let effect = match self.tab {
                    Tab::Links => Ok(self.links.on_key(code)),
                    Tab::Profiles => self.profiles.on_key(code, &self.repo),
                    Tab::Commands => Ok(self.commands.on_key(code)),
                };
                match effect {
                    Ok(Effect::None) => {}
                    Ok(Effect::Confirm(pending)) => self.confirm = Some(pending),
                    Ok(Effect::Exec(args)) => self.exec = Some(args),
                    Ok(Effect::Message(text)) => self.message = text,
                    Err(e) => self.report(Err(e)),
                }
            }
        }
    }

    /// Move the selection of the focused list/table (clamped).
    fn move_by(&mut self, delta: isize) {
        match self.tab {
            Tab::Links => self.links.move_by(delta),
            Tab::Profiles => {
                let result = self.profiles.move_by(delta, &self.repo);
                self.report(result);
            }
            Tab::Commands => self.commands.move_by(delta),
        }
    }

    /// `K`: full text of the selected row of the focused list/table.
    fn open_hover(&mut self) {
        self.hover = match self.tab {
            Tab::Links => self.links.hover(),
            Tab::Profiles => self.profiles.hover(&self.repo.dots),
            Tab::Commands => self.commands.hover(),
        };
        if self.hover.is_none() {
            self.message = "nothing selected".into();
        }
    }

    fn run_pending(&mut self, pending: Pending) {
        let result = match pending {
            Pending::Deploy { force } => self.deploy(force),
            Pending::Rollback => self.rollback(),
            Pending::UseProfile(name) => self.use_profile(name),
            Pending::Run(args) => {
                self.exec = Some(args);
                Ok(())
            }
            Pending::InstallMarked(args) => {
                self.commands.clear_marks();
                self.exec = Some(args);
                Ok(())
            }
        };
        self.report(result);
    }

    fn deploy(&mut self, force: bool) -> Result<()> {
        let plan = self.repo.plan()?;
        let report = apply::apply(&plan, &Options::default_paths(force)?)?;
        let conflicts = if report.skipped.is_empty() {
            ""
        } else {
            " (conflicts need force: f)"
        };
        self.message = format!(
            "deployed: {} changed, {} skipped{conflicts}",
            report.changed.len(),
            report.skipped.len(),
        );
        self.links.reload(&self.repo)
    }

    fn rollback(&mut self) -> Result<()> {
        let log = apply::rollback(&Options::default_paths(false)?, false)?;
        self.message = format!("rolled back {} link(s)", log.len());
        self.links.reload(&self.repo)
    }

    fn use_profile(&mut self, name: Option<String>) -> Result<()> {
        profile::save(name.as_deref())?;
        self.message = match &name {
            Some(n) => format!("active profile: {n} — run `dot gen`, then deploy (d)"),
            None => "profile cleared (core only) — run `dot gen`, then deploy (d)".into(),
        };
        self.repo.active = name;
        self.links.reload(&self.repo)?;
        self.commands.reload(&self.repo)
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode;

    use super::Tab;
    use crate::test_util::{app, screen};

    #[test]
    fn tabs_cycle_and_quit() {
        let mut app = app();
        app.on_key(KeyCode::Char('3'));
        app.on_key(KeyCode::Tab);
        assert_eq!(app.tab, Tab::Links);
        app.on_key(KeyCode::BackTab);
        assert_eq!(app.tab, Tab::Commands);
        app.on_key(KeyCode::Char('q'));
        assert!(app.quit);
    }

    #[test]
    fn any_key_only_closes_the_hover() {
        let mut app = app();
        app.on_key(KeyCode::Char('K'));
        assert!(screen(&mut app).contains("any key: close"));
        app.on_key(KeyCode::Char('x'));
        assert!(app.hover.is_none() && !app.quit, "closing key is swallowed");

        app.on_key(KeyCode::Char('K'));
        app.on_key(KeyCode::Esc);
        assert!(!app.quit, "Esc only closed the hover");
    }
}
