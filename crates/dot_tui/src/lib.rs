//! `dot tui`: Links (state / deploy / rollback), Profiles (switch / where each
//! setting comes from) and Commands (install / upgrade / clean / gen, run with
//! the terminal handed back). Rendering is in `ui`, state and actions in `app`.

mod app;
mod ui;

use std::io::Write as _;
use std::path::Path;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

pub use app::App;
use app::{Pane, Pending, Tab};

/// Run `dot <args>` with the normal terminal (TUI suspended), then wait for Enter.
fn exec_dot(app: &App, args: &[String]) -> Result<String> {
    let exe = std::env::current_exe()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--root").arg(&app.root);
    cmd.arg("--profile")
        .arg(app.active.as_deref().unwrap_or(""));
    cmd.args(args);
    println!("\x1b[36m$ dot {}\x1b[0m", args.join(" "));
    let result = match cmd.status() {
        Ok(s) if s.success() => format!("`dot {}`: done", args.join(" ")),
        Ok(s) => format!("`dot {}`: failed ({s})", args.join(" ")),
        Err(e) => format!("`dot {}`: {e}", args.join(" ")),
    };
    print!("\n{result}. Press Enter to return to the TUI...");
    std::io::stdout().flush()?;
    std::io::stdin().read_line(&mut String::new())?;
    Ok(result)
}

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
                handle_key(&mut app, key.code);
            }
            if let Some(args) = app.exec.take() {
                ratatui::restore();
                let msg = exec_dot(&app, &args);
                terminal = ratatui::init();
                app.refresh();
                app.message = msg?;
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}

pub fn handle_key(app: &mut App, code: KeyCode) {
    // Popups take the key first.
    if app.hover.take().is_some() {
        return; // any key closes the hover
    }
    if let Some(pending) = app.confirm.take() {
        if matches!(code, KeyCode::Char('y') | KeyCode::Char('Y')) {
            app.run_pending(pending);
        } else {
            app.message = "cancelled".into();
        }
        return;
    }
    app.message.clear();

    // `gg`: only when the previous key was `g`.
    let was_g = std::mem::take(&mut app.pending_g);
    match code {
        KeyCode::Char('g') if was_g => return app.jump(true),
        KeyCode::Char('g') => {
            app.pending_g = true;
            return;
        }
        _ => {}
    }

    match code {
        KeyCode::Char('q') | KeyCode::Esc => app.quit = true,
        KeyCode::Tab => app.tab = app.tab.cycle(1),
        KeyCode::BackTab => app.tab = app.tab.cycle(-1),
        KeyCode::Char('1') => app.tab = Tab::Links,
        KeyCode::Char('2') => app.tab = Tab::Profiles,
        KeyCode::Char('3') => app.tab = Tab::Commands,
        KeyCode::Char('r') => {
            app.refresh();
            if app.message.is_empty() {
                app.message = "reloaded".into();
            }
        }
        KeyCode::Char('j') | KeyCode::Down => app.move_by(1),
        KeyCode::Char('k') | KeyCode::Up => app.move_by(-1),
        KeyCode::PageDown => app.move_by(10),
        KeyCode::PageUp => app.move_by(-10),
        KeyCode::Char('G') | KeyCode::End => app.jump(false),
        KeyCode::Home => app.jump(true),
        KeyCode::Char('K') => app.open_hover(),
        _ => match app.tab {
            Tab::Links => links_key(app, code),
            Tab::Profiles => profiles_key(app, code),
            Tab::Commands => commands_key(app, code),
        },
    }
}

fn links_key(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char('d') | KeyCode::Char('f') if app.pending_changes() == 0 => {
            app.message = "nothing to deploy: every link is ok".into();
        }
        KeyCode::Char('d') => app.confirm = Some(Pending::Deploy { force: false }),
        KeyCode::Char('f') => app.confirm = Some(Pending::Deploy { force: true }),
        KeyCode::Char('u') => app.confirm = Some(Pending::Rollback),
        _ => {}
    }
}

fn profiles_key(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char('h') | KeyCode::Left => app.focus = Pane::List,
        KeyCode::Char('l') | KeyCode::Right => app.focus = Pane::Values,
        KeyCode::Char('t') => app.next_file(),
        KeyCode::Enter => {
            if let Some(p) = app.selected_profile() {
                if p.name == app.active {
                    app.message = "already active".into();
                } else {
                    app.confirm = Some(Pending::UseProfile(p.name.clone()));
                }
            }
        }
        _ => {}
    }
}

fn commands_key(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char('l') | KeyCode::Right => return app.expand(),
        KeyCode::Char('h') | KeyCode::Left => return app.collapse(),
        KeyCode::Char(' ') => return app.toggle_mark(),
        KeyCode::Char('i') => return app.install_marked(),
        _ => {}
    }
    let Some(item) = app.selected_command().cloned() else {
        return;
    };
    match code {
        KeyCode::Enter => app.confirm = Some(Pending::Run(item)),
        // Dry run: harmless, no confirmation.
        KeyCode::Char('n') => {
            let mut args = item.args;
            args.push("--dry-run".into());
            app.exec = Some(args);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn repo_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .canonicalize()
            .unwrap()
    }

    fn screen(app: &mut App) -> String {
        let mut t = Terminal::new(TestBackend::new(140, 30)).unwrap();
        t.draw(|f| ui::draw(f, app)).unwrap();
        let buf = t.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn renders_both_tabs_and_navigates() {
        let mut app = App::new(&repo_root(), Some("sardonyx".into()));
        assert!(app.message.is_empty(), "load error: {}", app.message);

        let links = screen(&mut app);
        assert!(
            links.contains("1 Links") && links.contains("profile: sardonyx"),
            "{links}"
        );
        assert!(links.contains("git_local"), "profile link listed:\n{links}");

        handle_key(&mut app, KeyCode::Char('2'));
        let profiles = screen(&mut app);
        assert!(
            profiles.contains("(core only)") && profiles.contains("* sardonyx"),
            "{profiles}"
        );
        assert!(
            profiles.contains("profiles/sardonyx"),
            "provenance column:\n{profiles}"
        );

        // Switch file and move to "core only": no profile layer values remain.
        handle_key(&mut app, KeyCode::Char('t'));
        assert!(screen(&mut app).contains("tools.toml"));
        handle_key(&mut app, KeyCode::Char('k'));
        assert!(app.origins.iter().all(|o| o.layer == "core"));

        // Enter asks for confirmation; `n` cancels without touching the saved profile.
        handle_key(&mut app, KeyCode::Enter);
        assert_eq!(app.confirm, Some(Pending::UseProfile(None)));
        assert!(screen(&mut app).contains("Confirm"));
        handle_key(&mut app, KeyCode::Char('n'));
        assert!(app.confirm.is_none() && app.active.as_deref() == Some("sardonyx"));

        handle_key(&mut app, KeyCode::Char('q'));
        assert!(app.quit);
    }

    #[test]
    fn commands_tab_runs_after_confirmation() {
        let mut app = App::new(&repo_root(), Some("sardonyx".into()));
        handle_key(&mut app, KeyCode::Char('3'));
        let text = screen(&mut app);
        assert!(
            text.contains("3 Commands") && text.contains("upgrade"),
            "{text}"
        );
        assert!(
            app.commands
                .iter()
                .any(|c| c.args == ["install", "--only", "cargo_cli"])
        );

        // Tab cycles back to Links.
        handle_key(&mut app, KeyCode::Tab);
        assert_eq!(app.tab, Tab::Links);
        handle_key(&mut app, KeyCode::BackTab);
        assert_eq!(app.tab, Tab::Commands);

        // `n`: dry run without confirmation.
        handle_key(&mut app, KeyCode::Char('n'));
        assert_eq!(
            app.exec.take(),
            Some(vec!["gen".into(), "--dry-run".into()])
        );

        // Enter: confirm first; `n` cancels, `y` queues the command.
        handle_key(&mut app, KeyCode::Char('j'));
        handle_key(&mut app, KeyCode::Enter);
        assert!(screen(&mut app).contains("Confirm"));
        handle_key(&mut app, KeyCode::Char('n'));
        assert!(app.exec.is_none());
        handle_key(&mut app, KeyCode::Enter);
        handle_key(&mut app, KeyCode::Char('y'));
        assert_eq!(app.exec.take(), Some(vec!["install".into()]));

        handle_key(&mut app, KeyCode::Char('K'));
        assert!(app.hover.as_ref().is_some_and(|h| h.title == "dot install"));
    }

    #[test]
    fn install_single_and_marked_packages() {
        let mut app = App::new(&repo_root(), Some("sardonyx".into()));
        handle_key(&mut app, KeyCode::Char('3'));
        let group = app
            .commands
            .iter()
            .position(|c| c.args == ["install", "--only", "cargo_cli"])
            .unwrap();
        app.command_state.select(Some(group));

        // cargo_cli: a group for every OS (scoop groups are hidden off Windows).
        // `l` lists the packages; Enter on one installs only that package.
        handle_key(&mut app, KeyCode::Char('l'));
        let first = app.commands[group + 1].clone();
        assert_eq!(first.pkg.as_deref(), Some("eza"));
        handle_key(&mut app, KeyCode::Char('j'));
        handle_key(&mut app, KeyCode::Enter);
        handle_key(&mut app, KeyCode::Char('y'));
        assert_eq!(
            app.exec.take().unwrap(),
            [
                "install",
                "--only",
                "cargo_cli",
                "--package",
                "cargo_cli:eza"
            ]
        );

        // Space marks (and moves down); `i` installs the marked ones.
        handle_key(&mut app, KeyCode::Char(' '));
        handle_key(&mut app, KeyCode::Char(' '));
        assert!(screen(&mut app).contains("[x]"));
        handle_key(&mut app, KeyCode::Char('i'));
        handle_key(&mut app, KeyCode::Char('y'));
        assert_eq!(
            app.exec.take().unwrap(),
            [
                "install",
                "--only",
                "cargo_cli",
                "--package",
                "cargo_cli:eza,cargo_cli:choose"
            ]
        );
        assert!(app.marked.is_empty(), "cleared after running");

        // `h` on a package collapses its group and selects the group row.
        app.command_state.select(Some(group + 2));
        handle_key(&mut app, KeyCode::Char('h'));
        assert_eq!(app.command_state.selected(), Some(group));
        assert!(app.commands.iter().all(|c| c.pkg.is_none()));
    }

    #[test]
    fn vim_motions_and_hover() {
        let mut app = App::new(&repo_root(), Some("sardonyx".into()));
        let last = app.links.len() - 1;

        handle_key(&mut app, KeyCode::Char('G'));
        assert_eq!(app.link_state.selected(), Some(last));
        handle_key(&mut app, KeyCode::Char('g'));
        handle_key(&mut app, KeyCode::Char('j')); // `g` then `j`: not `gg`
        assert_eq!(app.link_state.selected(), Some(last));
        handle_key(&mut app, KeyCode::Char('g'));
        handle_key(&mut app, KeyCode::Char('g'));
        assert_eq!(app.link_state.selected(), Some(0));

        // K shows the full, untruncated paths; any key closes it.
        handle_key(&mut app, KeyCode::Char('K'));
        let hover = app.hover.clone().expect("hover");
        let first = &app.links[0];
        assert!(
            hover
                .lines
                .iter()
                .any(|l| l.contains(&first.dst.display().to_string()))
        );
        assert!(screen(&mut app).contains("any key: close"));
        handle_key(&mut app, KeyCode::Char('x'));
        assert!(app.hover.is_none() && !app.quit, "closing key is swallowed");

        // Profiles: l focuses the values; K shows the value and its layer.
        handle_key(&mut app, KeyCode::Char('2'));
        handle_key(&mut app, KeyCode::Char('l'));
        handle_key(&mut app, KeyCode::Char('G'));
        assert_eq!(app.origin_state.selected(), Some(app.origins.len() - 1));
        handle_key(&mut app, KeyCode::Char('K'));
        let hover = app.hover.clone().expect("value hover");
        assert!(
            hover.lines.iter().any(|l| l.starts_with("from:")),
            "{hover:?}"
        );
        handle_key(&mut app, KeyCode::Esc);
        assert!(!app.quit, "Esc only closed the hover");
        handle_key(&mut app, KeyCode::Char('h'));
        handle_key(&mut app, KeyCode::Char('K'));
        assert!(
            app.hover
                .as_ref()
                .is_some_and(|h| h.title.starts_with("profile"))
        );
    }
}
