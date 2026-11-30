//! Rust segment: shown only inside a Cargo project.
//!
//! Version source, in order:
//! 1. `rust-toolchain.toml` / `rust-toolchain` `channel` in an ancestor dir
//! 2. `rustc -V`, cached per toolchain in `~/.cache/dot/rustc-version`.
//!
//! The toolchain is resolved like rustup does (`RUSTUP_TOOLCHAIN`, then a
//! directory override in `settings.toml`, then `default_toolchain`). A cached
//! version is valid while `$RUSTUP_HOME/update-hashes/<toolchain>` is unchanged:
//! `rustup update` rewrites that file, but not `settings.toml`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

pub fn toolchain(cwd: &Path) -> Option<String> {
    let project = cwd.ancestors().find(|d| d.join("Cargo.toml").is_file())?;
    for dir in project.ancestors() {
        if let Some(ch) = read_channel(&dir.join("rust-toolchain.toml"))
            .or_else(|| read_channel(&dir.join("rust-toolchain")))
        {
            return Some(ch);
        }
    }
    cached_rustc_version(cwd)
}

fn read_channel(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    // Legacy `rust-toolchain` may be just the channel name.
    if !text.contains('=') {
        return Some(text.trim().to_string()).filter(|s| !s.is_empty());
    }
    text.lines().find_map(|l| {
        let v = l
            .trim()
            .strip_prefix("channel")?
            .trim_start()
            .strip_prefix('=')?;
        Some(v.trim().trim_matches('"').to_string())
    })
}

fn cached_rustc_version(cwd: &Path) -> Option<String> {
    let home = dirs::home_dir()?;
    let cache = home.join(".cache").join("dot").join("rustc-version");
    let rustup = std::env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".rustup"));
    let key = cache_key(&rustup, cwd);

    // One `<key>\t<version>` line per toolchain.
    let text = std::fs::read_to_string(&cache).unwrap_or_default();
    if let Some(v) = text.lines().find_map(|l| {
        l.split_once('\t')
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| v)
    }) {
        return Some(v.trim().to_string());
    }

    let out = Command::new("rustc")
        .arg("-V")
        .current_dir(cwd)
        .output()
        .ok()?;
    // "rustc 1.100.0 (0ef1bc386 2026-11-09)"
    let ver = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .nth(1)?
        .to_string();
    let toolchain = key.split_once(':').map_or(key.as_str(), |(t, _)| t);
    let mut lines: Vec<&str> = text
        .lines()
        // Drop this toolchain's stale entry and the old single-entry format.
        .filter(|l| {
            l.split_once('\t')
                .is_some_and(|(k, _)| k.split_once(':').map(|(t, _)| t) != Some(toolchain))
        })
        .collect();
    let entry = format!("{key}\t{ver}");
    lines.push(&entry);
    if let Some(dir) = cache.parent() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&cache, lines.join("\n") + "\n");
    }
    Some(ver)
}

/// `<toolchain>:<update hash>`; falls back to the mtime of `settings.toml` when
/// the toolchain has no update hash (custom/linked toolchains).
fn cache_key(rustup: &Path, cwd: &Path) -> String {
    let settings_path = rustup.join("settings.toml");
    let settings = Settings::parse(&std::fs::read_to_string(&settings_path).unwrap_or_default());
    let toolchain = std::env::var("RUSTUP_TOOLCHAIN")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| settings.override_for(cwd))
        .or_else(|| settings.default_toolchain.clone())
        .unwrap_or_else(|| "default".into());

    let hashes = rustup.join("update-hashes");
    let mut names = vec![toolchain.clone()];
    if let Some(host) = &settings.default_host_triple {
        names.push(format!("{toolchain}-{host}")); // `stable` -> `stable-<host>`
    }
    let hash = names
        .iter()
        .find_map(|n| std::fs::read_to_string(hashes.join(n)).ok())
        .map(|h| h.trim().to_string())
        .unwrap_or_else(|| format!("mtime{}", mtime_key(&settings_path)));
    format!("{toolchain}:{hash}")
}

/// The parts of rustup's `settings.toml` that pick a toolchain.
#[derive(Debug, Default)]
struct Settings {
    default_toolchain: Option<String>,
    default_host_triple: Option<String>,
    /// `(directory, toolchain)`
    overrides: Vec<(String, String)>,
}

impl Settings {
    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        let mut section = "";
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (unquote(k.trim()), unquote(v.trim()));
            match (section, k.as_str()) {
                ("", "default_toolchain") => s.default_toolchain = Some(v),
                ("", "default_host_triple") => s.default_host_triple = Some(v),
                ("overrides", _) => s.overrides.push((k, v)),
                _ => {}
            }
        }
        s
    }

    /// Toolchain of the nearest overridden ancestor of `cwd`.
    fn override_for(&self, cwd: &Path) -> Option<String> {
        if self.overrides.is_empty() {
            return None;
        }
        let cwd = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
        cwd.ancestors().find_map(|dir| {
            let dir = normalize(&dir.to_string_lossy());
            self.overrides
                .iter()
                .find(|(p, _)| normalize(p) == dir)
                .map(|(_, t)| t.clone())
        })
    }
}

/// TOML `'literal'` / `"basic"` string (only `\\` and `\"` escapes) or a bare key.
fn unquote(s: &str) -> String {
    if let Some(inner) = s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.to_string()
    } else if let Some(inner) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.replace("\\\\", "\\").replace("\\\"", "\"")
    } else {
        s.to_string()
    }
}

/// Comparable path: no `\\?\` prefix or trailing separator; case-insensitive on Windows.
fn normalize(p: &str) -> String {
    let p = p.strip_prefix(r"\\?\").unwrap_or(p);
    let p = p.trim_end_matches(['/', '\\']);
    if cfg!(windows) {
        p.replace('/', "\\").to_lowercase()
    } else {
        p.to_string()
    }
}

fn mtime_key(path: &Path) -> String {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or_else(|| "none".into(), |d| d.as_nanos().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_settings_and_resolves_toolchain_by_update_hash() {
        let tmp = std::env::temp_dir().join(format!("dot-rustup-{}", std::process::id()));
        let project = tmp.join("proj");
        let sub = project.join("src");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(tmp.join("update-hashes")).unwrap();
        let project_c = std::fs::canonicalize(&project).unwrap();
        std::fs::write(
            tmp.join("settings.toml"),
            format!(
                "version = \"12\"\ndefault_host_triple = \"x86_64-test\"\ndefault_toolchain = \"stable\"\n\n[overrides]\n'{}' = \"nightly-x86_64-test\"\n",
                project_c.display()
            ),
        )
        .unwrap();
        std::fs::write(tmp.join("update-hashes").join("stable-x86_64-test"), "aaa").unwrap();
        std::fs::write(tmp.join("update-hashes").join("nightly-x86_64-test"), "bbb").unwrap();

        // SAFETY: tests in this crate do not read RUSTUP_TOOLCHAIN concurrently.
        unsafe { std::env::remove_var("RUSTUP_TOOLCHAIN") };
        assert_eq!(cache_key(&tmp, &tmp), "stable:aaa", "default + host triple");
        assert_eq!(
            cache_key(&tmp, &sub),
            "nightly-x86_64-test:bbb",
            "override of ancestor"
        );

        // `rustup update` rewrites the hash -> new key.
        std::fs::write(tmp.join("update-hashes").join("stable-x86_64-test"), "ccc").unwrap();
        assert_eq!(cache_key(&tmp, &tmp), "stable:ccc");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn unquotes_toml_strings() {
        assert_eq!(unquote(r"'\\?\D:\a'"), r"\\?\D:\a");
        assert_eq!(unquote(r#""C:\\a\\b""#), r"C:\a\b");
        assert_eq!(unquote("bare"), "bare");
    }
}
