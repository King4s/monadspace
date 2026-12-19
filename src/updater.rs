//! Automatic new-version checker against GitHub Releases (`King4s/monadspace`).
//!
//! - Uses `curl` (zero extra TLS/HTTP binary bloat, respects OS CA store & proxies)
//! - Caches result in `~/.cache/monadspace/update-check.json` (throttled to once per 24h)
//! - Clean semver comparison + unit tests

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API_URL: &str = "https://api.github.com/repos/King4s/monadspace/releases/latest";
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    #[serde(default)]
    pub package_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedCheck {
    checked_at_unix: u64,
    latest_version: String,
    release_url: String,
    #[serde(default)]
    package_url: String,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_path() -> PathBuf {
    let base = dirs::cache_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("monadspace").join("update-check.json")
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
    };
    write_cache(&entry);
    Some(entry)
}

/// Checks for a newer release (respecting the 24h cache unless `force = true`).
/// Returns `Some(UpdateInfo)` ONLY when a strictly newer version exists.
pub fn check_for_update(force: bool) -> (Option<UpdateInfo>, String) {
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
            }),
            latest,
        )
    } else {
        (None, latest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calver_comparison_works() {
        // YYYY.MMDD.HHMM (date + time)
        assert!(is_newer("v2026.1219.1600", "2026.1219.1515"));
        assert!(is_newer("2026.1220.905", "2026.1219.2359"));
        assert!(is_newer("2027.101.0", "2026.1231.2359"));
        assert!(!is_newer("v2026.1219.1515", "2026.1219.1515"));
        assert!(!is_newer("2026.1219.1400", "2026.1219.1515"));
        assert!(is_newer("2026.1219.1515", "1.2.0"));
    }
}
