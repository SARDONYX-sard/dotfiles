//! Windows of Explorer.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use dot_core::manifest::{FolderLook, GroupBy};

use super::com::{Arg, Object, Output};

pub struct Shell(Object);

impl Shell {
    pub fn new() -> Result<Self> {
        Object::shell().map(Self)
    }

    /// Those that are open.
    pub fn windows(&self) -> Result<Vec<Object>> {
        let windows = self.0.get("Windows", &[])?.object()?;
        let count = windows.get("Count", &[])?.int()?;
        let mut found = Vec::new();
        for index in 0..i32::try_from(count)? {
            // One can be closed in the meantime.
            if let Output::Object(window) = windows.get("Item", &[Arg::Int(index)])? {
                found.push(window);
            }
        }
        Ok(found)
    }

    /// Explorer saves it when the window closes.
    pub fn set_look(&self, folder: &Path, look: FolderLook) -> Result<()> {
        self.with_window(folder, |document| {
            let view = look.view();
            document.set("CurrentViewMode", Arg::Int(i32::try_from(view.mode())?))?;
            document.set("IconSize", Arg::Int(i32::try_from(view.icon_size())?))?;

            // Only if it is another one: it may open the groups that the user has closed.
            if let Some(group) = look.group_by()
                && !is_grouped_by(document, group)?
            {
                document.set("GroupBy", Arg::Str(group.property()))?;
            }
            Ok(())
        })
    }

    /// Fails if the folder opens with another look.
    pub fn check_look(&self, folder: &Path, look: FolderLook) -> Result<()> {
        const AT_MOST: Duration = Duration::from_secs(3);

        self.with_window(folder, |document| {
            let start = Instant::now();
            loop {
                let mode = document.get("CurrentViewMode", &[])?.int()?;
                let is_grouped = match look.group_by() {
                    Some(group) => is_grouped_by(document, group)?,
                    None => true,
                };
                if mode == i64::from(look.view().mode()) && is_grouped {
                    return Ok(());
                }
                // It was seen to have the default view (details) at first.
                if start.elapsed() > AT_MOST {
                    let group = document.get("GroupBy", &[])?.string()?;
                    bail!("it opens with the view mode {mode}, grouped by `{group}`");
                }
                wait(100);
            }
        })
    }

    /// Opens a window for `action`, and closes it.
    fn with_window<T>(
        &self,
        folder: &Path,
        action: impl FnOnce(&Object) -> Result<T>,
    ) -> Result<T> {
        const AT_MOST: Duration = Duration::from_secs(10);

        let folder = folder.to_str().context("the path is not Unicode")?;
        let before: Vec<i64> = self.windows()?.iter().filter_map(handle).collect();
        self.0.get("Open", &[Arg::Str(folder)])?;

        let start = Instant::now();
        let window = loop {
            // Never one of the user, which would be closed: also not a new tab in it.
            let window = self.windows()?.into_iter().find(|window| {
                handle(window).is_some_and(|handle| !before.contains(&handle))
                    && path(window).is_ok_and(|path| path.eq_ignore_ascii_case(folder))
            });
            if let Some(window) = window {
                break window;
            }
            if start.elapsed() > AT_MOST {
                bail!("its window did not open: close the windows of Explorer and retry");
            }
            wait(100);
        };

        // The view is there some time after the window, and is saved some time after it is set.
        wait(700);
        let result = document(&window).and_then(|document| action(&document));
        wait(300);
        window.get("Quit", &[])?;
        wait(700);
        result
    }
}

fn is_grouped_by(document: &Object, group: GroupBy) -> Result<bool> {
    let current = document.get("GroupBy", &[])?.string()?;
    // A `-` before the name is the descending order.
    Ok(current.trim_start_matches(['+', '-']) == group.property())
}

fn handle(window: &Object) -> Option<i64> {
    window.get("HWND", &[]).ok()?.int().ok()
}

fn document(window: &Object) -> Result<Object> {
    window.get("Document", &[])?.object()
}

fn path(window: &Object) -> Result<String> {
    let folder = document(window)?.get("Folder", &[])?.object()?;
    let item = folder.get("Self", &[])?.object()?;
    item.get("Path", &[])?.string()
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
