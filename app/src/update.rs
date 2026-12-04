//! Help › Check for Updates: compares this copy's version with the newest
//! build the website offers (its downloads.json, which the GitHub build
//! publishes with every release) and points to the right installer.

use serde_json::Value;

/// Where the website lists the newest build. CHECKEN_UPDATE_URL points
/// elsewhere (for checks).
pub const FEED: &str = "https://checken.org/downloads.json";
pub const SITE: &str = "https://checken.org/";

/// This copy's version.
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The newest build the website offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Latest {
    pub version: String,
    /// The installer for this kind of computer, or the downloads page.
    pub download: String,
}

/// Reads the website's list of downloads (through the system's curl).
pub fn latest() -> Result<Latest, String> {
    let feed = std::env::var("CHECKEN_UPDATE_URL").unwrap_or_else(|_| FEED.to_string());
    let curl = if cfg!(target_os = "macos") { "/usr/bin/curl" } else if cfg!(windows) { "curl.exe" } else { "curl" };
    let mut command = std::process::Command::new(curl);
    command.args(["-q", "-sS", "-L", "--fail", "--max-time", "20", &feed]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // no console window
    }
    let out = command.output().map_err(|e| format!("Couldn't start curl ({e})."))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Couldn't reach checken.org ({why})."));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| "checken.org's list of downloads couldn't be read.".to_string())?;
    parse(&v, &feed)
}

fn parse(v: &Value, feed: &str) -> Result<Latest, String> {
    let version = v.get("version").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or("checken.org didn't say which version is newest.")?;
    // The installer for this kind of computer, relative to the list's address.
    let key = if cfg!(target_os = "macos") { "mac" } else if cfg!(windows) { "windows" } else { "" };
    let base = feed.rsplit_once('/').map(|(b, _)| format!("{b}/")).unwrap_or_else(|| SITE.to_string());
    let download = v
        .get("files")
        .and_then(|f| f.get(key))
        .and_then(|f| f.get("file"))
        .and_then(Value::as_str)
        .map(|file| format!("{base}{file}"))
        .unwrap_or_else(|| format!("{base}#download"));
    Ok(Latest { version: version.to_string(), download })
}

/// Whether version `a` is newer than `b` ("0.1.12" > "0.1.9"; a tag like
/// "1.0.0-beta" counts as its numbers).
pub fn is_newer(a: &str, b: &str) -> bool {
    let nums = |s: &str| -> Vec<u64> { s.split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (x, y) = (nums(a), nums(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q {
            return p > q;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.1.12", "0.1.9"));
        assert!(is_newer("0.2.0", "0.1.57"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.1.11", "0.1.11"));
        assert!(!is_newer("0.1.10", "0.1.11"));
    }

    /// Against the real website (run with --ignored).
    #[test]
    #[ignore]
    fn reads_the_live_website() {
        let l = latest().unwrap();
        assert!(l.version.split('.').count() >= 3, "{l:?}");
        assert!(l.download.starts_with("https://checken.org/"), "{l:?}");
        println!("newest published: {} at {}", l.version, l.download);
    }

    #[test]
    fn the_download_is_for_this_computer() {
        let v: Value = serde_json::json!({
            "version": "0.1.11",
            "files": {"mac": {"file": "downloads/Checken-mac.dmg"}, "windows": {"file": "downloads/Checken-Setup-windows.exe"}}
        });
        let l = parse(&v, "https://checken.org/downloads.json").unwrap();
        assert_eq!(l.version, "0.1.11");
        let want = if cfg!(target_os = "macos") {
            "https://checken.org/downloads/Checken-mac.dmg"
        } else if cfg!(windows) {
            "https://checken.org/downloads/Checken-Setup-windows.exe"
        } else {
            "https://checken.org/#download"
        };
        assert_eq!(l.download, want);
    }
}
