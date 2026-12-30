//! New versions of Grev: whether it may look for them, what it found, and fetching one.
//!
//! Nothing here asks the network anything before somebody has said that it may. From then on the
//! list of versions, which is one small file, is read once a day. A later version is offered with
//! what changed in it. Its installer is fetched only when somebody asks for it, and it is checked
//! against the key that this version was made with before it runs.
//!
//! How the network is reached, and how an installer is checked and run, is not here. That is
//! [`Releases`], and only the desktop app has a real one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::api::{UpdateOffer, UpdatesView};
use crate::backups::Moment;
use crate::error::AppError;
use crate::log::Version;
use crate::settings;
use crate::work::{UnderWay, Work};

/// What is kept about new versions, beside this computer's other settings.
const FILE: &str = "updates.json";

/// A version that came out after the one that is running.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    /// When it came out, such as `2027-01-15T10:00:00Z`.
    pub came_out: Option<String>,
    /// What changed in it, in the words of whoever released it.
    pub notes: String,
    /// The list as it was read, so that what is fetched later is what was offered.
    pub list: serde_json::Value,
}

/// Where new versions come from.
pub trait Releases: Send + Sync {
    /// Reads the list of versions, once. None if no later one is in it.
    fn look(&self) -> Result<Option<Release>, AppError>;

    /// Fetches the installer of a version, and checks it against the key. `went` hears how many
    /// kilobytes have come, and of how many. It ends soon after `go_on` fails, with that error.
    fn fetch(
        &self,
        release: &Release,
        went: &mut dyn FnMut(u32, u32),
        go_on: &dyn Fn() -> Result<(), AppError>,
    ) -> Result<Vec<u8>, AppError>;

    /// Runs an installer that was fetched, which ends this program. So it answers only why it could
    /// not.
    fn install(&self, release: &Release, installer: &[u8]) -> AppError;
}

/// What is kept about new versions.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    /// Whether Grev may look for new versions by itself. None until somebody has said.
    allowed: Option<bool>,
    /// When GitHub last answered, whatever it was. It is asked once a day.
    answered_at: Option<Timestamp>,
    /// When the list was last read.
    read_at: Option<Timestamp>,
    found: Option<Release>,
    put_off: Option<PutOff>,
}

/// Somebody said "Not today" to a version on this day.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PutOff {
    version: String,
    on: Date,
}

/// What this program knows of new versions.
pub struct Updates {
    file: PathBuf,
    /// The version that is running.
    running: Version,
    releases: Box<dyn Releases>,
    kept: Mutex<Kept>,
    /// Held while the list is read.
    looking: Mutex<()>,
    fetching: UnderWay,
    /// The installer that was fetched, and which version it is of.
    fetched: Mutex<Option<(String, Vec<u8>)>>,
}

impl Updates {
    /// What is known in the folder of this computer's settings, where `running` is the version of
    /// this program.
    pub fn new(config_dir: &Path, running: Version, releases: Box<dyn Releases>) -> Self {
        let file = config_dir.join(FILE);
        let kept: Kept = settings::read(&file);
        Self {
            file,
            running,
            releases,
            kept: Mutex::new(kept),
            looking: Mutex::new(()),
            fetching: UnderWay::default(),
            fetched: Mutex::new(None),
        }
    }

    pub fn view(&self, now: &Moment) -> UpdatesView {
        let kept = held(&self.kept);
        let day = |at: &String| at.parse().ok().map(|at| now.day(at).to_string());
        let offer = self.offered(&kept).map(|release| UpdateOffer {
            version: release.version.clone(),
            date: release.came_out.as_ref().and_then(day),
            notes: release.notes.clone(),
            put_off: kept
                .put_off
                .as_ref()
                .is_some_and(|off| off.version == release.version && off.on == now.today()),
        });
        UpdatesView {
            version: self.running.to_string(),
            allowed: kept.allowed,
            looked_at: kept.read_at.map(|at| at.to_string()),
            offer,
        }
    }

    /// The version that was found, unless it runs by now.
    fn offered<'a>(&self, kept: &'a Kept) -> Option<&'a Release> {
        kept.found.as_ref().filter(|found| self.is_later(found))
    }

    fn is_later(&self, release: &Release) -> bool {
        Version::parse(&release.version).is_some_and(|version| version > self.running)
    }

    /// Keeps whether Grev may look for new versions by itself. With a no, nothing that it found
    /// before is offered any more.
    pub fn allow(&self, allowed: bool) -> Result<(), AppError> {
        self.keep(|kept| {
            kept.allowed = Some(allowed);
            if !allowed {
                kept.found = None;
            }
        })
    }

    /// Says no more of the version that is offered until tomorrow.
    pub fn put_off(&self, now: &Moment) -> Result<(), AppError> {
        self.keep(|kept| {
            kept.put_off = kept.found.as_ref().map(|found| PutOff {
                version: found.version.clone(),
                on: now.today(),
            });
        })
    }

    /// Reads the list now, because somebody asked for it. That is a yes for this once.
    pub fn look(&self, now: &Moment) -> Result<(), AppError> {
        let _one_at_a_time = held(&self.looking);
        self.read_list(now)
    }

    /// Does what the app does by itself every so often: reads the list, if it may and has not today.
    /// True if there is something new to show.
    pub fn tend(&self, now: &Moment) -> Result<bool, AppError> {
        let _one_at_a_time = held(&self.looking);
        if !self.is_due(now) {
            return Ok(false);
        }
        self.read_list(now).map(|()| true)
    }

    fn is_due(&self, now: &Moment) -> bool {
        let kept = held(&self.kept);
        kept.allowed == Some(true) && kept.answered_at.is_none_or(|at| now.day(at) != now.today())
    }

    fn read_list(&self, now: &Moment) -> Result<(), AppError> {
        let read = self.releases.look();
        // Where nobody was reached, it is tried again the next time, and not only tomorrow.
        let answered = !matches!(
            read,
            Err(AppError::UpdateUnreachable {
                reason: AppError::OFFLINE,
                ..
            })
        );
        let mut kept = held(&self.kept);
        if answered {
            kept.answered_at = Some(now.at);
        }
        if let Ok(found) = &read {
            kept.read_at = Some(now.at);
            kept.found = found.clone().filter(|found| self.is_later(found));
        }
        // It is known here until the program ends, also where it cannot be written down.
        let _ = self.write(&kept);
        read.map(|_| ())
    }

    /// Fetches the installer of the version that is offered, and checks it. `went` hears how many
    /// kilobytes have come, and of how many. What was fetched before is not fetched again.
    pub fn fetch(&self, went: &mut dyn FnMut(u32, u32)) -> Result<(), AppError> {
        let release = self.offered(&held(&self.kept)).cloned();
        let release = release.ok_or_else(nothing_there)?;
        let is_here = |(of, _): &(String, Vec<u8>)| *of == release.version;
        if held(&self.fetched).as_ref().is_some_and(is_here) {
            return Ok(());
        }
        let work = Arc::new(Work::default());
        let installer = self.fetching.take_up(&work, || {
            work.run(|| self.releases.fetch(&release, went, &|| work.go_on()))
        })?;
        *held(&self.fetched) = Some((release.version, installer));
        Ok(())
    }

    /// Ends the fetching that is under way, and waits until it has ended.
    pub fn stop(&self) {
        self.fetching.stop();
    }

    /// Runs the installer that was fetched, which ends this program. So it answers only why it could
    /// not.
    pub fn install(&self) -> AppError {
        let release = self.offered(&held(&self.kept)).cloned();
        match (release, &*held(&self.fetched)) {
            (Some(release), Some((of, installer))) if release.version == *of => {
                self.releases.install(&release, installer)
            }
            _ => nothing_there(),
        }
    }

    /// Changes what is kept. What cannot be written down is not taken to be so.
    fn keep(&self, with: impl FnOnce(&mut Kept)) -> Result<(), AppError> {
        let mut kept = held(&self.kept);
        let mut changed = kept.clone();
        with(&mut changed);
        self.write(&changed)
            .map_err(|error| AppError::SettingsNotKept {
                why: error.to_string(),
            })?;
        *kept = changed;
        Ok(())
    }

    fn write(&self, kept: &Kept) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let text = serde_json::to_string_pretty(kept).map_err(io::Error::other)?;
        settings::write_whole(&self.file, &text)
    }
}

/// What was offered is not there any more.
fn nothing_there() -> AppError {
    AppError::UpdateUnreachable {
        reason: AppError::NO_FILE,
        number: None,
    }
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use grev_domain::ErrorCode;
    use jiff::tz::TimeZone;

    use super::*;

    /// A place where versions come from, as a test says.
    #[derive(Default)]
    struct Told {
        /// The version that is in the list, or why nobody is reached.
        list: Mutex<Option<Result<Release, &'static str>>>,
        looked: AtomicU32,
        fetched: AtomicU32,
        installed: Mutex<Option<(Release, Vec<u8>)>>,
        /// Whether what is fetched goes on until it is stopped.
        is_slow: bool,
    }

    struct FromTest(Arc<Told>);

    impl Releases for FromTest {
        fn look(&self) -> Result<Option<Release>, AppError> {
            self.0.looked.fetch_add(1, Ordering::Relaxed);
            match held(&self.0.list).clone() {
                None => Ok(None),
                Some(Ok(release)) => Ok(Some(release)),
                Some(Err(reason)) => Err(AppError::UpdateUnreachable {
                    reason,
                    number: None,
                }),
            }
        }

        fn fetch(
            &self,
            release: &Release,
            went: &mut dyn FnMut(u32, u32),
            go_on: &dyn Fn() -> Result<(), AppError>,
        ) -> Result<Vec<u8>, AppError> {
            self.0.fetched.fetch_add(1, Ordering::Relaxed);
            went(1, 2);
            if self.0.is_slow {
                loop {
                    go_on()?;
                    std::thread::yield_now();
                }
            }
            went(2, 2);
            Ok(format!("installer of {}", release.version).into_bytes())
        }

        fn install(&self, release: &Release, installer: &[u8]) -> AppError {
            *held(&self.0.installed) = Some((release.clone(), installer.to_owned()));
            AppError::UpdateNotStarted {
                why: "this is a test".to_owned(),
            }
        }
    }

    fn release(version: &str) -> Release {
        Release {
            version: version.to_owned(),
            // By then it is the 15th in Auckland.
            came_out: Some("2027-01-14T22:30:00Z".to_owned()),
            notes: "- Something is better.".to_owned(),
            list: serde_json::json!({ "version": version }),
        }
    }

    /// Version 0.1.0, in a folder of its own, where the list has `list`.
    fn updates(folder: &Path, list: Option<Result<Release, &'static str>>) -> (Updates, Arc<Told>) {
        let told = Arc::new(Told {
            list: Mutex::new(list),
            ..Told::default()
        });
        (started_again(folder, "0.1.0", &told), told)
    }

    fn started_again(folder: &Path, version: &str, told: &Arc<Told>) -> Updates {
        let running = Version::parse(version).unwrap();
        Updates::new(folder, running, Box::new(FromTest(Arc::clone(told))))
    }

    /// A moment in Auckland, where a day begins eleven or more hours before it does in UTC.
    fn at(time: &str) -> Moment {
        Moment {
            at: time.parse().unwrap(),
            zone: TimeZone::get("Pacific/Auckland").unwrap(),
        }
    }

    #[test]
    fn nothing_is_asked_before_somebody_has_said_yes() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        assert_eq!(updates.view(&now).allowed, None);
        for day in ["2027-01-20", "2027-01-21", "2027-01-22"] {
            assert!(!updates.tend(&at(&format!("{day}T01:00:00Z"))).unwrap());
        }
        updates.allow(false).unwrap();
        assert!(!updates.tend(&at("2027-01-23T01:00:00Z")).unwrap());
        assert_eq!(told.looked.load(Ordering::Relaxed), 0);
        assert_eq!(updates.view(&now).allowed, Some(false));
        assert_eq!(updates.view(&now).offer, None);
        assert_eq!(updates.view(&now).looked_at, None);
    }

    #[test]
    fn after_a_yes_the_list_is_read_once_on_each_day_where_the_person_is() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), None);
        updates.allow(true).unwrap();
        // 22:00 UTC is 11:00 in Auckland, and 10:59 UTC is the last minute of that day there.
        assert!(updates.tend(&at("2027-01-20T22:00:00Z")).unwrap());
        assert!(!updates.tend(&at("2027-01-20T23:00:00Z")).unwrap());
        assert!(!updates.tend(&at("2027-01-21T10:59:00Z")).unwrap());
        assert_eq!(told.looked.load(Ordering::Relaxed), 1);

        // The day is remembered when Grev is started again.
        let updates = started_again(folder.path(), "0.1.0", &told);
        assert_eq!(
            updates.view(&at("2027-01-21T10:59:00Z")).allowed,
            Some(true)
        );
        assert!(!updates.tend(&at("2027-01-21T10:59:30Z")).unwrap());
        assert!(updates.tend(&at("2027-01-21T11:00:00Z")).unwrap());
        assert_eq!(told.looked.load(Ordering::Relaxed), 2);
        assert_eq!(
            updates.view(&at("2027-01-21T11:00:00Z")).looked_at,
            Some("2027-01-21T11:00:00Z".to_owned())
        );
    }

    #[test]
    fn a_look_that_reached_nobody_is_tried_again_and_one_that_was_answered_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), Some(Err(AppError::OFFLINE)));
        updates.allow(true).unwrap();
        let first = updates.tend(&at("2027-01-20T01:00:00Z")).unwrap_err();
        assert_eq!(first.code(), "update.unreachable");
        // The next hour somebody answers, but has no list, as before the first release.
        *held(&told.list) = Some(Err(AppError::NO_FILE));
        assert!(updates.tend(&at("2027-01-20T02:00:00Z")).is_err());
        assert!(!updates.tend(&at("2027-01-20T03:00:00Z")).unwrap());
        assert_eq!(told.looked.load(Ordering::Relaxed), 2);
        // Nothing was read, and so nothing says that it was.
        assert_eq!(updates.view(&at("2027-01-20T03:00:00Z")).looked_at, None);
    }

    #[test]
    fn asking_by_hand_is_a_yes_for_that_once() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        updates.look(&now).unwrap();
        let view = updates.view(&now);
        assert_eq!(view.version, "0.1.0");
        assert_eq!(view.allowed, None);
        assert_eq!(
            view.offer,
            Some(UpdateOffer {
                version: "0.2.0".to_owned(),
                date: Some("2027-01-15".to_owned()),
                notes: "- Something is better.".to_owned(),
                put_off: false,
            })
        );
        assert!(!updates.tend(&at("2027-01-21T01:00:00Z")).unwrap());
        updates.look(&now).unwrap();
        assert_eq!(told.looked.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_no_takes_the_offer_away() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, _) = updates(folder.path(), Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        updates.allow(true).unwrap();
        assert!(updates.tend(&now).unwrap());
        assert!(updates.view(&now).offer.is_some());
        updates.allow(false).unwrap();
        assert_eq!(updates.view(&now).offer, None);
    }

    #[test]
    fn a_version_is_offered_until_it_runs() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        updates.look(&now).unwrap();
        for (version, offered) in [
            ("0.1.0", true),
            ("0.1.9", true),
            ("0.2.0", false),
            ("1.0.0", false),
        ] {
            let updates = started_again(folder.path(), version, &told);
            assert_eq!(updates.view(&now).offer.is_some(), offered, "{version}");
        }
    }

    #[test]
    fn an_older_version_the_same_one_and_what_is_none_are_not_offered() {
        for version in ["0.0.9", "0.1.0", "0.2.0-beta", "latest", ""] {
            let folder = tempfile::tempdir().unwrap();
            let (updates, _) = updates(folder.path(), Some(Ok(release(version))));
            let now = at("2027-01-20T01:00:00Z");
            updates.look(&now).unwrap();
            assert_eq!(updates.view(&now).offer, None, "{version}");
        }
    }

    #[test]
    fn later_is_until_tomorrow_and_for_that_version_only() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        let is_put_off = |now: &Moment| updates.view(now).offer.unwrap().put_off;
        updates.look(&now).unwrap();
        assert!(!is_put_off(&now));
        updates.put_off(&now).unwrap();
        assert!(is_put_off(&now));
        assert!(is_put_off(&at("2027-01-20T10:59:00Z")));
        assert!(!is_put_off(&at("2027-01-20T11:00:00Z")));

        *held(&told.list) = Some(Ok(release("0.2.1")));
        updates.look(&now).unwrap();
        assert!(!is_put_off(&now));
    }

    #[test]
    fn an_installer_is_fetched_only_when_asked_for_and_only_once() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        // Nothing is offered yet.
        assert!(updates.fetch(&mut |_, _| {}).is_err());
        assert_eq!(updates.install().code(), "update.unreachable");
        updates.allow(true).unwrap();
        updates.tend(&now).unwrap();
        assert_eq!(told.fetched.load(Ordering::Relaxed), 0);
        assert_eq!(updates.install().code(), "update.unreachable");

        let mut went = Vec::new();
        updates
            .fetch(&mut |done, all| went.push((done, all)))
            .unwrap();
        assert_eq!(went, [(1, 2), (2, 2)]);
        updates.fetch(&mut |_, _| {}).unwrap();
        assert_eq!(told.fetched.load(Ordering::Relaxed), 1);
        assert!(held(&told.installed).is_none());

        assert_eq!(updates.install().code(), "update.not_started");
        let (installed, installer) = held(&told.installed).take().unwrap();
        assert_eq!(installed, release("0.2.0"));
        assert_eq!(installer, b"installer of 0.2.0");
    }

    #[test]
    fn what_was_fetched_is_not_run_for_another_version() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, told) = updates(folder.path(), Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        updates.look(&now).unwrap();
        updates.fetch(&mut |_, _| {}).unwrap();
        *held(&told.list) = Some(Ok(release("0.3.0")));
        updates.look(&now).unwrap();
        assert_eq!(updates.install().code(), "update.unreachable");
        updates.fetch(&mut |_, _| {}).unwrap();
        updates.install();
        assert_eq!(
            held(&told.installed).take().unwrap().1,
            b"installer of 0.3.0"
        );
    }

    #[test]
    fn fetching_can_be_stopped() {
        let folder = tempfile::tempdir().unwrap();
        let told = Arc::new(Told {
            list: Mutex::new(Some(Ok(release("0.2.0")))),
            is_slow: true,
            ..Told::default()
        });
        let updates = started_again(folder.path(), "0.1.0", &told);
        updates.look(&at("2027-01-20T01:00:00Z")).unwrap();
        std::thread::scope(|threads| {
            let fetching = threads.spawn(|| updates.fetch(&mut |_, _| {}));
            while told.fetched.load(Ordering::Relaxed) == 0 {
                std::thread::yield_now();
            }
            updates.stop();
            assert_eq!(
                fetching.join().unwrap().unwrap_err().code(),
                "check.stopped"
            );
        });
        assert_eq!(updates.install().code(), "update.unreachable");
    }

    #[test]
    fn a_yes_that_cannot_be_written_down_is_none() {
        let folder = tempfile::tempdir().unwrap();
        let in_the_way = folder.path().join("settings");
        fs::write(&in_the_way, "a file where the folder should be").unwrap();
        let (updates, told) = updates(&in_the_way, Some(Ok(release("0.2.0"))));
        let now = at("2027-01-20T01:00:00Z");
        assert_eq!(updates.allow(true).unwrap_err().code(), "settings.not_kept");
        assert_eq!(updates.view(&now).allowed, None);
        assert!(!updates.tend(&now).unwrap());
        assert_eq!(told.looked.load(Ordering::Relaxed), 0);
        // What somebody asks for by hand is known until Grev ends.
        updates.look(&now).unwrap();
        assert!(updates.view(&now).offer.is_some());
    }

    #[test]
    fn damaged_settings_are_as_none() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{\"allowed\": tru").unwrap();
        let (updates, told) = updates(folder.path(), None);
        let now = at("2027-01-20T01:00:00Z");
        assert_eq!(updates.view(&now).allowed, None);
        assert!(!updates.tend(&now).unwrap());
        assert_eq!(told.looked.load(Ordering::Relaxed), 0);
    }
}
