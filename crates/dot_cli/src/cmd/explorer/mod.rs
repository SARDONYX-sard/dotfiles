//! `dot explorer`: the folder views of Windows Explorer (`[explorer]` in dot.toml).
//!
//! Explorer saves the view of each folder in the registry, but only of 5000 folders. Once
//! it is full, a new folder takes the place of another one, whose view is lost.
//!
//! ```text
//! HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell
//! ├─ BagMRU Size        how many folders are remembered (default: 5000)
//! ├─ BagMRU\0\1\..      tree of the folders, each with the number of its view (`NodeSlot`)
//! └─ Bags\<number>\Shell\{type of the folder}    the view: `Mode`, `IconSize`
//! ```

#[cfg(windows)]
mod com;
#[cfg(windows)]
mod process;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod saved;
#[cfg(windows)]
mod snapshot;
#[cfg(windows)]
mod window;

use std::path::PathBuf;

use anyhow::Result;
use dot_core::manifest::Explorer;

/// What to do.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Request {
    /// Back up and clear all views, then set those of the config.
    Reset {
        config: Explorer,
        yes: bool,
    },
    /// Set the views of the config, and leave the others alone.
    Keep {
        config: Explorer,
    },
    Show,
    Backup,
    Restore {
        file: PathBuf,
        yes: bool,
    },
}

#[cfg(windows)]
pub fn run(req: Request) -> Result<()> {
    imp::run(req)
}

#[cfg(not(windows))]
pub fn run(_req: Request) -> Result<()> {
    anyhow::bail!("`dot explorer` is Windows-only")
}

#[cfg(windows)]
mod imp {
    use std::borrow::Cow;
    use std::path::{Path, PathBuf};

    use anyhow::{Context as _, Result, bail};
    use dot_core::manifest::{Explorer, FolderLook};

    use super::{Request, process, registry::Key, saved, snapshot, window};

    const ROOT: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell";

    /// "This PC" has no path, but its GUID opens it.
    const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

    pub fn run(req: Request) -> Result<()> {
        match req {
            Request::Show => show(),
            Request::Backup => backup(),
            Request::Restore { file, yes } => {
                let snapshot = snapshot::Snapshot::load(&file)?;
                if !confirm_stop(yes)? {
                    return Ok(());
                }
                snapshot.restore(ROOT, process::stop_all)?;
                process::wait_for_shell()?;
                println!("restored {}", file.display());
                Ok(())
            }
            Request::Keep { config } => {
                let views = existing(&config)?;
                set_limit(&config)?;
                set_views(&views)
            }
            Request::Reset { config, yes } => {
                let views = existing(&config)?;
                backup()?;
                if !confirm_stop(yes)? {
                    return Ok(());
                }
                set_limit(&config)?;
                snapshot::clear(ROOT, process::stop_all)?;
                if !config.guess_types {
                    Key::create(&format!(r"{ROOT}\Bags\AllFolders\Shell"))?
                        .set_string("FolderType", "NotSpecified")?;
                }
                process::wait_for_shell()?;
                set_views(&views)
            }
        }
    }

    fn show() -> Result<()> {
        let root = Key::open(ROOT)?.context("Explorer has saved no views")?;
        let views = saved::read(&root)?;
        for view in &views {
            println!("{view}");
        }
        let limit = root.dword("BagMRU Size").unwrap_or(5000);
        println!("{} views (limit: {limit} folders)", views.len());
        Ok(())
    }

    /// `~/.local/state/dot/explorer/20261228-060000.json`
    fn backup() -> Result<()> {
        let name = jiff::ZonedDateTime::now()
            .strftime("%Y%m%d-%H%M%S.json")
            .to_string();
        let dir = dot_core::state::State::default_path()?.with_file_name("explorer");
        std::fs::create_dir_all(&dir)?;
        let file = dir.join(name);

        snapshot::Snapshot::take(ROOT)?.save(&file)?;
        println!("backup: {}", file.display());
        println!("  undo: dot explorer --restore \"{}\"", file.display());
        Ok(())
    }

    /// The folders of the config that are there.
    fn existing(config: &Explorer) -> Result<Vec<(PathBuf, FolderLook)>> {
        let mut looks = Vec::with_capacity(config.views.len());
        for (template, look) in &config.views {
            if template == "{pc}" {
                looks.push((PathBuf::from(THIS_PC), *look));
                continue;
            }
            let path = dot_core::path::expand(template)?;
            if path.is_dir() {
                looks.push((path, *look));
            } else {
                println!("- {}: skipped (not found)", path.display());
            }
        }
        Ok(looks)
    }

    fn set_limit(config: &Explorer) -> Result<()> {
        if let Some(limit) = config.limit {
            Key::create(ROOT)?.set_dword("BagMRU Size", limit)?;
        }
        Ok(())
    }

    /// Explorer itself saves the views, when their windows close. Then they are read from new windows.
    fn set_views(looks: &[(PathBuf, FolderLook)]) -> Result<()> {
        let explorers = process::ids()?;
        let shell = window::Shell::new()?;

        // Once more for those that were not kept, e.g. as the user has worked in Explorer.
        let first = set_and_check(&shell, looks);
        let failed = set_and_check(&shell, &first);
        for (path, look) in looks {
            let is_kept = !failed.iter().any(|(other, _)| other == path);
            let mark = if is_kept {
                "\x1b[32mok\x1b[0m"
            } else {
                "\x1b[31mNG\x1b[0m"
            };
            println!("{mark} {} {:?}", label(path), look.view());
        }

        // With "Launch folder windows in a separate process", each window leaves a process of 180 MB.
        if shell.windows()?.is_empty() {
            process::stop_except(&explorers)?;
        }
        if !failed.is_empty() {
            bail!("{} of {} views were not kept", failed.len(), looks.len());
        }
        Ok(())
    }

    /// The folders whose view was not kept.
    fn set_and_check(
        shell: &window::Shell,
        looks: &[(PathBuf, FolderLook)],
    ) -> Vec<(PathBuf, FolderLook)> {
        let results: Vec<_> = looks
            .iter()
            .map(|(path, look)| shell.set_look(path, *look))
            .collect();

        let mut failed = Vec::new();
        for ((path, look), result) in looks.iter().zip(results) {
            if let Err(e) = result.and_then(|()| shell.check_look(path, *look)) {
                println!("- {}: {e:#}", label(path));
                failed.push((path.clone(), *look));
            }
        }
        failed
    }

    fn label(path: &Path) -> Cow<'_, str> {
        if path == Path::new(THIS_PC) {
            "This PC".into()
        } else {
            path.to_string_lossy()
        }
    }

    fn confirm_stop(yes: bool) -> Result<bool> {
        println!("Explorer is stopped: its windows close, and files that it is copying stop.");
        Ok(yes || crate::cmd::install::confirm("continue?")?)
    }
}
