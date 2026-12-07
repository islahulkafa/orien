use serde::Deserialize;
use std::cmp::Ordering;
use std::time::Duration;

const GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/islahulkafa/orien/releases?per_page=10";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub name: String,
    pub notes: String,
    pub published_at: String,
    pub is_prerelease: bool,
    pub html_url: String,
    pub installer_url: Option<String>,
    pub portable_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate { latest_checked: Option<String> },
    UpdateAvailable(UpdateReleaseInfo),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreIdent {
    Num(u64),
    Alpha(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Alpha(_)) => Ordering::Less,
            (Self::Alpha(_), Self::Num(_)) => Ordering::Greater,
            (Self::Alpha(a), Self::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pre: Vec<PreIdent>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        let no_build = trimmed.split('+').next()?;
        let (core, pre_part) = match no_build.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (no_build, None),
        };
        let mut nums = core.split('.');
        let major = nums.next()?.parse::<u64>().ok()?;
        let minor = nums.next()?.parse::<u64>().ok()?;
        let patch = nums.next()?.parse::<u64>().ok()?;
        if nums.next().is_some() {
            return None;
        }
        let mut pre = Vec::new();
        if let Some(p) = pre_part {
            if p.is_empty() {
                return None;
            }
            for seg in p.split('.') {
                if seg.is_empty() {
                    return None;
                }
                if let Ok(n) = seg.parse::<u64>() {
                    pre.push(PreIdent::Num(n));
                } else {
                    pre.push(PreIdent::Alpha(seg.to_ascii_lowercase()));
                }
            }
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // Stable release has higher precedence than prerelease of same x.y.z
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

pub fn select_latest_release(
    current_version: &str,
    include_prereleases: bool,
    releases_json: &str,
) -> Result<UpdateCheckOutcome, String> {
    let current = SemVer::parse(current_version)
        .ok_or_else(|| format!("invalid current version: {current_version}"))?;
    let releases: Vec<GitHubRelease> =
        serde_json::from_str(releases_json).map_err(|e| format!("invalid GitHub JSON: {e}"))?;

    let mut best: Option<(SemVer, GitHubRelease)> = None;
    for rel in releases {
        if rel.draft {
            continue;
        }
        let Some(ver) = SemVer::parse(&rel.tag_name) else {
            continue;
        };
        let is_pre = rel.prerelease || ver.is_prerelease();
        if is_pre && !include_prereleases {
            continue;
        }
        if let Some((ref best_ver, _)) = best {
            if ver > *best_ver {
                best = Some((ver, rel));
            }
        } else {
            best = Some((ver, rel));
        }
    }

    let Some((best_ver, rel)) = best else {
        return Ok(UpdateCheckOutcome::UpToDate {
            latest_checked: None,
        });
    };

    let normalized = rel
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    if best_ver <= current {
        return Ok(UpdateCheckOutcome::UpToDate {
            latest_checked: Some(normalized),
        });
    }

    let mut installer_url: Option<String> = None;
    let mut portable_url: Option<String> = None;
    for asset in rel.assets {
        let lower = asset.name.to_ascii_lowercase();
        if installer_url.is_none() && lower.ends_with(".exe") {
            installer_url = Some(asset.browser_download_url);
        } else if portable_url.is_none() && lower.ends_with(".zip") {
            portable_url = Some(asset.browser_download_url);
        }
    }

    Ok(UpdateCheckOutcome::UpdateAvailable(UpdateReleaseInfo {
        version: normalized,
        tag_name: rel.tag_name,
        name: rel
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Orien {}", best_ver.major)),
        notes: rel.body.unwrap_or_default().trim().to_string(),
        published_at: rel.published_at.unwrap_or_default(),
        is_prerelease: rel.prerelease || best_ver.is_prerelease(),
        html_url: rel.html_url,
        installer_url,
        portable_url,
    }))
}

pub fn check_for_updates(current_version: &str, include_prereleases: bool) -> UpdateCheckOutcome {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into();

    let resp = match agent
        .get(GITHUB_RELEASES_URL)
        .header("User-Agent", &format!("Orien/{current_version}"))
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(r) => r,
        Err(e) => return UpdateCheckOutcome::Failed(format!("Update check failed: {e}")),
    };

    let raw = match resp.into_body().read_to_string() {
        Ok(s) => s,
        Err(e) => return UpdateCheckOutcome::Failed(format!("Failed to read response: {e}")),
    };

    match select_latest_release(current_version, include_prereleases, &raw) {
        Ok(outcome) => outcome,
        Err(e) => UpdateCheckOutcome::Failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_prereleases_correctly() {
        let a = SemVer::parse("0.0.2-beta").unwrap();
        let b = SemVer::parse("v0.0.3-beta").unwrap();
        let c = SemVer::parse("0.0.3").unwrap();
        let d = SemVer::parse("0.1.0-alpha.1").unwrap();
        let e = SemVer::parse("0.1.0-alpha.2").unwrap();
        let f = SemVer::parse("0.1.0").unwrap();
        assert!(a < b);
        assert!(b < c);
        assert!(c < d);
        assert!(d < e);
        assert!(e < f);
    }

    #[test]
    fn selects_latest_matching_channel_and_extracts_assets() {
        let json = r###"[
          {
            "tag_name": "v0.0.4-beta",
            "name": "Orien v0.0.4-beta",
            "body": "## Changes\n- Draft",
            "draft": true,
            "prerelease": true,
            "published_at": "2026-12-07T00:00:00Z",
            "html_url": "https://github.com/islahulkafa/orien/releases/tag/v0.0.4-beta",
            "assets": []
          },
          {
            "tag_name": "v0.0.3-beta",
            "name": "Orien v0.0.3-beta",
            "body": "Beta notes",
            "draft": false,
            "prerelease": true,
            "published_at": "2026-12-06T12:00:00Z",
            "html_url": "https://github.com/islahulkafa/orien/releases/tag/v0.0.3-beta",
            "assets": [
              {"name": "orien-0.0.3-beta-windows-x86_64-setup.exe", "browser_download_url": "https://example.com/setup.exe"},
              {"name": "orien-0.0.3-beta-windows-x86_64-portable.zip", "browser_download_url": "https://example.com/portable.zip"}
            ]
          },
          {
            "tag_name": "v0.0.2",
            "name": "Orien v0.0.2",
            "body": "Stable notes",
            "draft": false,
            "prerelease": false,
            "published_at": "2026-12-05T12:00:00Z",
            "html_url": "https://github.com/islahulkafa/orien/releases/tag/v0.0.2",
            "assets": []
          }
        ]"###;

        let beta_res = select_latest_release("0.0.2-beta", true, json).unwrap();
        let UpdateCheckOutcome::UpdateAvailable(info) = beta_res else {
            panic!("expected beta update available");
        };
        assert_eq!(info.version, "0.0.3-beta");
        assert!(info.is_prerelease);
        assert_eq!(
            info.installer_url.as_deref(),
            Some("https://example.com/setup.exe")
        );
        assert_eq!(
            info.portable_url.as_deref(),
            Some("https://example.com/portable.zip")
        );

        let stable_res = select_latest_release("0.0.2-beta", false, json).unwrap();
        let UpdateCheckOutcome::UpdateAvailable(stable_info) = stable_res else {
            panic!("expected stable 0.0.2 update over 0.0.2-beta");
        };
        assert_eq!(stable_info.version, "0.0.2");
        assert!(!stable_info.is_prerelease);

        let up_to_date = select_latest_release("0.0.3-beta", true, json).unwrap();
        assert_eq!(
            up_to_date,
            UpdateCheckOutcome::UpToDate {
                latest_checked: Some("0.0.3-beta".to_string())
            }
        );
    }
}
