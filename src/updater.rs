//! Automatic new-version checker & self-updater against GitHub Releases (`King4s/monadspace`).
//!
//! - Uses `curl` (zero extra TLS/HTTP binary bloat, respects OS CA store & proxies)
//! - Caches result in `~/.cache/monadspace/update-check.json` (throttled to once per 24h)
//! - Captures GitHub Release changelog (`body`) for the interactive update popup
//! - Remembers dismissed versions in `~/.cache/monadspace/dismissed-version.txt`
//! - `run_self_update()` runs the official SHA-256-verified `install-curl.sh` installer

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API_URL: &str = "https://api.github.com/repos/King4s/monadspace/releases/latest";
#[allow(dead_code)]
pub const INSTALL_CURL_URL: &str =
    "https://raw.githubusercontent.com/King4s/monadspace/main/install-curl.sh";
#[allow(dead_code)]
pub const INSTALL_PS1_URL: &str =
    "https://raw.githubusercontent.com/King4s/monadspace/main/install.ps1";
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    #[serde(default)]
    pub package_url: String,
    #[serde(default)]
    pub changelog: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedCheck {
    checked_at_unix: u64,
    latest_version: String,
    release_url: String,
    #[serde(default)]
    package_url: String,
    #[serde(default)]
    changelog: String,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_dir() -> PathBuf {
    let base = dirs::cache_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("monadspace")
}

fn cache_path() -> PathBuf {
    cache_dir().join("update-check.json")
}

fn dismissed_path() -> PathBuf {
    cache_dir().join("dismissed-version.txt")
}

pub fn is_version_dismissed(ver: &str) -> bool {
    fs::read_to_string(dismissed_path())
        .map(|s| s.trim() == ver.trim())
        .unwrap_or(false)
}

pub fn dismiss_version(ver: &str) {
    let dir = cache_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dismissed_path(), ver.trim());
}

pub fn parse_calver(raw: &str) -> Option<(u64, u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let (core, rev) = match cleaned.split_once('-') {
        Some((c, r)) => (c, r.parse::<u64>().unwrap_or(0)),
        None => (cleaned.split('+').next().unwrap_or(cleaned), 0),
    };
    let mut parts = core.split('.');
    let y = parts.next()?.parse::<u64>().ok()?;
    let m = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let d = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((y, m, d, rev))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_calver(latest), parse_calver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn read_cache() -> Option<CachedCheck> {
    let text = fs::read_to_string(cache_path()).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_cache(entry: &CachedCheck) {
    let path = cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(entry) {
        let _ = fs::write(path, text);
    }
}

fn fetch_latest_from_github() -> Option<CachedCheck> {
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "6",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: monadspace/{CURRENT_VERSION}"),
            RELEASES_API_URL,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let json: Value = serde_json::from_slice(&out.stdout).ok()?;
    let tag = json.get("tag_name")?.as_str()?.trim().to_string();
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/King4s/monadspace/releases/latest")
        .to_string();
    let changelog = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let package_url = json
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|a| {
                let name = a.get("name")?.as_str()?;
                if name.ends_with(".tar.gz") {
                    a.get("browser_download_url")?.as_str().map(str::to_string)
                } else {
                    None
                }
            })
        })
        .unwrap_or_default();

    let entry = CachedCheck {
        checked_at_unix: now_unix(),
        latest_version: tag.trim_start_matches('v').to_string(),
        release_url: html_url,
        package_url,
        changelog,
    };
    write_cache(&entry);
    Some(entry)
}

/// Checks for a newer release (respecting the 24h cache unless `force = true`).
/// Returns `Some(UpdateInfo)` ONLY when a strictly newer version exists.
pub fn check_for_update(force: bool) -> (Option<UpdateInfo>, String) {
    // Allow testing the update popup cleanly via MONADSPACE_SIMULATE_UPDATE=1
    if env::var("MONADSPACE_SIMULATE_UPDATE").map(|v| v == "1").unwrap_or(false) {
        let sim = UpdateInfo {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: "2026.1220.0900".to_string(),
            release_url: "https://github.com/King4s/monadspace/releases/latest".to_string(),
            package_url: INSTALL_CURL_URL.to_string(),
            changelog: "## What's New in v2026.1220.0900\n\n- Interactive update popup with inline changelog preview\n- Universal 1-line curl auto-detect installer (SHA-256 verified)\n- Adaptive OS Theme Engine (Glass / Native / Minimal)\n- 3+ physical monitor greedyView & Plasma 5/6 support".to_string(),
        };
        return (Some(sim.clone()), sim.latest_version);
    }

    let now = now_unix();
    let cached = if !force {
        read_cache().filter(|c| now.saturating_sub(c.checked_at_unix) < CHECK_INTERVAL_SECS)
    } else {
        None
    };

    let entry = match cached.or_else(fetch_latest_from_github) {
        Some(e) => e,
        None => return (None, String::new()),
    };

    let latest = entry.latest_version.clone();
    if is_newer(&latest, CURRENT_VERSION) {
        (
            Some(UpdateInfo {
                current_version: CURRENT_VERSION.to_string(),
                latest_version: latest.clone(),
                release_url: entry.release_url,
                package_url: entry.package_url,
                changelog: entry.changelog,
            }),
            latest,
        )
    } else {
        (None, latest)
    }
}

/// Runs the official SHA-256-verified installer to update MonadSpace in-place.
pub fn run_self_update() -> Result<String> {
    #[cfg(target_os = "windows")]
    let out = {
        let cmd = format!("irm {} | iex", INSTALL_PS1_URL);
        Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &cmd])
            .output()?
    };
    #[cfg(not(target_os = "windows"))]
    let out = {
        let cmd = format!("curl -fsSL {} | bash", INSTALL_CURL_URL);
        Command::new("bash").args(["-c", &cmd]).output()?
    };
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !out.status.success() {
        bail!("Update failed (exit {:?}):\n{}\n{}", out.status.code(), stdout, stderr);
    }
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calver_comparison_works() {
        assert!(is_newer("v2026.1219.1600", "2026.1219.1515"));
        assert!(is_newer("2026.1220.905", "2026.1219.2359"));
        assert!(is_newer("2027.101.0", "2026.1231.2359"));
        assert!(!is_newer("v2026.1219.1515", "2026.1219.1515"));
        assert!(!is_newer("2026.1219.1400", "2026.1219.1515"));
        assert!(is_newer("2026.1219.1515", "1.2.0"));
    }
}
