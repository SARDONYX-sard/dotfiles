//! Runner for `[clean]` (`dot clean`), `[upgrade]` (`dot upgrade`) and the
//! groups of `dot install`.
//!
//! Entries with a `sudo ...` command run last, after a single elevation:
//! - unix: `sudo -v` once, then the entries (sudo's credential cache).
//! - Windows: one UAC prompt for an elevated PowerShell that runs all of them
//!   (`sudo` stripped); its output is logged and shown here afterwards. Windows'
//!   own sudo.exe is not used: in its default "new window" mode it returns
//!   neither output nor exit status. Already elevated: run in place.

use std::process::Command;

use anyhow::{Context as _, Result, bail};
use dot_core::tools::Task;
use indexmap::IndexMap;

pub struct Opts {
    pub only: Vec<String>,
    pub skip: Vec<String>,
    pub dry_run: bool,
}

/// Run selected tasks in file order, those needing `sudo` last. Failures are
/// reported at the end.
pub fn run(tasks: &IndexMap<String, Task>, opts: &Opts) -> Result<()> {
    for name in opts.only.iter().chain(&opts.skip) {
        if !tasks.contains_key(name) {
            let known = tasks.keys().cloned().collect::<Vec<_>>().join(", ");
            bail!("unknown entry `{name}` (known: {known})");
        }
    }

    let mut plain = Vec::new();
    let mut elevated = Vec::new();
    for (name, task) in tasks {
        let selected =
            (opts.only.is_empty() || opts.only.contains(name)) && !opts.skip.contains(name);
        if !selected || !task.applies_here() {
            continue;
        }
        if let Some(req) = task
            .requires()
            .filter(|r| !dot_core::path::requirement_met(r))
        {
            println!("- {name}: skipped ({req} not found)");
            continue;
        }
        if let Some(other) = task.unless().filter(|u| dot_core::path::requirement_met(u)) {
            println!("- {name}: skipped ({other} is installed)");
            continue;
        }
        if task.cmds().iter().any(|c| is_sudo(c)) {
            elevated.push((name, task));
        } else {
            plain.push((name, task));
        }
    }

    let mut failed = Vec::new();
    for (name, task) in plain {
        if !run_task(name, task, opts.dry_run)? {
            failed.push(name.clone());
        }
    }
    if !elevated.is_empty() {
        let names: Vec<&str> = elevated.iter().map(|(n, _)| n.as_str()).collect();
        println!(
            "\x1b[33m==> needs sudo (one prompt): {}\x1b[0m",
            names.join(", ")
        );
        failed.extend(run_elevated(&elevated, opts.dry_run)?);
    }

    if failed.is_empty() {
        println!(
            "\x1b[32mdone{}\x1b[0m",
            if opts.dry_run { " (dry run)" } else { "" }
        );
        Ok(())
    } else {
        failed.dedup();
        bail!("failed: {}", failed.join(", "))
    }
}

/// Whether this process runs as administrator (always true off Windows; the
/// commands there use `sudo` themselves).
pub fn is_elevated() -> bool {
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

fn is_sudo(cmdline: &str) -> bool {
    cmdline.split_whitespace().next() == Some("sudo")
}

/// `cmdline` without a leading `sudo`.
fn strip_sudo(cmdline: &str) -> &str {
    let trimmed = cmdline.trim_start();
    match trimmed.strip_prefix("sudo") {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => cmdline,
    }
}

/// Run one task here: its commands (stop at the first failure), then its paths.
/// `Ok(false)` = failed (already reported).
fn run_task(name: &str, task: &Task, dry_run: bool) -> Result<bool> {
    println!("\x1b[32m==> {name}\x1b[0m");
    for cmd in task.cmds() {
        println!("    $ {cmd}");
        if dry_run {
            continue;
        }
        // Here a `sudo` command is either unix sudo or, on Windows, already elevated.
        let line = if cfg!(windows) { strip_sudo(cmd) } else { cmd };
        if let Err(e) = run_cmd(line) {
            eprintln!("    \x1b[31merror: {e:#}\x1b[0m");
            return Ok(false);
        }
    }
    remove_paths(task, dry_run)
}

/// `paths` of a task. `Ok(false)` = a removal failed (already reported).
fn remove_paths(task: &Task, dry_run: bool) -> Result<bool> {
    let mut ok = true;
    for p in task.paths() {
        let path = dot_core::path::expand(p)?;
        if !path.exists() {
            continue;
        }
        println!("    rm -r {}", path.display());
        if !dry_run && let Err(e) = std::fs::remove_dir_all(&path) {
            eprintln!("    \x1b[31merror: {}: {e}\x1b[0m", path.display());
            ok = false;
        }
    }
    Ok(ok)
}

/// Run the `sudo` tasks after one elevation; returns the names that failed.
fn run_elevated(tasks: &[(&String, &Task)], dry_run: bool) -> Result<Vec<String>> {
    let names = || tasks.iter().map(|(n, _)| n.to_string()).collect::<Vec<_>>();
    if dry_run || is_elevated() && cfg!(windows) {
        let mut failed = Vec::new();
        for (name, task) in tasks {
            if !run_task(name, task, dry_run)? {
                failed.push(name.to_string());
            }
        }
        return Ok(failed);
    }

    #[cfg(windows)]
    {
        windows_elevated(tasks).or_else(|e| {
            eprintln!("    \x1b[31merror: {e:#}\x1b[0m");
            Ok(names())
        })
    }
    #[cfg(not(windows))]
    {
        // Ask for the password once; the commands below reuse sudo's cache.
        if let Err(e) = run_cmd("sudo -v") {
            eprintln!("    \x1b[31merror: {e:#}\x1b[0m");
            return Ok(names());
        }
        let mut failed = Vec::new();
        for (name, task) in tasks {
            if !run_task(name, task, false)? {
                failed.push(name.to_string());
            }
        }
        Ok(failed)
    }
}

/// One UAC prompt: an elevated PowerShell runs every task (commands without
/// `sudo`, stopping a task at its first failure), shows and logs the output.
#[cfg(windows)]
fn windows_elevated(tasks: &[(&String, &Task)]) -> Result<Vec<String>> {
    let dir = std::env::temp_dir().join(format!("dot-elevated-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let result = (|| {
        let log = dir.join("output.log");
        let failed_file = dir.join("failed.txt");
        let script = elevated_script(tasks, &log, &failed_file)?;
        let script_path = dir.join("run.ps1");
        // BOM: Windows PowerShell 5.1 reads BOM-less scripts as the ANSI code page.
        std::fs::write(&script_path, format!("\u{feff}{script}"))?;

        let launcher = format!(
            "$p = Start-Process -FilePath powershell -Verb RunAs -Wait -PassThru \
             -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',{}; exit $p.ExitCode",
            // Start-Process joins the arguments with spaces: quote the path itself.
            ps_quote(&format!("\"{}\"", script_path.display()))
        );
        let status = Command::new(which::which("powershell")?)
            .args(["-NoProfile", "-Command", &launcher])
            .status()?;
        if !status.success() && !log.exists() {
            bail!("elevation failed or was cancelled ({status})");
        }
        print!("{}", read_utf8(&log));
        let mut failed: Vec<String> = read_utf8(&failed_file)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        for (name, task) in tasks {
            if !failed.iter().any(|f| f == name.as_str()) && !remove_paths(task, false)? {
                failed.push(name.to_string());
            }
        }
        Ok(failed)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// PowerShell for [`windows_elevated`]. Programs are resolved here (the
/// elevated process gets the registry PATH, not this shell's).
#[cfg(windows)]
fn elevated_script(
    tasks: &[(&String, &Task)],
    log: &std::path::Path,
    failed_file: &std::path::Path,
) -> Result<String> {
    let mut s = String::from("$ErrorActionPreference = 'Continue'\n& {\n");
    for (name, task) in tasks {
        s += &format!(
            "Write-Output {}\n$ok = $true\n",
            ps_quote(&format!("==> {name}"))
        );
        for cmd in task.cmds() {
            let line = strip_sudo(cmd);
            let mut parts = line.split_whitespace();
            let prog = parts.next().context("empty command")?;
            let Ok(path) = which::which(prog) else {
                s += &format!(
                    "if ($ok) {{ Write-Output {}; $ok = $false }}\n",
                    ps_quote(&format!("    error: {prog} not found"))
                );
                continue;
            };
            let args: Vec<String> = parts.map(ps_quote).collect();
            s += &format!(
                "if ($ok) {{ Write-Output {echo}; $global:LASTEXITCODE = 0; & {prog} {args}; \
                 if ($LASTEXITCODE) {{ Write-Output \"    error: exit status $LASTEXITCODE\"; $ok = $false }} }}\n",
                echo = ps_quote(&format!("    $ {cmd}")),
                prog = ps_quote(&path.to_string_lossy()),
                args = args.join(" "),
            );
        }
        s += &format!(
            "if (-not $ok) {{ Add-Content -LiteralPath {} -Value {} -Encoding UTF8 }}\n",
            ps_quote(&failed_file.to_string_lossy()),
            ps_quote(name)
        );
    }
    // Shown live in the elevated window, written as UTF-8 at the end (Windows
    // PowerShell's `Tee-Object -FilePath` would write UTF-16).
    s += &format!(
        "}} *>&1 | Tee-Object -Variable lines\n$lines | Out-File -LiteralPath {} -Encoding UTF8\n",
        ps_quote(&log.to_string_lossy())
    );
    Ok(s)
}

/// A file Windows PowerShell wrote as UTF-8 (BOM dropped); empty if missing.
#[cfg(windows)]
fn read_utf8(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    text.trim_start_matches('\u{feff}').to_string()
}

/// PowerShell single-quoted literal.
#[cfg(windows)]
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Run a whitespace-separated command, resolving the program through PATH
/// (so Windows `npm.cmd`, `scoop.cmd` etc. work).
fn run_cmd(cmdline: &str) -> Result<()> {
    let mut parts = cmdline.split_whitespace();
    let prog = parts.next().context("empty command")?;
    let prog = which::which(prog).with_context(|| format!("{prog} not found"))?;
    let status = Command::new(&prog).args(parts).status()?;
    if !status.success() {
        bail!("exit status {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sudo_prefix() {
        assert!(is_sudo("sudo apt update"));
        assert!(!is_sudo("sudoku"));
        assert!(!is_sudo("apt update"));
        assert_eq!(strip_sudo("sudo scoop update -g *"), "scoop update -g *");
        assert_eq!(strip_sudo("sudoku x"), "sudoku x");
        assert_eq!(strip_sudo("apt"), "apt");
    }

    #[cfg(windows)]
    #[test]
    fn quoting() {
        assert_eq!(ps_quote("it's"), "'it''s'");
    }

    /// The script the elevated PowerShell runs (here without elevation): output is
    /// logged, a failing command stops its task and records it, others still run.
    #[cfg(windows)]
    #[test]
    fn elevated_script_runs_and_records_failures() {
        let task = |cmds: &[&str]| {
            toml::from_str::<Task>(&format!(
                "cmd = [{}]",
                cmds.iter()
                    .map(|c| format!("{c:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
            .unwrap()
        };
        let ok_name = "it's ok".to_string();
        let bad_name = "bad".to_string();
        let ok = task(&["sudo cmd /c echo hello"]);
        let bad = task(&["sudo cmd /c exit 3", "sudo cmd /c echo unreachable"]);
        let tasks = [(&ok_name, &ok), (&bad_name, &bad)];

        let dir = std::env::temp_dir().join(format!("dot-elevated-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (log, failed) = (dir.join("output.log"), dir.join("failed.txt"));
        let script = dir.join("run.ps1");
        let text = elevated_script(&tasks, &log, &failed).unwrap();
        std::fs::write(&script, format!("\u{feff}{text}")).unwrap();
        let status = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .output()
            .unwrap()
            .status;

        let (log, failed) = (read_utf8(&log), read_utf8(&failed));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(status.success(), "{log}");
        assert!(
            log.contains("==> it's ok") && log.contains("hello"),
            "{log}"
        );
        assert!(log.contains("error: exit status 3"), "{log}");
        assert!(!log.contains("unreachable"), "{log}");
        assert_eq!(failed.trim(), "bad");
    }
}
