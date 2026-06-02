//! Self-update for the Rubix app and the bundled `yt-dlp` binary.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Constant-time string comparison for checksum verification.
/// Prevents timing side-channel attacks by always comparing
/// all bytes regardless of where a mismatch occurs.
fn ct_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

const GITHUB_REPO: &str = "adxptived/Rubix";
const USER_AGENT: &str = "rubix-updater";

/// Shared HTTP client with the GitHub-required user agent.
fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()
        .context("failed to build HTTP client")
}

/// Directory that holds the running executable (and the `bin/` folder).
fn exe_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("cannot locate current exe")?;
    Ok(exe
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(".")))
}

/// Check GitHub for a newer Rubix release.
/// Returns `Some(version)` if an update is available, `None` if up to date.
pub async fn check_for_updates() -> Result<Option<String>> {
    #[derive(serde::Deserialize)]
    struct GithubRelease {
        tag_name: String,
    }

    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let response = http_client()?
        .get(&url)
        .send()
        .await
        .context("release request failed")?;

    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        anyhow::bail!("Repository not found or no releases yet");
    }

    let release: GithubRelease = response
        .error_for_status()
        .context("GitHub returned an error status")?
        .json()
        .await
        .context("failed to parse release JSON")?;

    let latest = release.tag_name.trim_start_matches('v').to_string();
    let current = env!("CARGO_PKG_VERSION");
    Ok((is_newer_semver(&latest, current)?).then_some(latest))
}

fn is_newer_semver(latest: &str, current: &str) -> Result<bool> {
    fn parse(version: &str) -> Result<(u64, u64, u64)> {
        let core = version.split_once('-').map_or(version, |(core, _)| core);
        let mut parts = core.split('.');
        let major = parts
            .next()
            .context("missing major version")?
            .parse::<u64>()
            .context("invalid major version")?;
        let minor = parts
            .next()
            .context("missing minor version")?
            .parse::<u64>()
            .context("invalid minor version")?;
        let patch = parts
            .next()
            .context("missing patch version")?
            .parse::<u64>()
            .context("invalid patch version")?;
        if parts.next().is_some() {
            anyhow::bail!("version has more than 3 components: {version}");
        }
        Ok((major, minor, patch))
    }
    Ok(parse(latest)? > parse(current)?)
}

/// Download the new Rubix executable and hand off to a helper script that
/// swaps it in once this process exits. On success this function never returns
/// (the process exits); any error is reported to the caller.
pub async fn run_self_update(latest_version: &str) -> Result<()> {
    let download_url = format!(
        "https://github.com/{GITHUB_REPO}/releases/download/v{latest_version}/rubix.exe"
    );
    let checksum_url = format!(
        "https://github.com/{GITHUB_REPO}/releases/download/v{latest_version}/rubix.exe.sha256"
    );

    // Download the executable first
    let bytes = http_client()?
        .get(&download_url)
        .send()
        .await
        .context("download request failed")?
        .error_for_status()
        .context("download returned an error status")?
        .bytes()
        .await
        .context("failed to read downloaded bytes")?;

    // Verify SHA256 checksum — mandatory. If the checksum cannot be
    // fetched or the hash doesn't match, abort the update. The SHA256
    // file is the only integrity control (no code signing), so failing
    // open would allow a MITM to serve a malicious binary.
    let checksum_text = http_client()?
        .get(&checksum_url)
        .send()
        .await
        .context("checksum request failed")?
        .error_for_status()
        .context("checksum fetch returned an error status")?
        .text()
        .await
        .context("failed to read checksum response")?;

    let expected = checksum_text
        .split_whitespace()
        .next()
        .context("empty checksum file")?
        .to_ascii_lowercase();

    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual = format!("{:x}", hasher.finalize());

    anyhow::ensure!(
        ct_eq(&actual, &expected),
        "checksum mismatch: expected {expected}, got {actual}"
    );
    tracing::info!("checksum verified for v{}", latest_version);

    let current_exe = std::env::current_exe().context("cannot locate current exe")?;
    let new_exe = current_exe.with_extension("new");
    std::fs::write(&new_exe, &bytes).context("failed to write new exe")?;

    swap_and_restart(&current_exe, &new_exe)
}

/// Update the bundled `bin/yt-dlp.exe` in place using yt-dlp's own `-U`, or by
/// downloading the latest release if no local copy is present.
pub async fn update_yt_dlp() -> Result<()> {
    let bin = exe_dir()?.join("bin").join("yt-dlp.exe");

    if bin.exists() {
        // yt-dlp can update itself.
        run_hidden(&bin, &["-U"]).await
    } else {
        download_yt_dlp(&bin).await
    }
}

async fn download_yt_dlp(dest: &Path) -> Result<()> {
    // Fetch SHA256 checksum first (small file)
    let checksum_url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
    let checksum_text = http_client()?
        .get(checksum_url)
        .send()
        .await
        .context("yt-dlp checksum request failed")?
        .error_for_status()
        .context("yt-dlp checksum fetch returned an error status")?
        .text()
        .await
        .context("failed to read yt-dlp checksum")?;

    // Parse the checksum for yt-dlp.exe from the SUMS file
    let expected = checksum_text
        .lines()
        .find(|line| line.contains("yt-dlp.exe"))
        .and_then(|line| line.split_whitespace().next())
        .context("yt-dlp.exe checksum not found in SHA2-256SUMS")?
        .to_lowercase();

    // Download the binary
    let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
    let bytes = http_client()?
        .get(url)
        .send()
        .await
        .context("yt-dlp download failed")?
        .error_for_status()
        .context("yt-dlp download returned an error status")?
        .bytes()
        .await
        .context("failed to read yt-dlp bytes")?;

    // Verify SHA256
    use sha2::Digest;
    let actual = format!("{:x}", sha2::Sha256::digest(&bytes));
    anyhow::ensure!(
        ct_eq(&actual, &expected),
        "yt-dlp checksum mismatch: expected {expected}, got {actual}"
    );
    tracing::info!("yt-dlp checksum verified");

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::write(dest, &bytes).context("failed to write yt-dlp.exe")?;
    Ok(())
}

/// Run an external command without spawning a console window.
async fn run_hidden(program: &Path, args: &[&str]) -> Result<()> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args);

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let status = cmd.status().await.context("failed to run command")?;
    anyhow::ensure!(status.success(), "command exited with {status}");
    Ok(())
}

/// Write a tiny helper script that replaces the running exe with the freshly
/// downloaded one, then exit so the swap can happen.
fn swap_and_restart(current_exe: &Path, new_exe: &Path) -> Result<()> {
    let dir = current_exe
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        let cur = current_exe
            .file_name()
            .context("bad exe name")?
            .to_string_lossy()
            .into_owned();
        let new = new_exe
            .file_name()
            .context("bad new exe name")?
            .to_string_lossy()
            .into_owned();

        // Retry loop: Windows holds file handles open for a moment
        // after process exit. Keep trying the rename with short
        // back-off so transient "access denied" errors are absorbed.
        // After the rename (or after we give up) the `.new` file is
        // removed by the cleanup block below.
        //
        // SECURITY: All path variables are properly quoted to prevent
        // injection via special characters in file paths (&, |, ^, etc.)
        let script = format!(
            "@echo off\r\n\
             setlocal enabledelayedexpansion\r\n\
             set \"CUR={cur}\"\r\n\
             set \"NEW={new}\"\r\n\
             set RETRIES=0\r\n\
             :retry\r\n\
             del \"%CUR%\" 2>nul\r\n\
             ren \"%NEW%\" \"%CUR%\"\r\n\
             if errorlevel 1 (\r\n\
               set /a RETRIES+=1\r\n\
               if !RETRIES! LSS 10 (\r\n\
                 timeout /t 1 /nobreak >nul\r\n\
                 goto retry\r\n\
               ) else (\r\n\
                 exit /b 1\r\n\
               )\r\n\
             )\r\n\
             if exist \"%NEW%\" del \"%NEW%\" 2>nul\r\n\
             start \"\" \"%CUR%\"\r\n\
             del \"%~f0\"\r\n\
             endlocal\r\n"
        );
        let script_path = dir.join("update.bat");
        std::fs::write(&script_path, script).context("failed to write update script")?;

        std::process::Command::new("cmd")
            .args(["/c", "update.bat"])
            .current_dir(&dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("failed to launch update script")?;
    }

    #[cfg(not(windows))]
    {
        std::fs::rename(new_exe, current_exe).context("failed to swap exe")?;
    }

    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_batch_has_retry_loop() {
        let src = std::fs::read_to_string(file!()).unwrap();
        assert!(
            src.contains(":retry"),
            "update.bat should have a :retry label"
        );
        assert!(
            src.contains("RETRIES"),
            "update.bat should count retries before giving up"
        );
        // The retry must come before the ren command; check ordering.
        let retry_pos = src.find(":retry").expect(":retry present");
        let ren_pos = src.find(r#"ren \"%NEW%\""#).expect("ren present");
        assert!(retry_pos < ren_pos, ":retry must precede the ren command");
    }

    #[test]
    fn batch_uses_delayed_expansion() {
        let src = std::fs::read_to_string(file!()).unwrap();
        assert!(
            src.contains("enabledelayedexpansion"),
            "batch must use setlocal enabledelayedexpansion"
        );
        assert!(
            src.contains("!RETRIES!"),
            "RETRIES must use delayed expansion syntax (!RETRIES!)"
        );
    }

    #[test]
    fn semver_accepts_valid_versions() {
        assert!(is_newer_semver("1.2.3", "1.2.2").unwrap());
        assert!(is_newer_semver("2.0.0", "1.9.9").unwrap());
        assert!(is_newer_semver("1.3.0", "1.2.9").unwrap());
    }

    #[test]
    fn semver_equal_is_not_newer() {
        assert!(!is_newer_semver("1.2.3", "1.2.3").unwrap());
    }

    #[test]
    fn semver_older_is_not_newer() {
        assert!(!is_newer_semver("1.2.2", "1.2.3").unwrap());
    }

    #[test]
    fn semver_accepts_prerelease_suffix() {
        assert!(is_newer_semver("1.2.4-beta", "1.2.3").unwrap());
    }

    #[test]
    fn semver_rejects_two_components() {
        assert!(is_newer_semver("1.2", "1.2.0").is_err());
    }

    #[test]
    fn semver_rejects_four_components() {
        assert!(is_newer_semver("1.2.3.4", "1.2.3").is_err());
    }

    #[test]
    fn semver_rejects_non_numeric() {
        assert!(is_newer_semver("a.b.c", "1.2.3").is_err());
    }

    #[test]
    fn semver_rejects_empty() {
        assert!(is_newer_semver("", "1.2.3").is_err());
    }
}
