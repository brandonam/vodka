//! Fork addition: `VODKA Play.lnk` beside vodka.exe, for Playnite and other
//! front-ends that expect the game's folder to hold the thing they start.
//!
//! The link is the same quick-play entry as the desktop shortcut
//! (`vodka-launcher.exe --play`, see `quick_play`), so it holds no settings.
//! Only its folder depends on the config: once the user creates it, every
//! config save keeps it beside the configured vodka.exe and pointing at this
//! launcher. The flag that records this is owned here, not by the UI.
use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Serialize;
use tauri::{AppHandle, Manager, async_runtime};

use crate::{
    Launcher, Reply, begin_operation,
    config::{self, Config},
    process, reply,
    shortcut::launcher_path,
};

/// The file name in the folder vodka.exe runs from. Earlier fork releases
/// used the same name, so front-ends that already point at it keep working.
pub const NAME: &str = "VODKA Play.lnk";

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Created,
    Updated,
    Removed,
    Absent,
}

/// Where the link belongs for this config: beside vodka.exe.
fn path(config: &Config) -> Result<PathBuf> {
    let exe = &config.paths.larp_exe;
    config::validate_runner_target(exe)?;
    Ok(process::runtime_dir(exe)?.join(NAME))
}

/// Writes the quick-play link at `path`, unless an identical one is already
/// there. Earlier fork links (another description) are rewritten in place.
#[cfg(windows)]
fn write(path: &Path, exe: &Path) -> Result<Outcome> {
    use crate::{platform::shortcut as platform, shortcut::Entry};
    let existed = fs::symlink_metadata(path).is_ok();
    if existed && matches!(platform::inspect(path, exe), Ok(Some(Entry::QuickPlay))) {
        return Ok(Outcome::Updated);
    }
    let dir = path.parent().context("The shortcut needs a folder")?;
    let temp = tempfile::Builder::new()
        .suffix(NAME)
        .tempfile_in(dir)
        .context("Creating a temporary shortcut")?
        .into_temp_path();
    platform::write(&temp, exe, Entry::QuickPlay).context("Writing the shortcut")?;
    temp.persist(path).context("Saving the shortcut")?;
    Ok(if existed { Outcome::Updated } else { Outcome::Created })
}

#[cfg(not(windows))]
fn write(_: &Path, _: &Path) -> Result<Outcome> {
    anyhow::bail!("The Play shortcut is only available on Windows")
}

fn remove(path: &Path) -> Result<Outcome> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Outcome::Absent),
        Err(error) => Err(error).context("Checking the shortcut"),
        Ok(meta) => {
            anyhow::ensure!(
                meta.is_file(),
                "{} is not a shortcut. Remove it manually.",
                path.display()
            );
            fs::remove_file(path).context("Removing the shortcut")?;
            Ok(Outcome::Removed)
        }
    }
}

/// Keeps a link the user created beside the saved vodka.exe. A failure must
/// never fail the save itself, so it is only logged.
pub fn refresh(app: &AppHandle, config: &Config) {
    if !cfg!(windows) || !config.launch.play_shortcut || config.paths.larp_exe.as_os_str().is_empty() {
        return;
    }
    let result = path(config)
        .and_then(|path| Ok((path, launcher_path(app)?)))
        .and_then(|(path, exe)| write(&path, &exe));
    if let Err(error) = result {
        eprintln!("could not refresh {NAME}: {error:#}");
    }
}

/// The UI never sends this flag reliably: a queued save may carry a snapshot
/// from before a create or remove. Keep whatever is on disk.
pub fn keep_saved_flag(base: &Path, config: &mut Config) {
    if let Ok(Some(saved)) = Config::read_saved(base) {
        config.launch.play_shortcut = saved.launch.play_shortcut;
    }
}

#[tauri::command]
pub async fn create_play_shortcut(app: AppHandle) -> Reply<Outcome> {
    change(app, false).await
}

#[tauri::command]
pub async fn remove_play_shortcut(app: AppHandle) -> Reply<Outcome> {
    change(app, true).await
}

async fn change(app: AppHandle, remove_link: bool) -> Reply<Outcome> {
    async_runtime::spawn_blocking(move || {
        let state = app.state::<Launcher>();
        let (_operation, _settings) =
            begin_operation(&state, "Another launcher operation is in progress")?;
        reply((|| {
            let mut config = Config::load(&state.base)?;
            let path = path(&config)?;
            let outcome = if remove_link {
                remove(&path)?
            } else {
                write(&path, &launcher_path(&app).context("Could not locate the launcher")?)?
            };
            if config.launch.play_shortcut == remove_link {
                config.launch.play_shortcut = !remove_link;
                config.save(&state.base)?;
            }
            Ok(outcome)
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Config) {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("vodka.exe");
        fs::write(&exe, b"").unwrap();
        let mut config = Config::default();
        config.paths.larp_exe = exe;
        (dir, config)
    }

    #[test]
    fn link_goes_beside_vodka_exe() {
        let (dir, config) = fixture();
        assert_eq!(path(&config).unwrap(), dir.path().join(NAME));
    }

    #[test]
    fn link_refuses_the_launcher_as_vodka_exe() {
        let (dir, mut config) = fixture();
        config.paths.larp_exe = dir.path().join("vodka-launcher.exe");
        fs::write(&config.paths.larp_exe, b"").unwrap();
        assert!(path(&config).is_err());
    }

    #[test]
    fn saves_keep_the_flag_on_disk() {
        let (dir, mut config) = fixture();
        config.launch.play_shortcut = true;
        config.save(dir.path()).unwrap();
        let mut stale = config.clone();
        stale.launch.play_shortcut = false;
        keep_saved_flag(dir.path(), &mut stale);
        assert!(stale.launch.play_shortcut);
    }

    #[test]
    fn remove_is_idempotent_and_keeps_folders() {
        let (dir, _) = fixture();
        let link = dir.path().join(NAME);
        assert_eq!(remove(&link).unwrap(), Outcome::Absent);
        fs::write(&link, b"link").unwrap();
        assert_eq!(remove(&link).unwrap(), Outcome::Removed);
        assert!(!link.exists());
        fs::create_dir(&link).unwrap();
        assert!(remove(&link).is_err());
        assert!(link.is_dir());
    }

    #[cfg(windows)]
    #[test]
    fn write_creates_a_quick_play_link_then_leaves_it_alone() {
        use crate::{platform::shortcut as platform, shortcut::Entry};
        let (dir, _) = fixture();
        let exe = dir.path().join("vodka-launcher.exe");
        fs::write(&exe, b"fixture").unwrap();
        let link = dir.path().join(NAME);
        assert_eq!(write(&link, &exe).unwrap(), Outcome::Created);
        assert!(platform::inspect(&link, &exe).unwrap() == Some(Entry::QuickPlay));
        let modified = fs::metadata(&link).unwrap().modified().unwrap();
        assert_eq!(write(&link, &exe).unwrap(), Outcome::Updated);
        assert_eq!(fs::metadata(&link).unwrap().modified().unwrap(), modified);
        // An older fork link, or anything else under our name, is replaced.
        fs::write(&link, b"stale").unwrap();
        assert_eq!(write(&link, &exe).unwrap(), Outcome::Updated);
        assert!(platform::inspect(&link, &exe).unwrap() == Some(Entry::QuickPlay));
    }
}
