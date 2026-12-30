//! New versions of Grev, from its releases on GitHub: reading the list of them, and fetching,
//! checking and running an installer.
//!
//! When any of that is done, and what is said of it, is `grev_app::Updates`'s. Nothing here is asked
//! for before the person has said yes to it.

use std::fs;
use std::path::Path;
use std::pin::pin;
use std::time::Duration;

use grev_app::api::UpdatesView;
use grev_app::{AppError, Moment, Release, Releases, Updates, Version, number_of, paced};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_updater::{Error as Fault, Update, Updater, UpdaterExt};

use crate::{Desk, Reply, away, log, refusal};

/// The event sent to every window when there is something new to show about new versions.
const UPDATES_CHANGED: &str = "updates-changed";

/// The event sent to every window as a new version is fetched: how many kilobytes have come.
const UPDATE_PROGRESS: &str = "update-progress";

/// How long GitHub has to answer, and how long it may say nothing in the middle of a file.
const PATIENCE: Duration = Duration::from_secs(30);

/// How often it is seen whether fetching is to end.
const GLANCE: Duration = Duration::from_millis(100);

/// How long after the start the list is read, if it may be and is due; and how often it is seen
/// after that whether it is.
const SOON: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(60 * 60);

/// Grev's releases on GitHub. Where they are, and the key that they are checked against, is in
/// `tauri.conf.json`.
pub struct OnGitHub<R: Runtime>(pub AppHandle<R>);

impl<R: Runtime> OnGitHub<R> {
    fn updater(&self) -> Result<Updater, Fault> {
        self.0
            .updater_builder()
            // This is for the list alone, from beginning to end. An installer may take as long as it
            // needs, if only something comes in time.
            .timeout(PATIENCE)
            .configure_client(|client| {
                client
                    .user_agent("Grev")
                    .connect_timeout(PATIENCE)
                    .read_timeout(PATIENCE)
            })
            // The windows would be hidden here. An installer that Windows does not run would then
            // leave the person with nothing.
            .on_before_exit(|| {})
            .build()
    }

    /// A version as it was offered, to be fetched or run.
    fn offered(&self, release: &Release) -> Result<Update, AppError> {
        self.updater()
            .and_then(|updater| updater.restore_update(release.list.clone()))
            .map_err(|fault| meaning(&fault))?
            .ok_or_else(|| meaning(&Fault::ReleaseNotFound))
    }
}

impl<R: Runtime> Releases for OnGitHub<R> {
    fn look(&self) -> Result<Option<Release>, AppError> {
        let updater = self.updater().map_err(|fault| meaning(&fault))?;
        let found = tauri::async_runtime::block_on(updater.check());
        Ok(found
            .map_err(|fault| meaning(&fault))?
            .map(|update| Release {
                version: update.version,
                came_out: update.raw_json["pub_date"].as_str().map(str::to_owned),
                notes: update.body.unwrap_or_default(),
                list: update.raw_json,
            }))
    }

    fn fetch(
        &self,
        release: &Release,
        went: &mut dyn FnMut(u32, u32),
        go_on: &dyn Fn() -> Result<(), AppError>,
    ) -> Result<Vec<u8>, AppError> {
        let update = self.offered(release)?;
        let mut come = 0;
        let fetching = update.download(
            |more, all| {
                come += more as u64;
                went(kilobytes(come), kilobytes(all.unwrap_or(0)));
            },
            || {},
        );
        tauri::async_runtime::block_on(async {
            let mut fetching = pin!(fetching);
            loop {
                match tokio::time::timeout(GLANCE, &mut fetching).await {
                    Ok(fetched) => return fetched.map_err(|fault| meaning(&fault)),
                    Err(_) => go_on()?,
                }
            }
        })
    }

    fn install(&self, release: &Release, installer: &[u8]) -> AppError {
        match self
            .offered(release)
            .map(|update| update.install(installer))
        {
            Err(error) => error,
            Ok(Err(fault)) => meaning(&fault),
            // Only another system than Windows goes on after this.
            Ok(Ok(())) => AppError::UpdateNotStarted { why: String::new() },
        }
    }
}

/// What a fault of the plugin's means for the person.
fn meaning(fault: &Fault) -> AppError {
    let unreachable = |reason| AppError::UpdateUnreachable {
        reason,
        number: number_of(fault),
    };
    match fault {
        // Somebody answered, but with something else than a list.
        Fault::Reqwest(error) if error.is_decode() => unreachable(AppError::NO_FILE),
        Fault::Reqwest(_) => unreachable(AppError::OFFLINE),
        Fault::Io(error) => AppError::UpdateNotStarted {
            why: error.to_string(),
        },
        Fault::Minisign(_)
        | Fault::Base64(_)
        | Fault::SignatureUtf8(_)
        | Fault::SignedVersionMismatch { .. }
        | Fault::MissingSignedVersion
        | Fault::InvalidUpdaterFormat => AppError::UpdateRefused,
        _ => unreachable(AppError::NO_FILE),
    }
}

/// Bytes as whole kilobytes, rounded up.
fn kilobytes(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX)
}

impl Desk {
    /// Does something with what is known of new versions, and answers what is known then. None
    /// where there are none to look for, as in tests of the desk.
    fn with_updates(
        &self,
        work: impl FnOnce(&Updates, &Moment) -> Result<(), AppError>,
    ) -> Reply<Option<UpdatesView>> {
        let Some(updates) = &self.updates else {
            return Ok(None);
        };
        let now = Moment::now();
        work(updates, &now).map_err(refusal)?;
        Ok(Some(updates.view(&now)))
    }

    /// Fetches the version that is offered and installs it, which ends this program. It answers
    /// only if [`Updates::stop`] ended it, or why it could not be done. The book is open again then.
    pub(crate) fn install_update(&self, went: &mut dyn FnMut(u32, u32)) -> Reply<()> {
        let Some(updates) = &self.updates else {
            return Ok(());
        };
        self.open.nothing_goes_on().map_err(refusal)?;
        match updates.fetch(went) {
            Err(AppError::Stopped) => return Ok(()),
            fetched => fetched.map_err(refusal)?,
        }
        // Something may have begun while it came.
        self.open.nothing_goes_on().map_err(refusal)?;
        if let Some(offer) = updates.view(&Moment::now()).offer {
            let version = Version::parse(&offer.version).map(Into::into);
            log::note("update.installing", version.as_slice());
        }
        self.stop_watching();
        self.open.close_to_end();
        let error = updates.install();
        // The book is still the one that is opened next time.
        self.reopen_last();
        Err(refusal(error))
    }
}

/// Reads the list, if it may be and is due, and tells every window what came of it.
fn tend(windows: &AppHandle) {
    let desk = windows.state::<Desk>();
    let Some(updates) = &desk.updates else {
        return;
    };
    let now = Moment::now();
    match updates.tend(&now) {
        Ok(true) => {
            let found = updates.view(&now).offer;
            let version = found.and_then(|offer| Version::parse(&offer.version));
            log::note("update.looked", version.map(Into::into).as_slice());
            let _ = windows.emit(UPDATES_CHANGED, ());
        }
        Ok(false) => {}
        // Nobody asked just now, so nobody is told. It is tried again.
        Err(error) => log::note("failed", &error.words()),
    }
}

/// Looks for new versions for as long as the app is open, once it may.
pub(crate) fn tend_every_hour(windows: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(SOON);
        clear_installers(&std::env::temp_dir(), &windows.package_info().name);
        loop {
            tend(&windows);
            std::thread::sleep(EVERY);
        }
    });
}

/// Clears away the installers of earlier updates in the folder for temporary files, as nothing else
/// does. Each lies in a folder of its own, such as `Grev-0.2.0-updater-x7Ab2c`.
fn clear_installers(temporary: &Path, app: &str) {
    let Ok(folders) = fs::read_dir(temporary) else {
        return;
    };
    for folder in folders.flatten() {
        let name = folder.file_name();
        let version = name
            .to_str()
            .and_then(|name| name.strip_prefix(app)?.strip_prefix('-'))
            .and_then(|rest| Some(rest.split_once("-updater-")?.0));
        if let Some(version) = version
            && Version::parse(version).is_some()
        {
            // One that still runs stays until the next time, and so does anything else in there.
            let _ = fs::remove_file(folder.path().join(format!("{app}-{version}-installer.exe")));
            let _ = fs::remove_dir(folder.path());
        }
    }
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

/// What is known of new versions, and whether Grev may look for them. This asks nobody.
#[tauri::command]
pub(crate) async fn updates(app: AppHandle) -> Reply<Option<UpdatesView>> {
    away(app, |_, desk| desk.with_updates(|_, _| Ok(()))).await
}

/// Keeps whether Grev may look for new versions by itself. With a yes it looks at once, and the
/// windows hear what came of it.
#[tauri::command]
pub(crate) async fn allow_updates(app: AppHandle, allowed: bool) -> Reply<Option<UpdatesView>> {
    let windows = app.clone();
    let view = away(app, move |_, desk| {
        desk.with_updates(|updates, _| updates.allow(allowed))
    })
    .await?;
    if allowed {
        std::thread::spawn(move || tend(&windows));
    }
    Ok(view)
}

/// Looks for a new version now, whether or not Grev may do so by itself.
#[tauri::command]
pub(crate) async fn look_for_update(app: AppHandle) -> Reply<Option<UpdatesView>> {
    away(app, |_, desk| {
        desk.with_updates(|updates, now| updates.look(now))
    })
    .await
}

/// Says no more of the version that is offered until tomorrow.
#[tauri::command]
pub(crate) async fn put_off_update(app: AppHandle) -> Reply<Option<UpdatesView>> {
    away(app, |_, desk| {
        desk.with_updates(|updates, now| updates.put_off(now))
    })
    .await
}

/// Fetches the version that is offered and installs it. Grev ends then, and the installer starts
/// the new one. This answers only if `stop_update` ended it, or why it could not be done.
#[tauri::command]
pub(crate) async fn install_update(app: AppHandle) -> Reply<()> {
    away(app, |windows, desk| {
        let mut went = paced(|progress| {
            let _ = windows.emit(UPDATE_PROGRESS, progress);
        });
        desk.install_update(&mut went)
    })
    .await
}

/// Ends the fetching of a new version.
#[tauri::command]
pub(crate) async fn stop_update(app: AppHandle) -> Reply<()> {
    away(app, |_, desk| {
        if let Some(updates) = &desk.updates {
            updates.stop();
        }
        Ok(())
    })
    .await
}

/// The details of a fault for a report: versions, times and codes. Nothing of it is sent anywhere.
#[tauri::command]
pub(crate) async fn report_details(app: AppHandle) -> Reply<String> {
    away(app, |_, _| Ok(log::details())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installers_of_earlier_updates_are_cleared_away_and_nothing_else() {
        let temporary = tempfile::tempdir().unwrap();
        let folder = |name: &str, file: &str| {
            let folder = temporary.path().join(name);
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join(file), "made up").unwrap();
            folder
        };
        let cleared = folder("Grev-0.2.0-updater-x7Ab2c", "Grev-0.2.0-installer.exe");
        let kept = [
            folder("Grev-0.2.0-updater-other", "somebody's own.txt"),
            folder("Grev-notes-updater-x7Ab2c", "Grev-notes-installer.exe"),
            folder(
                "Another-0.2.0-updater-x7Ab2c",
                "Another-0.2.0-installer.exe",
            ),
            folder("Grev-0.2.0", "Grev-0.2.0-installer.exe"),
        ];

        clear_installers(temporary.path(), "Grev");
        // There may be no such folder either.
        clear_installers(&temporary.path().join("not there"), "Grev");

        assert!(!cleared.exists());
        for folder in kept {
            assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "{folder:?}");
        }
    }
}
