//! TUI state and the actions behind each key (all real work is in `dot_core`).

use std::path::{Path, PathBuf};

use anyhow::Result;
use dot_core::apply::{self, Options};
use dot_core::config::{self, Origin};
use dot_core::profile::{self, Layers};
use dot_core::tools::{Task, Tools};
use dot_core::{Manifest, Plan, PlanEntry};
use ratatui::widgets::{ListState, TableState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Links,
    Profiles,
    Commands,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Links, Tab::Profiles, Tab::Commands];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    /// Next (`delta = 1`) / previous (`-1`) tab, wrapping.
    pub fn cycle(self, delta: isize) -> Tab {
        let n = Self::ALL.len() as isize;
        Self::ALL[(self.index() as isize + delta).rem_euclid(n) as usize]
    }
}

/// A row of the Commands tab: a `dot` subcommand run outside the TUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandItem {
    /// `install`, `upgrade`, `clean`, `gen`
    pub kind: String,
    /// Group / entry name; empty = the whole command.
    pub name: String,
    /// One package of an expanded `install` group (`name` = the group).
    pub pkg: Option<String>,
    /// Arguments after `dot` (without `--dry-run`).
    pub args: Vec<String>,
    /// What it does (packages, command lines).
    pub detail: Vec<String>,
}

/// Config files shown in the Profiles tab (relative to each layer root).
pub const FILES: [&str; 3] = ["dot.toml", "tools.toml", "shell/shared.toml"];

/// A row of the profile list; `name: None` = core only.
#[derive(Debug, Clone)]
pub struct ProfileItem {
    pub name: Option<String>,
    pub description: String,
    pub extends: Vec<String>,
}

/// Focused pane of the Profiles tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    List,
    Values,
}

/// Full text of the selected row (`K`), for values cut off in the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hover {
    pub title: String,
    pub lines: Vec<String>,
}

/// An action waiting for y/n.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    Deploy { force: bool },
    Rollback,
    UseProfile(Option<String>),
    Run(CommandItem),
}

pub struct App {
    pub root: PathBuf,
    pub dots: PathBuf,
    pub active: Option<String>,
    pub tab: Tab,

    pub links: Vec<PlanEntry>,
    pub unmanaged: Vec<(PathBuf, PathBuf)>,
    pub link_state: TableState,

    pub profiles: Vec<ProfileItem>,
    pub profile_state: ListState,
    pub file: usize,
    pub chain: Vec<String>,
    pub origins: Vec<Origin>,
    pub origin_state: TableState,

    pub commands: Vec<CommandItem>,
    pub command_state: TableState,
    /// Install groups whose packages are listed (`l` / `h`).
    pub expanded: Vec<String>,
    /// Packages marked with Space: `(group, package entry)`; `i` installs them.
    pub marked: Vec<(String, String)>,
    /// `dot` arguments to run with the terminal handed back (taken by the run loop).
    pub exec: Option<Vec<String>>,

    pub confirm: Option<Pending>,
    pub focus: Pane,
    /// First `g` of `gg` was pressed.
    pub pending_g: bool,
    pub hover: Option<Hover>,
    pub message: String,
    pub quit: bool,
}

impl App {
    pub fn new(root: &Path, active: Option<String>) -> Self {
        let mut app = Self {
            root: root.to_path_buf(),
            dots: root.join("dots"),
            active,
            tab: Tab::Links,
            links: Vec::new(),
            unmanaged: Vec::new(),
            link_state: TableState::default(),
            profiles: Vec::new(),
            profile_state: ListState::default(),
            file: 0,
            chain: Vec::new(),
            origins: Vec::new(),
            origin_state: TableState::default(),
            commands: Vec::new(),
            command_state: TableState::default(),
            expanded: Vec::new(),
            marked: Vec::new(),
            exec: None,
            confirm: None,
            focus: Pane::List,
            pending_g: false,
            hover: None,
            message: String::new(),
            quit: false,
        };
        app.refresh();
        app
    }

    /// Reload everything; errors go to the message line.
    pub fn refresh(&mut self) {
        if let Err(e) = self
            .refresh_links()
            .and_then(|()| self.refresh_profiles())
            .and_then(|()| self.refresh_commands())
        {
            self.message = format!("error: {e:#}");
        }
    }

    fn layers(&self, profile: Option<&str>) -> Result<Layers> {
        Layers::new(&self.dots, profile)
    }

    fn plan(&self) -> Result<Plan> {
        let manifest = Manifest::load(&self.layers(self.active.as_deref())?)?;
        Plan::build(&manifest, &self.root, &self.dots)
    }

    pub fn refresh_links(&mut self) -> Result<()> {
        let plan = self.plan()?;
        self.unmanaged = dot_core::plan::unmanaged_links(&plan, &self.root);
        self.links = plan.entries;
        clamp(&mut self.link_state, self.links.len());
        Ok(())
    }

    pub fn refresh_profiles(&mut self) -> Result<()> {
        let mut items = vec![ProfileItem {
            name: None,
            description: "base config only".into(),
            extends: Vec::new(),
        }];
        for name in profile::list(&self.dots)? {
            let meta = profile::read_meta(&self.dots, &name)?;
            items.push(ProfileItem {
                name: Some(name),
                description: meta.description.unwrap_or_default(),
                extends: meta.extends,
            });
        }
        self.profiles = items;
        if self.profile_state.selected().is_none() {
            let active = self.profiles.iter().position(|p| p.name == self.active);
            self.profile_state.select(Some(active.unwrap_or(0)));
        }
        clamp_list(&mut self.profile_state, self.profiles.len());
        self.refresh_origins()
    }

    pub fn selected_profile(&self) -> Option<&ProfileItem> {
        self.profile_state
            .selected()
            .and_then(|i| self.profiles.get(i))
    }

    /// Effective values of `FILES[file]` for the selected profile, with their layer.
    pub fn refresh_origins(&mut self) -> Result<()> {
        let name = self.selected_profile().and_then(|p| p.name.clone());
        let layers = self.layers(name.as_deref())?;
        self.chain = layers.chain.clone();
        self.origins = config::provenance(&layers.files(FILES[self.file]))?;
        self.origin_state.select(if self.origins.is_empty() {
            None
        } else {
            Some(0)
        });
        Ok(())
    }

    /// `dot gen` + `[install.*]` / `[upgrade]` / `[clean]` of tools.toml (active profile).
    pub fn refresh_commands(&mut self) -> Result<()> {
        let tools = Tools::load(&self.layers(self.active.as_deref())?)?;
        let mut items = vec![CommandItem {
            kind: "gen".into(),
            name: String::new(),
            pkg: None,
            args: vec!["gen".into()],
            detail: vec!["generate shell init scripts from shell/shared.toml".into()],
        }];

        let expanded = &self.expanded;
        // `packages`: rows listed under the entry when it is expanded.
        let mut section = |kind: &str, entries: Vec<(String, Vec<String>, Vec<String>)>| {
            let all = entries.iter().map(|(n, ..)| n.as_str()).collect::<Vec<_>>();
            items.push(CommandItem {
                kind: kind.into(),
                name: String::new(),
                pkg: None,
                args: vec![kind.into()],
                detail: vec![format!("all: {}", all.join(", "))],
            });
            for (name, detail, packages) in entries {
                items.push(CommandItem {
                    kind: kind.into(),
                    pkg: None,
                    args: vec![kind.into(), "--only".into(), name.clone()],
                    name: name.clone(),
                    detail,
                });
                if !expanded.contains(&name) {
                    continue;
                }
                for p in packages {
                    items.push(CommandItem {
                        kind: kind.into(),
                        name: name.clone(),
                        args: install_args(&[(name.clone(), p.clone())]),
                        detail: vec![p.clone()],
                        pkg: Some(p),
                    });
                }
            }
        };
        section(
            "install",
            tools
                .install
                .iter()
                // Groups for another OS would do nothing here.
                .filter(|(_, g)| g.applies_here())
                .map(|(n, g)| {
                    let how = match (&g.cmd, g.via) {
                        (Some(c), _) => c.clone(),
                        (None, Some(v)) => format!("{v:?}").to_lowercase(),
                        (None, None) => "?".into(),
                    };
                    (
                        n.clone(),
                        vec![format!("{how}: {}", g.packages.join(" "))],
                        g.packages.clone(),
                    )
                })
                .collect(),
        );
        let task_detail = |t: &Task| {
            let mut d: Vec<String> = t.cmds().iter().map(|c| format!("$ {c}")).collect();
            d.extend(t.paths().iter().map(|p| format!("rm -r {p}")));
            d
        };
        section(
            "upgrade",
            tools
                .upgrade
                .iter()
                .map(|(n, t)| (n.clone(), task_detail(t), Vec::new()))
                .collect(),
        );
        section(
            "clean",
            tools
                .clean
                .iter()
                .map(|(n, t)| (n.clone(), task_detail(t), Vec::new()))
                .collect(),
        );
        // Drop marks of packages no longer in tools.toml.
        self.marked.retain(|(g, p)| {
            tools
                .install
                .get(g)
                .is_some_and(|grp| grp.packages.contains(p))
        });
        self.commands = items;
        clamp(&mut self.command_state, self.commands.len());
        Ok(())
    }

    pub fn selected_command(&self) -> Option<&CommandItem> {
        self.command_state
            .selected()
            .and_then(|i| self.commands.get(i))
    }

    /// Install group of the selected row (the group row or one of its packages).
    fn selected_install_group(&self) -> Option<String> {
        self.selected_command()
            .filter(|c| c.kind == "install" && !c.name.is_empty())
            .map(|c| c.name.clone())
    }

    /// `l`: list the packages of the selected install group.
    pub fn expand(&mut self) {
        let Some(group) = self.selected_install_group() else {
            return;
        };
        if !self.expanded.contains(&group) {
            self.expanded.push(group);
            self.reload_commands();
        }
    }

    /// `h`: hide the packages again; the selection moves to the group row.
    pub fn collapse(&mut self) {
        let Some(group) = self.selected_install_group() else {
            return;
        };
        self.expanded.retain(|g| *g != group);
        self.reload_commands();
        let row = self
            .commands
            .iter()
            .position(|c| c.kind == "install" && c.name == group && c.pkg.is_none());
        self.command_state.select(row);
    }

    /// Space: mark/unmark a package, or every package of a group row.
    pub fn toggle_mark(&mut self) {
        let Some(c) = self.selected_command().cloned() else {
            return;
        };
        if c.kind != "install" || c.name.is_empty() {
            self.message = "Space marks install groups / packages".into();
            return;
        }
        let entries: Vec<(String, String)> = match &c.pkg {
            Some(p) => vec![(c.name.clone(), p.clone())],
            None => self.group_packages(&c.name),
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
    }

    fn group_packages(&self, group: &str) -> Vec<(String, String)> {
        let Ok(tools) = self
            .layers(self.active.as_deref())
            .and_then(|l| Tools::load(&l))
        else {
            return Vec::new();
        };
        tools.install.get(group).map_or_else(Vec::new, |g| {
            g.packages
                .iter()
                .map(|p| (group.to_string(), p.clone()))
                .collect()
        })
    }

    /// `i`: confirm installing the marked packages.
    pub fn install_marked(&mut self) {
        if self.marked.is_empty() {
            self.message = "nothing marked: Space on a package or group (l lists packages)".into();
            return;
        }
        let names: Vec<&str> = self.marked.iter().map(|(_, p)| p.as_str()).collect();
        self.confirm = Some(Pending::Run(CommandItem {
            kind: "install".into(),
            name: MARKED.into(),
            pkg: None,
            args: install_args(&self.marked),
            detail: vec![names.join(" ")],
        }));
    }

    fn reload_commands(&mut self) {
        if let Err(e) = self.refresh_commands() {
            self.message = format!("error: {e:#}");
        }
    }

    /// Number of links a deploy would change.
    pub fn pending_changes(&self) -> usize {
        self.links
            .iter()
            .filter(|e| e.action != dot_core::Action::Ok)
            .count()
    }

    pub fn run_pending(&mut self, pending: Pending) {
        let result = match pending {
            Pending::Deploy { force } => self.deploy(force),
            Pending::Rollback => self.rollback(),
            Pending::UseProfile(name) => self.use_profile(name),
            Pending::Run(item) => {
                if item.name == MARKED {
                    self.marked.clear();
                }
                self.exec = Some(item.args);
                Ok(())
            }
        };
        if let Err(e) = result {
            self.message = format!("error: {e:#}");
        }
    }

    fn deploy(&mut self, force: bool) -> Result<()> {
        let plan = self.plan()?;
        let report = apply::apply(&plan, &Options::default_paths(force)?)?;
        self.message = format!(
            "deployed: {} changed, {} skipped{}",
            report.changed.len(),
            report.skipped.len(),
            if report.skipped.is_empty() {
                ""
            } else {
                " (conflicts need force: f)"
            }
        );
        self.refresh_links()
    }

    fn rollback(&mut self) -> Result<()> {
        let log = apply::rollback(&Options::default_paths(false)?, false)?;
        self.message = format!("rolled back {} link(s)", log.len());
        self.refresh_links()
    }

    fn use_profile(&mut self, name: Option<String>) -> Result<()> {
        profile::save(name.as_deref())?;
        self.message = match &name {
            Some(n) => format!("active profile: {n} — run `dot gen`, then deploy (d)"),
            None => "profile cleared (core only) — run `dot gen`, then deploy (d)".into(),
        };
        self.active = name;
        self.refresh_links()?;
        self.refresh_commands()
    }

    pub fn next_file(&mut self) {
        self.file = (self.file + 1) % FILES.len();
        if let Err(e) = self.refresh_origins() {
            self.message = format!("error: {e:#}");
        }
    }

    pub fn move_profile(&mut self, delta: isize) {
        step_list(&mut self.profile_state, self.profiles.len(), delta);
        if let Err(e) = self.refresh_origins() {
            self.message = format!("error: {e:#}");
        }
    }

    /// Move the selection of the focused list/table (clamped).
    pub fn move_by(&mut self, delta: isize) {
        match (self.tab, self.focus) {
            (Tab::Links, _) => step_table(&mut self.link_state, self.links.len(), delta),
            (Tab::Profiles, Pane::List) => self.move_profile(delta),
            (Tab::Profiles, Pane::Values) => {
                step_table(&mut self.origin_state, self.origins.len(), delta)
            }
            (Tab::Commands, _) => step_table(&mut self.command_state, self.commands.len(), delta),
        }
    }

    /// `gg` / `G`.
    pub fn jump(&mut self, first: bool) {
        self.move_by(if first {
            isize::MIN / 2
        } else {
            isize::MAX / 2
        });
    }

    /// `K`: full text of the selected row of the focused list/table.
    pub fn open_hover(&mut self) {
        self.hover = match (self.tab, self.focus) {
            (Tab::Links, _) => self
                .link_state
                .selected()
                .and_then(|i| self.links.get(i))
                .map(|e| Hover {
                    title: format!("link [{}]", e.pkg),
                    lines: vec![
                        format!("state: {}", e.action),
                        format!("dst:   {}", e.dst.display()),
                        format!("src:   {}", e.src.display()),
                    ],
                }),
            (Tab::Profiles, Pane::List) => self.selected_profile().map(|p| {
                let name = p.name.clone().unwrap_or_else(|| "(core only)".into());
                let layers = match &p.name {
                    Some(n) => profile::chain(&self.dots, n)
                        .map(|c| format!("core -> {}", c.join(" -> ")))
                        .unwrap_or_else(|e| format!("error: {e:#}")),
                    None => "core".into(),
                };
                Hover {
                    title: format!("profile [{name}]"),
                    lines: vec![
                        format!("description: {}", p.description),
                        format!("extends:     {}", p.extends.join(", ")),
                        format!("layers:      {layers}"),
                        format!(
                            "dir:         {}",
                            p.name
                                .as_deref()
                                .map_or_else(
                                    || profile::core_dir(&self.dots),
                                    |n| profile::profile_dir(&self.dots, n)
                                )
                                .display()
                        ),
                    ],
                }
            }),
            (Tab::Profiles, Pane::Values) => self
                .origin_state
                .selected()
                .and_then(|i| self.origins.get(i))
                .map(|o| Hover {
                    title: format!("{} [{}]", FILES[self.file], o.key),
                    lines: vec![
                        format!("key:   {}", o.key),
                        format!("value: {}", o.value),
                        format!("from:  {}/{}", o.layer, FILES[self.file]),
                    ],
                }),
            (Tab::Commands, _) => self.selected_command().map(|c| Hover {
                title: format!("dot {}", c.args.join(" ")),
                lines: c.detail.clone(),
            }),
        };
        if self.hover.is_none() {
            self.message = "nothing selected".into();
        }
    }
}

/// `name` of the `CommandItem` that installs the marked packages.
pub const MARKED: &str = "(marked)";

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

pub fn step_table(state: &mut TableState, len: usize, delta: isize) {
    if len == 0 {
        return;
    }
    let cur = state.selected().unwrap_or(0) as isize;
    state.select(Some((cur + delta).clamp(0, len as isize - 1) as usize));
}

fn step_list(state: &mut ListState, len: usize, delta: isize) {
    if len == 0 {
        return;
    }
    let cur = state.selected().unwrap_or(0) as isize;
    state.select(Some((cur + delta).clamp(0, len as isize - 1) as usize));
}

fn clamp(state: &mut TableState, len: usize) {
    state.select(match (state.selected(), len) {
        (_, 0) => None,
        (None, _) => Some(0),
        (Some(i), n) => Some(i.min(n - 1)),
    });
}

fn clamp_list(state: &mut ListState, len: usize) {
    state.select(match (state.selected(), len) {
        (_, 0) => None,
        (None, _) => Some(0),
        (Some(i), n) => Some(i.min(n - 1)),
    });
}
