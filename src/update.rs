//! Update check: asks the GitHub API for the releases at most once a day (in a background
//! thread) and remembers the newest normal release and the newest pre-release. Nothing is
//! downloaded or installed – the plugin only shows a link to the release page.

use std::cmp::Ordering;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config::UpdateMode;

const API_URL: &str = "https://api.github.com/repos/Der-Tino/MIDI-ArtNet-Bridge-Plugin/releases?per_page=30";
const CACHE_FILE: &str = "update-check.txt";
const MAX_AGE: u64 = 24 * 3600;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub tag: String,
    pub url: String,
}

#[derive(Clone, Debug, Default)]
pub struct Latest {
    /// newest normal release
    pub stable: Option<Release>,
    /// newest release including pre-releases
    pub beta: Option<Release>,
    /// unix seconds of the check
    pub checked: u64,
}

impl Latest {
    /// The newer release for this channel, if there is one
    pub fn available(&self, mode: UpdateMode) -> Option<&Release> {
        let r = match mode {
            UpdateMode::Off => return None,
            UpdateMode::Stable => self.stable.as_ref(),
            UpdateMode::Beta => self.beta.as_ref(),
        }?;
        (compare(&r.tag, CURRENT) == Ordering::Greater).then_some(r)
    }
}

/// State shared between the GUI and the check thread
#[derive(Default)]
pub struct UpdateState {
    pub latest: Mutex<Option<Latest>>,
    pub error: Mutex<Option<String>>,
    pub running: AtomicBool,
    /// cache read / automatic check started in this session
    pub started: AtomicBool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Versions: "v1.2.0-beta.2" etc.
// ---------------------------------------------------------------------------

/// (major, minor, patch, pre-release parts – empty = normal release)
fn parse(v: &str) -> (Vec<u64>, Vec<String>) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let nums = core
        .split('.')
        .map(|n| n.trim().parse::<u64>().unwrap_or(0))
        .collect();
    let pre = pre
        .map(|p| p.split('.').map(|s| s.to_lowercase()).collect())
        .unwrap_or_default();
    (nums, pre)
}

/// Semantic-version comparison (a pre-release is older than its normal release)
pub fn compare(a: &str, b: &str) -> Ordering {
    let (an, ap) = parse(a);
    let (bn, bp) = parse(b);
    for i in 0..an.len().max(bn.len()) {
        let o = an.get(i).unwrap_or(&0).cmp(bn.get(i).unwrap_or(&0));
        if o != Ordering::Equal {
            return o;
        }
    }
    match (ap.is_empty(), bp.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    for i in 0..ap.len().max(bp.len()) {
        let (x, y) = match (ap.get(i), bp.get(i)) {
            (Some(x), Some(y)) => (x, y),
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => break,
        };
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(xn), Ok(yn)) => xn.cmp(&yn),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            _ => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    Ordering::Equal
}

// ---------------------------------------------------------------------------
// Cache file in the config folder
// ---------------------------------------------------------------------------

pub fn read_cache(dir: &Path) -> Option<Latest> {
    let text = fs::read_to_string(dir.join(CACHE_FILE)).ok()?;
    let mut l = Latest::default();
    let get = |key: &str| -> Option<String> {
        text.lines()
            .find_map(|line| line.strip_prefix(key).map(|v| v.trim().to_string()))
            .filter(|v| !v.is_empty())
    };
    l.checked = get("checked =")?.parse().ok()?;
    if let (Some(tag), Some(url)) = (get("stable ="), get("stable_url =")) {
        l.stable = Some(Release { tag, url });
    }
    if let (Some(tag), Some(url)) = (get("beta ="), get("beta_url =")) {
        l.beta = Some(Release { tag, url });
    }
    Some(l)
}

fn write_cache(dir: &Path, l: &Latest) {
    let r = |o: &Option<Release>| o.clone().unwrap_or_default();
    let (s, b) = (r(&l.stable), r(&l.beta));
    let _ = fs::write(
        dir.join(CACHE_FILE),
        format!(
            "# last update check (written by the plugin)\nchecked = {}\nstable = {}\nstable_url = {}\nbeta = {}\nbeta_url = {}\n",
            l.checked, s.tag, s.url, b.tag, b.url
        ),
    );
}

pub fn is_stale(l: &Latest) -> bool {
    now_secs().saturating_sub(l.checked) >= MAX_AGE
}

// ---------------------------------------------------------------------------
// The check itself
// ---------------------------------------------------------------------------

fn fetch() -> Result<Latest, String> {
    // short timeouts: removing the plugin waits for this thread (it must not outlive the
    // plugin library), so an offline stage laptop must not hold that up for long
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(1500))
        .timeout(Duration::from_secs(3))
        .user_agent(concat!("MIDI-ArtNet-Bridge/", env!("CARGO_PKG_VERSION")))
        .build();
    let body = agent
        .get(API_URL)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let list = json.as_array().ok_or("unexpected answer from GitHub")?;

    let mut l = Latest {
        checked: now_secs(),
        ..Default::default()
    };
    for r in list {
        if r["draft"].as_bool().unwrap_or(false) {
            continue;
        }
        let (Some(tag), Some(url)) = (r["tag_name"].as_str(), r["html_url"].as_str()) else {
            continue;
        };
        let rel = Release {
            tag: tag.to_string(),
            url: url.to_string(),
        };
        let pre = r["prerelease"].as_bool().unwrap_or(false);
        let newer = |cur: &Option<Release>| cur.as_ref().map_or(true, |c| compare(tag, &c.tag) == Ordering::Greater);
        if !pre && newer(&l.stable) {
            l.stable = Some(rel.clone());
        }
        if newer(&l.beta) {
            l.beta = Some(rel);
        }
    }
    Ok(l)
}

/// Start a check in the background (does nothing if one is running)
pub fn check_in_background(state: &'static UpdateState, dir: std::path::PathBuf) {
    if state.running.swap(true, Relaxed) {
        return;
    }
    let spawned = crate::bg::spawn("dmx-bridge-update", move || {
            match fetch() {
                Ok(l) => {
                    write_cache(&dir, &l);
                    if let Ok(mut g) = state.latest.lock() {
                        *g = Some(l);
                    }
                    if let Ok(mut g) = state.error.lock() {
                        *g = None;
                    }
                }
                Err(e) => {
                    if let Ok(mut g) = state.error.lock() {
                        *g = Some(e);
                    }
                }
            }
            state.running.store(false, Relaxed);
        });
    if !spawned {
        state.running.store(false, Relaxed);
    }
}

/// One state for all plugin instances in this process
pub fn state() -> &'static UpdateState {
    static STATE: std::sync::OnceLock<UpdateState> = std::sync::OnceLock::new();
    STATE.get_or_init(UpdateState::default)
}

/// Called from the GUI: load the cache once and start the daily check if it is due
pub fn auto_check(dir: &Path, mode: UpdateMode) {
    let s = state();
    if mode == UpdateMode::Off || s.started.swap(true, Relaxed) {
        return;
    }
    let cached = read_cache(dir);
    let due = cached.as_ref().map_or(true, is_stale);
    if let Some(c) = cached {
        if let Ok(mut g) = s.latest.lock() {
            *g = Some(c);
        }
    }
    if due {
        check_in_background(s, dir.to_path_buf());
    }
}

#[cfg(test)]
mod tests {
    use super::compare;
    use std::cmp::Ordering::*;

    #[test]
    fn versions() {
        assert_eq!(compare("v1.2.0", "1.1.9"), Greater);
        assert_eq!(compare("v1.2.0", "1.2.0-beta.2"), Greater);
        assert_eq!(compare("v1.2.0-beta.10", "1.2.0-beta.2"), Greater);
        assert_eq!(compare("v1.2.0-beta.1", "1.2.0-rc.1"), Less);
        assert_eq!(compare("1.0.0", "v1.0.0"), Equal);
    }
}
