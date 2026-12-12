//! New-version check against the public releases on GitHub.
use serde_json::Value;

/// Where NIGTUBE's installers are published.
pub const RELEASES: &str = "https://github.com/ThrashVoid/NIGTUBE-Downloads/releases/latest";
const LATEST_API: &str = "https://api.github.com/repos/ThrashVoid/NIGTUBE-Downloads/releases/latest";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: (u32, u32, u32),
    pub download: String,
    pub page: String,
}

impl Release {
    pub fn label(&self) -> String {
        format!("{}.{}.{}", self.version.0, self.version.1, self.version.2)
    }
}

/// The first "major.minor.patch" in the text, e.g. "NIGTUBE 4.3.0" → (4, 3, 0).
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_digit() && bytes[i - 1] != b'.') {
            let rest = &text[i..];
            let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
            let parts: Vec<&str> = rest[..end].trim_end_matches('.').split('.').collect();
            if parts.len() == 3 {
                if let (Ok(a), Ok(b), Ok(c)) = (parts[0].parse(), parts[1].parse(), parts[2].parse()) {
                    return Some((a, b, c));
                }
            }
            i += end.max(1);
        } else {
            i += 1;
        }
    }
    None
}

/// This build's version.
pub fn current() -> (u32, u32, u32) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

/// Reads the release's version from its title, tag or notes (in that order), and its installer.
/// Releases that name no version are ignored, so a build is never nagged by mistake.
pub fn parse_release(v: &Value) -> Option<Release> {
    // Date-style tags such as "build-2026.12.12" are not versions.
    let version = ["name", "tag_name", "body"].iter().find_map(|k| v[*k].as_str().and_then(parse_version).filter(|v| v.0 < 1000))?;
    let page = v["html_url"].as_str().unwrap_or(RELEASES).to_owned();
    let download = v["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("Setup.exe"))))
        .and_then(|a| a["browser_download_url"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| page.clone());
    Some(Release { version, download, page })
}

/// The latest release, if it is newer than this build.
#[cfg(feature = "desktop")]
pub fn check() -> Result<Option<Release>, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("NIGTUBE/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client.get(LATEST_API).header("Accept", "application/vnd.github+json").send().map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("GitHub answered HTTP {}", response.status().as_u16()));
    }
    let value: Value = response.json().map_err(|e| e.to_string())?;
    Ok(parse_release(&value).filter(|r| r.version > current()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn finds_versions_in_titles_and_notes() {
        assert_eq!(parse_version("NIGTUBE 4.3.0"), Some((4, 3, 0)));
        assert_eq!(parse_version("v10.0.12 (build-2026.12.12)"), Some((10, 0, 12)));
        assert_eq!(parse_version("build-2026.12.12"), Some((2026, 12, 12)));
        assert_eq!(parse_version("no version here 4.3"), None);
    }
    #[test]
    fn release_prefers_the_title_and_the_setup_asset() {
        let v = json!({"name": "NIGTUBE 4.3.0", "tag_name": "build-2026.12.20", "html_url": "https://example.com/r",
            "assets": [{"name": "notes.txt", "browser_download_url": "x"}, {"name": "NIGTUBE-Setup.exe", "browser_download_url": "https://example.com/setup"}]});
        let r = parse_release(&v).unwrap();
        assert_eq!(r.version, (4, 3, 0));
        assert_eq!(r.download, "https://example.com/setup");
        assert!(parse_release(&json!({"name": "Setup", "tag_name": "latest"})).is_none());
        assert!(parse_release(&json!({"name": "NIGTUBE", "tag_name": "build-2026.12.12"})).is_none(), "dates are not versions");
    }
}
