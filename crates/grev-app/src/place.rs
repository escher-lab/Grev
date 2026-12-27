//! Where a book is, or is to go: whether a folder is a safe place for one.
//!
//! A book in use is several files that belong together and change all the time. A service that
//! keeps a folder in the cloud takes each of them up by itself, at a moment of its own, and brings
//! another computer's down in the same way. A book kept there can come apart, or end up twice with
//! different things in it. On a network, SQLite's log does not work. And the app's own folders are
//! cleared when it is removed. A finished copy is one file that never changes, and none of this
//! concerns it: this is about books alone.
//!
//! The rule, [`Places::judge`], is a plain function of a path and lists of folders. The lists are
//! what this computer says of itself: Windows knows the folders that services keep in the cloud,
//! and what OneDrive, Dropbox and Google Drive say of themselves fills the gaps.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use directories::BaseDirs;
use serde_json::Value;

use crate::api::{PlaceKind, PlaceView};
use crate::environment::Identity;
use crate::error::AppError;
use crate::settings::{folder_names, is_empty};

/// Set this to have new books go somewhere other than into `Grev` in the person's own folder.
pub const BOOKS_DIR_VARIABLE: &str = "GREV_HOME";

/// How long Windows has to say what it knows. A service that hangs would hang the answer too.
const PATIENCE: Duration = Duration::from_secs(3);

/// What a folder is like as a place for a book. It need not be there yet.
///
/// This asks other programs, and a disk that may be slow: it is nothing for a window's own thread.
pub fn place_of(folder: &Path) -> PlaceView {
    let paths = known_by(folder);
    let (kind, service) = Places::around(&paths).judge(&paths);
    PlaceView {
        folder: paths[0].display().to_string(),
        kind,
        service,
    }
}

/// Refuses a folder that no book can be kept in, and says what any other is like. One that is
/// synced is not refused: that is for the person to decide, who has been told.
pub fn refuse_unsafe(folder: &Path) -> Result<PlaceView, AppError> {
    let place = place_of(folder);
    match place.kind {
        PlaceKind::Network => Err(AppError::PlaceNetwork {
            folder: place.folder,
        }),
        PlaceKind::Reserved => Err(AppError::PlaceReserved {
            folder: place.folder,
        }),
        PlaceKind::Fine | PlaceKind::Synced => Ok(place),
    }
}

/// Where new books go, unless another place is chosen for one.
pub fn books_dir() -> Option<PathBuf> {
    std::env::var_os(BOOKS_DIR_VARIABLE)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| BaseDirs::new().map(|dirs| dirs.home_dir().join("Grev")))
}

/// A folder for a new book in `parent`: the first of `Household`, `Household 2` and so on that is
/// not there, or has nothing in it. Refused where no book can be kept.
pub fn new_folder(parent: &Path, book_name: &str) -> Result<PathBuf, AppError> {
    refuse_unsafe(parent)?;
    Ok(folder_names(book_name)
        .map(|name| parent.join(name))
        .find(|dir| !dir.exists() || is_empty(dir))
        .expect("there is always another number"))
}

/// What a person chose in the system's own windows since the program started, and the folder that is
/// suggested for books. The interface is shown these, and asks for one by what it was shown: no
/// other path is taken from it.
#[derive(Default)]
pub struct Chosen {
    suggested: Option<PathBuf>,
    paths: Mutex<Vec<PathBuf>>,
}

impl Chosen {
    /// `suggested` is where new books go, unless another place is chosen for one.
    pub fn new(suggested: Option<PathBuf>) -> Self {
        Self {
            suggested,
            paths: Mutex::default(),
        }
    }

    /// The folder that is suggested, as `judge` has it. None if a book cannot go there.
    pub fn suggested(
        &self,
        judge: impl FnOnce(&Path) -> Result<PlaceView, AppError>,
    ) -> Option<PlaceView> {
        self.place(self.suggested.as_ref()?, judge).ok()
    }

    /// Takes note of a folder that somebody chose for a book, unless `judge` refuses it, and says
    /// what it is like.
    pub fn place(
        &self,
        folder: &Path,
        judge: impl FnOnce(&Path) -> Result<PlaceView, AppError>,
    ) -> Result<PlaceView, AppError> {
        let place = judge(folder)?;
        self.note(folder);
        self.note(Path::new(&place.folder));
        Ok(place)
    }

    /// Takes note of a file or folder that somebody chose.
    pub fn note(&self, path: &Path) {
        let mut paths = self.paths.lock().unwrap_or_else(PoisonError::into_inner);
        if !paths.iter().any(|noted| noted == path) {
            paths.push(path.to_owned());
        }
    }

    /// The one that is shown in these words.
    pub fn find(&self, shown: &str) -> Result<PathBuf, AppError> {
        self.paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|path| path.display().to_string() == shown)
            .cloned()
            .ok_or_else(|| AppError::PlaceNotChosen {
                folder: shown.to_owned(),
            })
    }
}

/// A folder that a service keeps the same in the cloud and on other computers.
#[derive(Clone, PartialEq, Eq, Debug)]
struct SyncedFolder {
    folder: PathBuf,
    /// What people call the service, where that is known.
    service: Option<String>,
}

/// What there is to know about this computer's folders, to say whether a book is safe in one.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
struct Places {
    synced: Vec<SyncedFolder>,
    /// The folders that are cleared when the app is removed.
    reserved: Vec<PathBuf>,
}

impl Places {
    /// The rule. A folder is given by all the paths it is known by, and what is true of one of
    /// them is true of it: a service can follow a link just as well as the system does.
    fn judge(&self, paths: &[PathBuf]) -> (PlaceKind, Option<String>) {
        let is_in = |outer: &Path| paths.iter().any(|path| lies_in(path, outer));
        if paths.iter().any(|path| is_on_a_network(path)) {
            return (PlaceKind::Network, None);
        }
        if self.reserved.iter().any(|folder| is_in(folder)) {
            return (PlaceKind::Reserved, None);
        }
        // One folder can be listed twice, once without the service's name.
        let mut synced = self
            .synced
            .iter()
            .filter(|synced| is_in(&synced.folder))
            .peekable();
        if synced.peek().is_none() {
            return (PlaceKind::Fine, None);
        }
        (
            PlaceKind::Synced,
            synced.find_map(|synced| synced.service.clone()),
        )
    }

    /// What this computer says, as far as it matters to the folder with these paths. What cannot
    /// be learnt is left out.
    fn around(paths: &[PathBuf]) -> Self {
        if paths.iter().any(|path| is_on_a_network(path)) {
            return Self::default();
        }
        let disks: Vec<PathBuf> = paths
            .iter()
            .filter_map(|path| Some(path.ancestors().last()?.to_owned()))
            .collect();
        let mut synced = in_time(PATIENCE, system::synced_folders).unwrap_or_default();
        synced.extend(in_time(PATIENCE, move || google_drives(disks)).unwrap_or_default());

        let dirs = BaseDirs::new();
        let settings: Vec<PathBuf> = dirs
            .iter()
            .flat_map(|dirs| {
                [
                    dirs.config_dir().join("Dropbox"),
                    dirs.data_local_dir().join("Dropbox"),
                    dirs.home_dir().join(".dropbox"),
                ]
            })
            .collect();
        synced.extend(said_by_services(&|name| std::env::var_os(name), &settings));
        Self {
            synced: synced.into_iter().flat_map(by_every_path).collect(),
            reserved: dirs
                .iter()
                .flat_map(|dirs| [dirs.config_dir(), dirs.data_local_dir()])
                .flat_map(|folder| known_by(&folder.join(Identity::APP_ID)))
                .collect(),
        }
    }
}

/// The paths a folder is known by: as it was given, and as the system itself has it, with links
/// and connected drives followed. Of a folder that is not there yet, those above it are followed.
pub(crate) fn known_by(folder: &Path) -> Vec<PathBuf> {
    let given = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
    // There is no more to know of a place on a network, and a server that does not answer takes
    // its time about it.
    let real = (!is_on_a_network(&given))
        .then(|| {
            given.ancestors().find_map(|there| {
                let real = fs::canonicalize(there).ok()?;
                let rest = given.strip_prefix(there).ok()?;
                // To join nothing to a path would leave it with a separator at its end.
                Some(real.components().chain(rest.components()).collect())
            })
        })
        .flatten();
    std::iter::once(given).chain(real).collect()
}

fn by_every_path(synced: SyncedFolder) -> Vec<SyncedFolder> {
    known_by(&synced.folder)
        .into_iter()
        .map(|folder| SyncedFolder {
            folder,
            service: synced.service.clone(),
        })
        .collect()
}

fn is_on_a_network(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    )
}

/// Whether a folder is `outer` or inside it, however each of them is reached.
pub(crate) fn is_inside(folder: &Path, outer: &Path) -> bool {
    let outer = known_by(outer);
    known_by(folder)
        .iter()
        .any(|folder| outer.iter().any(|outer| lies_in(folder, outer)))
}

/// Whether a path is `outer` or leads into it.
fn lies_in(path: &Path, outer: &Path) -> bool {
    let mut path = parts(path);
    parts(outer).all(|part| path.next() == Some(part))
}

/// The parts of a path, for comparing. Windows has more than one way to write a disk, and to it a
/// capital is the same as a small letter.
fn parts(path: &Path) -> impl Iterator<Item = String> {
    path.components().map(|part| {
        let part = match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    format!("{}:", char::from(letter))
                }
                _ => prefix.as_os_str().to_string_lossy().into_owned(),
            },
            part => part.as_os_str().to_string_lossy().into_owned(),
        };
        if cfg!(windows) {
            part.to_lowercase()
        } else {
            part
        }
    })
}

/// What OneDrive says in the variables it sets, and Dropbox in a file with its settings.
fn said_by_services(
    variable: &dyn Fn(&str) -> Option<OsString>,
    dropbox: &[PathBuf],
) -> Vec<SyncedFolder> {
    let one_drive = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter()
        .filter_map(variable)
        .map(|folder| (PathBuf::from(folder), "OneDrive"));
    // An entry for each account: `{ "personal": { "path": … }, "business": { "path": … } }`.
    let dropbox = dropbox
        .iter()
        .filter_map(|folder| fs::read(folder.join("info.json")).ok())
        .filter_map(|text| serde_json::from_slice::<BTreeMap<String, Value>>(&text).ok())
        .flat_map(BTreeMap::into_values)
        .filter_map(|account| Some(PathBuf::from(account.get("path")?.as_str()?)))
        .map(|folder| (folder, "Dropbox"));
    one_drive
        .chain(dropbox)
        // Every folder lies in an empty path.
        .filter(|(folder, _)| folder.is_absolute())
        .map(|(folder, service)| SyncedFolder {
            folder,
            service: Some(service.to_owned()),
        })
        .collect()
}

/// Which of these disks are Google Drive's own. It shows what it keeps as a disk of its own, where
/// it puts a folder that has this name in every language, and which it calls after itself.
fn google_drives(disks: Vec<PathBuf>) -> Vec<SyncedFolder> {
    disks
        .into_iter()
        .filter(|disk| {
            disk.join(".shortcut-targets-by-id").is_dir()
                || system::name_of(disk).is_some_and(|name| name.contains("Google Drive"))
        })
        .map(|folder| SyncedFolder {
            folder,
            service: Some("Google Drive".to_owned()),
        })
        .collect()
}

/// What people call a service, from the id it gave Windows and the name it goes by there.
///
/// An id is the service's own name, then `!`, the person's account on this computer, `!` again and
/// the account with the service.
#[cfg_attr(not(windows), allow(dead_code))]
fn service_name(id: &str, shown: &str) -> Option<String> {
    let id = id.split('!').next().unwrap_or_default().trim();
    let plain = id.to_lowercase().replace([' ', '.', '_', '-'], "");
    let known = [
        ("onedrive", "OneDrive"),
        ("dropbox", "Dropbox"),
        ("icloud", "iCloud Drive"),
        ("drivefs", "Google Drive"),
        ("googledrive", "Google Drive"),
    ];
    if let Some((_, name)) = known.iter().find(|(part, _)| plain.contains(part)) {
        return Some((*name).to_owned());
    }
    // A name that begins with `@` says where to look the name up.
    [shown.trim(), id]
        .into_iter()
        .find(|name| !name.is_empty() && !name.starts_with('@'))
        .map(str::to_owned)
}

/// Asks something that may never answer. The thread that asks is left to itself once nobody waits
/// for the answer any more.
pub(crate) fn ask<T: Send + 'static>(
    question: impl FnOnce() -> T + Send + 'static,
) -> mpsc::Receiver<T> {
    let (answer, answered) = mpsc::channel();
    // Where no thread can be started, there is no answer.
    let _ = thread::Builder::new()
        .name("grev-places".into())
        .spawn(move || {
            let _ = answer.send(question());
        });
    answered
}

/// Asks something that may never answer, and gives up on it in time.
fn in_time<T: Send + 'static>(
    limit: Duration,
    question: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    ask(question).recv_timeout(limit).ok()
}

#[cfg(windows)]
mod system {
    use std::path::{Path, PathBuf};

    use windows::Storage::Provider::{StorageProviderSyncRootInfo, StorageProviderSyncRootManager};
    use windows::Storage::{IStorageItem, StorageFolder};
    use windows::core::{HSTRING, Interface, Result};

    use super::{SyncedFolder, service_name};

    /// The folders that services have told Windows they keep in the cloud.
    pub fn synced_folders() -> Vec<SyncedFolder> {
        let read = |root: StorageProviderSyncRootInfo| -> Result<SyncedFolder> {
            let folder = root.Path()?.cast::<IStorageItem>()?.Path()?;
            let words = |text: Result<HSTRING>| text.unwrap_or_default().to_string_lossy();
            Ok(SyncedFolder {
                folder: PathBuf::from(folder.to_os_string()),
                service: service_name(&words(root.Id()), &words(root.DisplayNameResource())),
            })
        };
        StorageProviderSyncRootManager::GetCurrentSyncRoots()
            .into_iter()
            .flatten()
            .filter_map(|root| read(root).ok())
            .filter(|synced| synced.folder.is_absolute())
            .collect()
    }

    /// What a disk is called, as the folder window has it.
    pub fn name_of(disk: &Path) -> Option<String> {
        let folder = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(disk.as_os_str()))
            .ok()?
            .join()
            .ok()?;
        Some(folder.DisplayName().ok()?.to_string_lossy())
    }
}

/// Elsewhere, only what the services say of themselves is known.
#[cfg(not(windows))]
mod system {
    use std::path::Path;

    use super::SyncedFolder;

    pub fn synced_folders() -> Vec<SyncedFolder> {
        Vec::new()
    }

    pub fn name_of(_disk: &Path) -> Option<String> {
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A made-up person's home, written as this system writes one.
    fn home() -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            r"C:\Users\Sam"
        } else {
            "/home/sam"
        })
    }

    fn synced(folder: PathBuf, service: Option<&str>) -> SyncedFolder {
        SyncedFolder {
            folder,
            service: service.map(str::to_owned),
        }
    }

    fn places() -> Places {
        Places {
            synced: vec![
                synced(home().join("OneDrive"), None),
                synced(home().join("OneDrive"), Some("OneDrive")),
                synced(home().join("Work").join("Acme Drive"), Some("Acme")),
                synced(home().join("Nameless"), None),
            ],
            reserved: vec![home().join("AppData").join(Identity::APP_ID)],
        }
    }

    fn judged(paths: &[PathBuf]) -> (PlaceKind, Option<String>) {
        places().judge(paths)
    }

    #[test]
    fn a_folder_is_synced_when_it_is_in_one_that_is() {
        let one_drive = (PlaceKind::Synced, Some("OneDrive".to_owned()));
        let fine = (PlaceKind::Fine, None);
        for (folder, expected) in [
            ("Grev", &fine),
            ("Grev/Household", &fine),
            ("OneDrive", &one_drive),
            ("OneDrive/Documents/Household", &one_drive),
            // Only the beginning of the name is the same.
            ("OneDrive - Old/Household", &fine),
            ("OneDrive2", &fine),
            ("Work", &fine),
            (
                "Work/Acme Drive/Books",
                &(PlaceKind::Synced, Some("Acme".into())),
            ),
            ("Nameless/Books", &(PlaceKind::Synced, None)),
        ] {
            let path: PathBuf = home().join(folder).components().collect();
            assert_eq!(&judged(&[path]), expected, "{folder}");
        }
    }

    #[test]
    fn a_folder_that_leads_to_a_synced_one_by_a_link_is_synced() {
        let given = home().join("Books");
        let real = home().join("OneDrive").join("Books");
        assert_eq!(judged(&[given.clone(), given.clone()]).0, PlaceKind::Fine);
        assert_eq!(judged(&[given.clone(), real.clone()]).0, PlaceKind::Synced);
        // And one that leads out of it, which the service may follow.
        assert_eq!(judged(&[real, given]).0, PlaceKind::Synced);
    }

    #[test]
    fn the_apps_own_folder_is_refused_and_what_is_beside_it_is_not() {
        let own = home().join("AppData").join(Identity::APP_ID);
        assert_eq!(judged(&[own.join("Household")]).0, PlaceKind::Reserved);
        let beside = home().join("AppData").join("Household");
        assert_eq!(judged(&[beside]).0, PlaceKind::Fine);
        // It is refused also where it is synced.
        let mut both = places();
        both.synced.push(synced(home(), Some("OneDrive")));
        assert_eq!(both.judge(&[own]).0, PlaceKind::Reserved);
    }

    #[cfg(windows)]
    #[test]
    fn windows_has_more_than_one_way_to_write_a_path() {
        for path in [
            r"c:\users\SAM\onedrive\Books",
            r"\\?\C:\Users\Sam\OneDrive\Books",
            r"C:/Users/Sam/OneDrive/Books/",
        ] {
            assert_eq!(judged(&[path.into()]).0, PlaceKind::Synced, "{path}");
        }
        assert_eq!(
            judged(&[r"D:\Users\Sam\OneDrive".into()]).0,
            PlaceKind::Fine
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_on_a_network_is_known_by_its_path_or_by_where_its_drive_leads() {
        use std::time::Instant;

        for path in [
            r"\\nas\books",
            r"\\nas\books\Household",
            r"\\?\UNC\nas\books\Household",
            r"\\wsl.localhost\Ubuntu\home\sam",
        ] {
            assert_eq!(judged(&[path.into()]).0, PlaceKind::Network, "{path}");
        }
        // A connected drive, which is a letter to the person and a server to the system.
        let drive = [r"N:\Household", r"\\?\UNC\nas\books\Household"].map(PathBuf::from);
        assert_eq!(judged(&drive).0, PlaceKind::Network);
        // Nothing is asked of the server, so this is known at once, and nothing is made there.
        let began = Instant::now();
        let refused = refuse_unsafe(Path::new(r"\\no-such-server.invalid\books\Household"));
        assert!(matches!(refused, Err(AppError::PlaceNetwork { .. })));
        assert!(began.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_folder_that_is_not_there_yet_goes_where_those_above_it_lead() {
        let folder = tempfile::tempdir().unwrap();
        let real = fs::canonicalize(folder.path()).unwrap();
        let paths = known_by(&folder.path().join("Grev").join("Household"));
        assert_eq!(
            paths,
            [
                folder.path().join("Grev").join("Household"),
                real.join("Grev").join("Household")
            ]
        );
        // One that is there is written as the system writes it, with no separator at its end.
        let there = &known_by(folder.path())[1];
        assert_eq!(there.as_os_str(), real.as_os_str());
    }

    /// Makes a link to a folder. On Windows it is a junction, which anybody can make, unlike the
    /// other links there.
    pub(crate) fn make_link(link: &Path, folder: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(folder, link).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([link, folder])
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        }
    }

    #[test]
    fn a_link_into_a_synced_folder_is_followed() {
        let folder = tempfile::tempdir().unwrap();
        let (cloud, link) = (folder.path().join("Cloud"), folder.path().join("Books"));
        fs::create_dir(&cloud).unwrap();
        make_link(&link, &cloud);
        let places = Places {
            synced: by_every_path(synced(cloud, Some("Acme"))),
            reserved: Vec::new(),
        };
        let judged = places.judge(&known_by(&link.join("Household")));
        assert_eq!(judged, (PlaceKind::Synced, Some("Acme".into())));
        let beside = places.judge(&known_by(&folder.path().join("Household")));
        assert_eq!(beside.0, PlaceKind::Fine);
    }

    #[test]
    fn onedrive_and_dropbox_say_where_their_folders_are() {
        let settings = tempfile::tempdir().unwrap();
        let info = serde_json::json!({
            "personal": { "path": home().join("Dropbox"), "host": 1, "is_team": false },
            "business": { "path": home().join("Dropbox (Acme)"), "host": 2, "is_team": true },
            "odd": "no account",
        });
        fs::write(settings.path().join("info.json"), info.to_string()).unwrap();
        let variable = |name: &str| match name {
            "OneDrive" => Some(home().join("OneDrive").into()),
            // A variable can be left behind empty, and would then hold every folder there is.
            "OneDriveConsumer" => Some("".into()),
            "OneDriveCommercial" => Some("somewhere".into()),
            _ => None,
        };
        let there = settings.path().to_owned();
        let found = said_by_services(&variable, &[there, settings.path().join("nothing")]);
        assert_eq!(
            found,
            [
                synced(home().join("OneDrive"), Some("OneDrive")),
                synced(home().join("Dropbox (Acme)"), Some("Dropbox")),
                synced(home().join("Dropbox"), Some("Dropbox")),
            ]
        );
        fs::write(settings.path().join("info.json"), "not settings").unwrap();
        assert_eq!(said_by_services(&|_| None, &[settings.path().into()]), []);
    }

    #[test]
    fn google_drives_own_disk_is_known_by_what_is_on_it() {
        let folder = tempfile::tempdir().unwrap();
        let (own, other) = (folder.path().join("G"), folder.path().join("D"));
        fs::create_dir_all(own.join(".shortcut-targets-by-id")).unwrap();
        fs::create_dir_all(&other).unwrap();
        assert_eq!(
            google_drives(vec![other, own.clone()]),
            [synced(own, Some("Google Drive"))]
        );
    }

    #[test]
    fn a_service_is_called_what_people_call_it() {
        let person = "S-1-5-21-1-2-3-1001";
        for (id, shown, expected) in [
            (
                "OneDrive!…!Personal|0",
                "OneDrive - Personal",
                Some("OneDrive"),
            ),
            ("Dropbox!…!1", "Dropbox", Some("Dropbox")),
            ("iCloudDrive!…!1", "@ms-resource:Name", Some("iCloud Drive")),
            ("GoogleDriveFS!…!1", "", Some("Google Drive")),
            ("Acme.Sync!…!1", "Acme Files", Some("Acme Files")),
            ("Nextcloud!…!1", "@C:\\n.dll,-1", Some("Nextcloud")),
            ("Nextcloud", "", Some("Nextcloud")),
            ("!…!1", " ", None),
            ("", "", None),
        ] {
            let id = id.replace('…', person);
            assert_eq!(service_name(&id, shown).as_deref(), expected, "{id}");
        }
    }

    #[test]
    fn what_never_answers_is_given_up_on() {
        assert_eq!(in_time(Duration::from_secs(9), || 7), Some(7));
        let slow = || thread::sleep(Duration::from_secs(60));
        assert_eq!(in_time(Duration::from_millis(20), slow), None);
    }

    /// Whatever this computer has, it can be asked, and a folder of the tests' own is none that a
    /// book cannot be kept in.
    #[test]
    fn this_computer_can_be_asked() {
        let folder = tempfile::tempdir().unwrap();
        let place = place_of(folder.path());
        assert_eq!(place.folder, folder.path().display().to_string());
        assert!(
            matches!(place.kind, PlaceKind::Fine | PlaceKind::Synced),
            "{place:?}"
        );
        refuse_unsafe(folder.path()).unwrap();
        let own = BaseDirs::new().unwrap().config_dir().join(Identity::APP_ID);
        let refused = refuse_unsafe(&own.join("Household"));
        assert!(matches!(refused, Err(AppError::PlaceReserved { .. })));
    }
}
