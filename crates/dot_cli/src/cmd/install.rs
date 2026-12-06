//! `dot install`: install the `[install.*]` groups of tools.toml (core + profiles).
//!
//! Each group becomes a task for the shared runner (`cmd::tasks`): skipped when
//! its package manager is missing, run in file order. Package managers skip
//! already-installed packages themselves, so re-running is safe.
//!
//! Groups without `os` apply to the OS of their `via` (`Via::default_os`).
//!
//! When a selected group needs scoop / Homebrew and it is missing, its official
//! installer runs first, after a confirmation (`--yes` skips it). Without a
//! terminal and `--yes`, the groups that need it are skipped instead.

use std::io::{IsTerminal, Write};

use anyhow::{Result, bail};
use dot_core::tools::{Cmds, Task, ToolGroup, Via};
use indexmap::IndexMap;

use super::tasks;

/// Install command for `via`; `each` = the manager takes one package per call.
fn builtin(via: Via) -> (&'static str, bool) {
    match via {
        Via::Scoop => ("scoop install", false),
        // No `sudo`: Windows' sudo.exe defaults to a new window, so output and
        // exit status would be lost. Elevation is checked in `to_task` instead.
        Via::ScoopGlobal => ("scoop install --global", false),
        Via::ScoopBucket => ("scoop bucket add", true),
        Via::Winget => (
            "winget install --exact --accept-package-agreements --accept-source-agreements --id",
            true,
        ),
        Via::Cargo if which::which("cargo-binstall").is_ok() => ("cargo binstall -y", false),
        Via::Cargo => ("cargo install", false),
        Via::Apt => ("sudo apt install -y", false),
        Via::Pacman => ("sudo pacman -S --needed --noconfirm", false),
        Via::Brew => ("brew install", false),
        Via::Pipx => ("pipx install", false),
        Via::Npm => ("npm install -g", false),
    }
}

/// `$SCOOP/buckets/<name>` (default `~/scoop`). `entry` may be `"name url"`.
fn scoop_bucket_exists(entry: &str) -> bool {
    let name = entry.split_whitespace().next().unwrap_or(entry);
    let root = std::env::var_os("SCOOP")
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join("scoop")));
    root.is_some_and(|r| r.join("buckets").join(name).is_dir())
}

/// Whether this process runs as administrator (always true off Windows; the
/// commands there use `sudo` themselves).
fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn IsUserAnAdmin() -> i32;
        }
        // SAFETY: no arguments; only queries the current process token.
        unsafe { IsUserAnAdmin() != 0 }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// `None` when there is nothing left to do (e.g. all buckets already added).
fn to_task(name: &str, g: &ToolGroup, packages: &[&String]) -> Result<Option<Task>> {
    let (cmd, each) = match (&g.cmd, g.via) {
        (Some(c), _) => (c.clone(), g.each),
        (None, Some(v)) => {
            let (c, each) = builtin(v);
            (c.to_string(), each || g.each)
        }
        (None, None) => bail!("[install.{name}] needs `via` or `cmd`"),
    };
    if g.cmd.is_none() && g.via == Some(Via::ScoopGlobal) && !is_elevated() {
        println!("- {name}: skipped (needs an elevated shell for `scoop install --global`)");
        return Ok(None);
    }
    // `scoop bucket add` fails (exit 2) for buckets that already exist.
    let packages: Vec<&String> = if g.cmd.is_none() && g.via == Some(Via::ScoopBucket) {
        packages
            .iter()
            .copied()
            .filter(|p| !scoop_bucket_exists(p))
            .collect()
    } else {
        packages.to_vec()
    };
    if packages.is_empty() {
        println!("- {name}: nothing to do");
        return Ok(None);
    }
    let lines = if each {
        packages.iter().map(|p| format!("{cmd} {p}")).collect()
    } else {
        vec![format!(
            "{cmd} {}",
            packages
                .iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        )]
    };
    Ok(Some(Task::Full {
        cmd: Some(Cmds::Many(lines)),
        paths: Vec::new(),
        requires: None, // program of the command (sudo skipped)
        unless: None,
        os: g.os.clone(),
    }))
}

/// Package manager that `dot install` can install itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Scoop,
    Brew,
}

impl Manager {
    fn of(via: Via) -> Option<Self> {
        match via {
            Via::Scoop | Via::ScoopGlobal | Via::ScoopBucket if cfg!(windows) => Some(Self::Scoop),
            Via::Brew if !cfg!(windows) => Some(Self::Brew),
            _ => None,
        }
    }

    fn program(self) -> &'static str {
        match self {
            Self::Scoop => "scoop",
            Self::Brew => "brew",
        }
    }

    /// Official installer, run through a shell.
    fn installer(self) -> (&'static str, Vec<String>) {
        match self {
            // The scoop installer refuses to run elevated unless told so.
            Self::Scoop => (
                "powershell",
                vec![
                    "-NoProfile".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    if is_elevated() {
                        "& ([scriptblock]::Create((Invoke-RestMethod https://get.scoop.sh))) -RunAsAdmin"
                    } else {
                        "Invoke-RestMethod https://get.scoop.sh | Invoke-Expression"
                    }
                    .into(),
                ],
            ),
            Self::Brew => (
                "bash",
                vec![
                    "-c".into(),
                    r#"/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)""#.into(),
                ],
            ),
        }
    }

    /// Where the installer puts the program (not yet in this process' PATH).
    fn bin_dirs(self) -> Vec<std::path::PathBuf> {
        let home = dirs::home_dir().unwrap_or_default();
        match self {
            Self::Scoop => vec![
                std::env::var_os("SCOOP")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| home.join("scoop"))
                    .join("shims"),
            ],
            Self::Brew => vec![
                "/opt/homebrew/bin".into(),
                "/usr/local/bin".into(),
                "/home/linuxbrew/.linuxbrew/bin".into(),
                home.join(".linuxbrew").join("bin"),
            ],
        }
    }

    /// Install the manager and add it to PATH for the rest of this run.
    /// `Ok(false)`: declined (or no terminal to ask and no `--yes`).
    fn install(self, dry_run: bool, yes: bool) -> Result<bool> {
        let (prog, args) = self.installer();
        println!("[32m==> {} (not installed)[0m", self.program());
        println!("    $ {prog} {}", args.join(" "));
        if dry_run {
            return Ok(true);
        }
        if !yes && !confirm(&format!("Run the official {} installer?", self.program()))? {
            return Ok(false);
        }
        let status = std::process::Command::new(which::which(prog)?)
            .args(&args)
            .status()?;
        if !status.success() {
            bail!("installing {} failed: exit status {status}", self.program());
        }
        let mut paths: Vec<_> = self
            .bin_dirs()
            .into_iter()
            .filter(|d| {
                d.join(self.program()).exists()
                    || d.join(format!("{}.cmd", self.program())).exists()
            })
            .collect();
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        // SAFETY: single-threaded here; only child processes read PATH afterwards.
        unsafe { std::env::set_var("PATH", std::env::join_paths(paths)?) };
        if which::which(self.program()).is_err() {
            bail!(
                "{} was installed but is not in PATH; open a new shell and re-run",
                self.program()
            );
        }
        Ok(true)
    }
}

/// `[y/N]` on the terminal; `false` without one.
fn confirm(question: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        return Ok(false);
    }
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}

/// Package name of an entry (`"name url"` buckets -> `name`).
fn package_name(entry: &str) -> &str {
    entry.split_whitespace().next().unwrap_or(entry)
}

/// Whether `entry` of group `group` matches a `--package` spec: `name` or `group:name`.
fn spec_matches(spec: &str, group: &str, entry: &str) -> bool {
    let pkg = match spec.split_once(':') {
        Some((g, p)) if g == group => p,
        Some(_) => return false,
        None => spec,
    };
    package_name(entry) == pkg
}

/// `packages`: only these packages (`name` or `group:name`) of the selected groups.
/// `yes`: install a missing scoop / Homebrew without asking.
pub fn run(
    groups: &IndexMap<String, ToolGroup>,
    opts: &tasks::Opts,
    packages: &[String],
    yes: bool,
) -> Result<()> {
    // Select by group name here: groups with nothing to do never become tasks.
    for name in opts.only.iter().chain(&opts.skip) {
        if !groups.contains_key(name) {
            let known = groups.keys().cloned().collect::<Vec<_>>().join(", ");
            bail!("unknown group `{name}` (known: {known})");
        }
    }
    // Groups named in --only (or packages given) for another OS: say so instead of
    // silently doing nothing (`-p` specs of them are skipped, not an error).
    let other_os: Vec<&String> = groups
        .iter()
        .filter(|(name, g)| {
            !g.applies_here()
                && !opts.skip.contains(name)
                && (opts.only.contains(name)
                    || packages
                        .iter()
                        .any(|s| g.packages.iter().any(|e| spec_matches(s, name, e))))
        })
        .map(|(name, g)| {
            println!("- {name}: skipped ({} only)", g.os_names().join("/"));
            name
        })
        .collect();
    let mut selected: Vec<(&String, &ToolGroup, Vec<&String>)> = groups
        .iter()
        .filter(|(name, g)| {
            (opts.only.is_empty() || opts.only.contains(name))
                && !opts.skip.contains(name)
                && g.applies_here()
        })
        .map(|(name, g)| {
            let pkgs: Vec<&String> = g
                .packages
                .iter()
                .filter(|e| {
                    packages.is_empty() || packages.iter().any(|s| spec_matches(s, name, e))
                })
                .collect();
            (name, g, pkgs)
        })
        .filter(|(_, _, pkgs)| packages.is_empty() || !pkgs.is_empty())
        .collect();
    for spec in packages {
        if other_os.iter().any(|name| {
            groups[name.as_str()]
                .packages
                .iter()
                .any(|e| spec_matches(spec, name, e))
        }) {
            continue;
        }
        if !selected
            .iter()
            .any(|(name, _, pkgs)| pkgs.iter().any(|e| spec_matches(spec, name, e)))
        {
            bail!("package `{spec}` is not in any selected [install.*] group for this OS");
        }
    }

    // Missing scoop / brew: install it before the groups that use it.
    let mut managers: Vec<Manager> = Vec::new();
    for m in selected
        .iter()
        .filter(|(_, g, _)| g.cmd.is_none())
        .filter_map(|(_, g, _)| g.via.and_then(Manager::of))
    {
        if !managers.contains(&m) {
            managers.push(m);
        }
    }
    for m in managers {
        if which::which(m.program()).is_err() && !m.install(opts.dry_run, yes)? {
            println!(
                "- {} not installed: skipping the groups that need it (`dot install --yes` installs it)",
                m.program()
            );
            selected.retain(|(_, g, _)| g.cmd.is_some() || g.via.and_then(Manager::of) != Some(m));
        }
    }

    let mut tasks_map = IndexMap::new();
    for (name, g, pkgs) in selected {
        if let Some(task) = to_task(name, g, &pkgs)? {
            tasks_map.insert(name.clone(), task);
        }
    }
    let opts = tasks::Opts {
        only: Vec::new(),
        skip: Vec::new(),
        dry_run: opts.dry_run,
    };
    tasks::run(&tasks_map, &opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_specs() {
        assert!(spec_matches("sed", "cli", "sed"));
        assert!(spec_matches("cli:sed", "cli", "sed"));
        assert!(!spec_matches("dev:sed", "cli", "sed"));
        assert!(spec_matches("jp", "buckets", "jp https://github.com/x/jp"));
        assert!(!spec_matches("se", "cli", "sed"));
    }
}
