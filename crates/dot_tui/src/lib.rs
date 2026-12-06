//! `dot tui`: Links (state / deploy / rollback), Profiles (switch / where each
//! setting comes from) and Commands (install / upgrade / clean / gen, run with
//! the terminal handed back).
//!
//! - `app`: shared state (popups, status line) and the actions behind them
//! - `tabs::*`: each tab's rows, keys, hover text and drawing
//! - `ui`: header, footer and popups

mod app;
mod tabs;
mod ui;

use std::io::Write as _;
use std::path::Path;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use app::{App, Repo};

/// Run the TUI until `q`. `root` is the repo root; `active` the active profile.
pub fn run(root: &Path, active: Option<String>) -> Result<()> {
    let mut app = App::new(root, active);
    let mut terminal = ratatui::init(); // also restores the terminal on panic
    let result = (|| -> Result<()> {
        while !app.quit {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            if let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                app.on_key(key.code);
            }
            if let Some(args) = app.exec.take() {
                ratatui::restore();
                let message = exec_dot(&app.repo, &args);
                terminal = ratatui::init();
                app.reload();
                app.message = message?;
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}

/// Run `dot <args>` with the normal terminal (TUI suspended), then wait for Enter.
fn exec_dot(repo: &Repo, args: &[String]) -> Result<String> {
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("--root").arg(&repo.root);
    cmd.arg("--profile")
        .arg(repo.active.as_deref().unwrap_or(""));
    cmd.args(args);
    let line = format!("dot {}", args.join(" "));
    println!("\x1b[36m$ {line}\x1b[0m");
    let result = match cmd.status() {
        Ok(s) if s.success() => format!("`{line}`: done"),
        Ok(s) => format!("`{line}`: failed ({s})"),
        Err(e) => format!("`{line}`: {e}"),
    };
    print!("\n{result}. Press Enter to return to the TUI...");
    std::io::stdout().flush()?;
    std::io::stdin().read_line(&mut String::new())?;
    Ok(result)
}

/// Helpers for the per-file tests: an `App` on this repo and its screen.
#[cfg(test)]
mod test_util {
    use std::path::{Path, PathBuf};

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyCode;

    use crate::app::App;

    pub(crate) fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .canonicalize()
            .unwrap()
    }

    /// `App` on this repo with the `sardonyx` profile; fails on load errors.
    pub(crate) fn app() -> App {
        let app = App::new(&repo_root(), Some("sardonyx".into()));
        assert!(app.message.is_empty(), "load error: {}", app.message);
        app
    }

    pub(crate) fn keys(app: &mut App, codes: &[KeyCode]) {
        for &code in codes {
            app.on_key(code);
        }
    }

    /// Rendered frame as text.
    pub(crate) fn screen(app: &mut App) -> String {
        let mut t = Terminal::new(TestBackend::new(140, 30)).unwrap();
        t.draw(|f| crate::ui::draw(f, app)).unwrap();
        let buf = t.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            )
    }
}
