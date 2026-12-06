//! `dot self update` (like `rustup self update`): replace this executable with
//! the latest GitHub release. Same archive + `SHA256SUMS` as bootstrap/install.*.
//!
//! `$DOT_REPO` (owner/repo, for forks) and `$DOT_RELEASE_URL` (download base
//! URL: mirrors, testing) work as in bootstrap. Downloads and unpacking use the
//! system `curl` and `tar` (both ship with Windows 10+).

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

const DEFAULT_REPO: &str = "SARDONYX-sard/dotfiles";
const EXE: &str = if cfg!(windows) { "dot.exe" } else { "dot" };

/// Release target triple of this build (see .github/workflows/release.yml).
fn target() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("linux", "x86_64") => "x86_64-unknown-linux-musl",
        ("linux", "aarch64") => "aarch64-unknown-linux-musl",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        (os, arch) => bail!("no release build for {os}-{arch}"),
    })
}

/// Windows' own tool (System32), not e.g. Git for Windows' GNU tar, which
/// cannot unpack .zip.
fn system_tool(name: &str) -> Result<PathBuf> {
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        let p = Path::new(&root)
            .join("System32")
            .join(format!("{name}.exe"));
        if p.is_file() {
            return Ok(p);
        }
    }
    which::which(name).with_context(|| format!("`{name}` not found in PATH"))
}

/// `curl` with HTTPS only, unless `$DOT_RELEASE_URL` was set explicitly.
fn curl(args: &[&str]) -> Result<String> {
    let proto = if std::env::var_os("DOT_RELEASE_URL").is_some() {
        "=https,http"
    } else {
        "=https"
    };
    let out = Command::new(system_tool("curl")?)
        .args(["-fsSL", "--proto", proto, "--tlsv1.2"])
        .args(args)
        .output()?;
    if !out.status.success() {
        bail!(
            "curl {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `x.y.z` of the latest release, from the redirect of `releases/latest`.
fn latest_version(repo: &str) -> Result<String> {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let url = curl(&[
        "-I",
        "-o",
        null,
        "-w",
        "%{url_effective}",
        &format!("https://github.com/{repo}/releases/latest"),
    ])?;
    let tag = url.rsplit('/').next().unwrap_or_default();
    match tag.strip_prefix('v') {
        Some(v) if !v.is_empty() => Ok(v.to_string()),
        _ => bail!("no release found for {repo} (got {url})"),
    }
}

fn parse_version(v: &str) -> Vec<u64> {
    v.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Hash of `asset` in a `SHA256SUMS` file (`<hash>  <file>` or `<hash> *<file>`).
fn expected_hash(sums: &str, asset: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim_start();
        (name.strip_prefix('*').unwrap_or(name) == asset).then(|| hash.to_ascii_lowercase())
    })
}

/// Swap `new` in for the running `exe`.
fn replace_exe(exe: &Path, new: &Path) -> Result<()> {
    let dir = exe.parent().context("executable has no parent directory")?;
    if cfg!(windows) {
        // A running .exe cannot be overwritten, but it can be renamed.
        let old = dir.join(format!("{EXE}.old"));
        let _ = std::fs::remove_file(&old);
        std::fs::rename(exe, &old).with_context(|| format!("renaming {}", exe.display()))?;
        if let Err(e) = std::fs::copy(new, exe) {
            let _ = std::fs::rename(&old, exe);
            return Err(e).with_context(|| format!("writing {}", exe.display()));
        }
    } else {
        // Copy next to it, then rename over it (atomic; keeps running processes intact).
        let tmp = dir.join(format!(".{EXE}.new"));
        std::fs::copy(new, &tmp).with_context(|| format!("writing {}", tmp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&tmp, exe).with_context(|| format!("replacing {}", exe.display()))?;
    }
    Ok(())
}

pub fn update(dry_run: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    let exe = dot_core::path::canonical(&exe);
    let dir = exe.parent().context("executable has no parent directory")?;
    // Left behind by the previous update (could not be deleted while running).
    let _ = std::fs::remove_file(dir.join(format!("{EXE}.old")));

    let repo = std::env::var("DOT_REPO").unwrap_or_else(|_| DEFAULT_REPO.to_string());
    let cargo_bin =
        dirs::home_dir().map(|h| dot_core::path::canonical(&h.join(".cargo").join("bin")));
    if cargo_bin.as_deref() == Some(dir) {
        bail!(
            "{} was installed by cargo; update it with:\n  cargo install --locked --git https://github.com/{repo} dot_cli",
            exe.display()
        );
    }

    let current = env!("CARGO_PKG_VERSION");
    let base = match std::env::var("DOT_RELEASE_URL") {
        Ok(url) => {
            println!("dot {current}: downloading from {url}");
            url
        }
        Err(_) => {
            let latest = latest_version(&repo)?;
            if parse_version(&latest) <= parse_version(current) {
                println!("dot {current} is up to date");
                return Ok(());
            }
            println!("dot {current} -> {latest}");
            format!("https://github.com/{repo}/releases/download/v{latest}")
        }
    };

    let target = target()?;
    let asset = if cfg!(windows) {
        format!("dot-{target}.zip")
    } else {
        format!("dot-{target}.tar.gz")
    };
    if dry_run {
        println!("would replace {} with {base}/{asset}", exe.display());
        return Ok(());
    }

    let tmp = std::env::temp_dir().join(format!("dot-update-{}", std::process::id()));
    std::fs::create_dir_all(&tmp)?;
    let result = (|| {
        let archive = tmp.join(&asset);
        let archive_s = archive.to_string_lossy();
        curl(&["-o", &archive_s, &format!("{base}/{asset}")])?;
        let sums = curl(&[&format!("{base}/SHA256SUMS")])?;

        let expected = expected_hash(&sums, &asset)
            .with_context(|| format!("{asset} is not listed in SHA256SUMS"))?;
        let actual: String = Sha256::digest(std::fs::read(&archive)?)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if actual != expected {
            bail!("SHA256 mismatch for {asset}");
        }

        let status = Command::new(system_tool("tar")?)
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&tmp)
            .status()?;
        if !status.success() {
            bail!("unpacking {asset} failed: {status}");
        }
        replace_exe(&exe, &tmp.join(format!("dot-{target}")).join(EXE))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result?;
    println!("updated {}", exe.display());

    // A release install's dots/ is a plain copy: only a git clone can be updated.
    let root = std::env::var_os("DOT_ROOT")
        .map(PathBuf::from)
        .or_else(dot_core::state::saved_root);
    if let Some(root) = root.filter(|r| !r.join(".git").exists()) {
        let r = root.display();
        println!(
            "note: {r}/dots is not a git clone and stays at the old release. To track it with git:\n  \
             git -C \"{r}\" init && git -C \"{r}\" remote add origin https://github.com/{repo} && \
             git -C \"{r}\" fetch origin && git -C \"{r}\" reset origin/main"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        let sums = "AB12  dot-x.zip\ncd34 *dot-y.tar.gz\n";
        assert_eq!(expected_hash(sums, "dot-x.zip").as_deref(), Some("ab12"));
        assert_eq!(expected_hash(sums, "dot-y.tar.gz").as_deref(), Some("cd34"));
        assert_eq!(expected_hash(sums, "dot-z.zip"), None);
    }

    #[test]
    fn versions() {
        assert!(parse_version("0.1.10") > parse_version("0.1.9"));
        assert!(parse_version("0.2.0") > parse_version("0.1.9"));
        assert!(parse_version("0.1.1") <= parse_version("0.1.1"));
    }
}
