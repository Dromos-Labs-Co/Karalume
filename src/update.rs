//! Updates from GitHub Releases.
//!
//! When Karalume opens, and every few hours after, it asks GitHub for the
//! latest release. When it's newer than this build, Karalume asks the user
//! whether to update; nothing is ever installed without a yes:
//!
//! * Installed copies download the release's setup in the background and
//!   check it against the release's `SHA256SUMS.txt`. If the user chooses
//!   "Update", it runs silently and Karalume restarts on the new version.
//! * Portable copies offer to open the new version's page: there's nothing
//!   to install over.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use sha2::{Digest, Sha256};

const LATEST: &str = "https://api.github.com/repos/Dromos-Labs-Co/Karalume/releases/latest";
const FIRST_CHECK: Duration = Duration::from_secs(2);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// A newer setup is downloaded and verified.
    Ready { version: String, setup: PathBuf },
    /// A newer version exists but this copy can't install it (portable).
    Available { version: String, page: String },
}

pub struct Updater {
    rx: Receiver<Update>,
    pub found: Option<Update>,
    launched: bool,
}

impl Updater {
    /// Starts checking in the background. For testing, `KARALUME_PRETEND_VERSION`
    /// makes this build act as an older one and `KARALUME_PRETEND_INSTALLED`
    /// as an installed copy.
    pub fn start(ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let current = std::env::var("KARALUME_PRETEND_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string());
        std::thread::Builder::new()
            .name("updates".into())
            .spawn(move || {
                std::thread::sleep(FIRST_CHECK);
                loop {
                    match check(&current) {
                        Ok(Some(found)) => {
                            let _ = tx.send(found);
                            ctx.request_repaint();
                            return; // One find per session is enough.
                        }
                        Ok(None) => {}
                        Err(e) => eprintln!("update check: {e}"),
                    }
                    std::thread::sleep(EVERY);
                }
            })
            .ok();
        Self { rx, found: None, launched: false }
    }

    /// Call each frame; returns the find the first time it arrives.
    pub fn poll(&mut self) -> Option<&Update> {
        let new = self.rx.try_recv().ok()?;
        self.found = Some(new);
        self.found.as_ref()
    }

    /// Runs the downloaded setup silently once this process has exited (only
    /// when the user has chosen to update). With `relaunch`, the setup opens
    /// Karalume again when it's done.
    pub fn install(&mut self, relaunch: bool) -> bool {
        let Some(Update::Ready { setup, .. }) = &self.found else { return false };
        if self.launched {
            return true;
        }
        self.launched = run_setup(setup, relaunch);
        self.launched
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(concat!("Karalume/", env!("CARGO_PKG_VERSION"), " (desktop lyrics app)"))
        .build()
        .into()
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn check(current: &str) -> Result<Option<Update>, String> {
    let agent = agent();
    let release: Release = agent
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    let version = release.tag_name.trim_start_matches('v').to_string();
    if !newer(&version, current) {
        return Ok(None);
    }
    if !installed() {
        return Ok(Some(Update::Available { version, page: release.html_url }));
    }

    let setup = release.assets.iter().find(|a| a.name.ends_with("-setup.exe")).ok_or("release has no setup")?;
    let sums = release.assets.iter().find(|a| a.name == "SHA256SUMS.txt").ok_or("release has no SHA256SUMS.txt")?;
    let sums = agent.get(&sums.browser_download_url).call().map_err(|e| e.to_string())?.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let want = expected_hash(&sums, &setup.name).ok_or("setup missing from SHA256SUMS.txt")?;

    let dir = std::env::temp_dir().join("Karalume-update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(&setup.name);
    if sha256_file(&path).as_deref() != Some(want.as_str()) {
        let tmp = dir.join(format!("{}.part", setup.name));
        let mut body = agent.get(&setup.browser_download_url).call().map_err(|e| e.to_string())?;
        let mut reader = body.body_mut().with_config().limit(200 * 1024 * 1024).reader();
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
        drop(file);
        if sha256_file(&tmp).as_deref() != Some(want.as_str()) {
            let _ = std::fs::remove_file(&tmp);
            return Err("downloaded setup failed its checksum".into());
        }
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    }
    Ok(Some(Update::Ready { version, setup: path }))
}

/// Is `latest` a higher version than `current`? Compares major.minor.patch.
pub fn newer(latest: &str, current: &str) -> bool {
    fn parts(v: &str) -> [u64; 3] {
        let core = v.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or("");
        let mut out = [0; 3];
        for (slot, p) in out.iter_mut().zip(core.split('.')) {
            *slot = p.parse().unwrap_or(0);
        }
        out
    }
    parts(latest) > parts(current)
}

/// The hash `sha256sum`-style text gives for `name`.
fn expected_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let file = it.next()?.trim_start_matches('*');
        (file == name && hash.len() == 64).then(|| hash.to_ascii_lowercase())
    })
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Installed by the setup (its uninstaller sits next to the exe), not portable.
pub fn installed() -> bool {
    // Testing hook: treat this copy as installed (with KARALUME_PRETEND_VERSION).
    if std::env::var_os("KARALUME_PRETEND_INSTALLED").is_some() {
        return true;
    }
    if crate::paths::portable_dir().is_some() {
        return false;
    }
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("unins000.exe").is_file())).unwrap_or(false)
}

/// Starts a hidden helper that waits for Karalume to exit, then runs the
/// setup silently. Setup updates the installed copy in place.
fn run_setup(setup: &Path, relaunch: bool) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let quoted = setup.to_string_lossy().replace('\'', "''");
        let args = format!("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS{}", if relaunch { " /RELAUNCH=1" } else { "" });
        let script = format!(
            "Wait-Process -Id {} -Timeout 30 -ErrorAction SilentlyContinue; Start-Process -FilePath '{quoted}' -ArgumentList '{args}'",
            std::process::id()
        );
        let ps = std::env::var_os("SystemRoot")
            .map(|r| PathBuf::from(r).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
            .unwrap_or_else(|| PathBuf::from("powershell.exe"));
        std::process::Command::new(ps)
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (setup, relaunch);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("0.3.0", "0.2.0"));
        assert!(newer("v1.0.0", "0.9.9"));
        assert!(newer("0.2.10", "0.2.9"));
        assert!(!newer("0.2.0", "0.2.0"));
        assert!(!newer("0.1.9", "0.2.0"));
        assert!(!newer("0.3.0-beta", "0.3.0"));
    }

    #[test]
    fn sums() {
        let h = "a".repeat(64);
        let text = format!("{h}  Karalume-v0.3.0-setup.exe\r\n{}  Karalume-v0.3.0-portable.zip\n", "b".repeat(64));
        assert_eq!(expected_hash(&text, "Karalume-v0.3.0-setup.exe"), Some(h));
        assert_eq!(expected_hash(&text, "other.exe"), None);
    }
}
