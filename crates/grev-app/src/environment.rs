//! The outside world: the clock, fresh ids, and who is using which device.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use directories::BaseDirs;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Where the engine gets the time, the time zone and new ids. Everything below this layer is
/// handed them, which keeps it reproducible; a test can supply an environment of its own.
pub trait Environment: Send {
    fn now(&self) -> Timestamp;
    fn new_uuid(&self) -> Uuid;

    /// The time zone where the person is. Times are kept in UTC; this says what day each was.
    fn time_zone(&self) -> TimeZone {
        TimeZone::system()
    }
}

/// The real clock, and version 7 UUIDs: time-ordered, and safe for two devices to mint
/// without asking each other.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemEnvironment;

impl Environment for SystemEnvironment {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::now_v7()
    }
}

/// Who is making changes, and from which installation of the app.
///
/// The device id belongs to the installation, not to a book: copy a book to a second
/// computer and the two copies record their changes under different devices, which is
/// what will let them be merged later.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Identity {
    pub device_id: String,
    pub actor: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceFile {
    device_id: String,
}

impl Identity {
    /// Until books have named users, every change is recorded as made by the owner.
    pub const DEFAULT_ACTOR: &'static str = "owner";

    /// Set this to keep the installation's settings somewhere other than the usual place.
    pub const CONFIG_DIR_VARIABLE: &'static str = "GREV_CONFIG_DIR";

    /// The app's hidden id, as `tauri.conf.json` has it. The settings' folder is named by it, as
    /// the desktop app's own folders are, so that removing the app can clear them all.
    pub const APP_ID: &'static str = "io.github.escher-lab.grev";

    const DEVICE_FILE: &'static str = "device.json";

    /// This installation's identity, created on first use.
    pub fn for_this_device() -> io::Result<Self> {
        let dir = Self::config_dir().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "this system has no folder for application settings",
            )
        })?;
        Self::load_or_create(&dir)
    }

    /// Where this installation keeps its settings.
    pub fn config_dir() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os(Self::CONFIG_DIR_VARIABLE) {
            return Some(PathBuf::from(dir));
        }
        BaseDirs::new().map(|dirs| dirs.config_dir().join(Self::APP_ID))
    }

    /// The file in `dir` that the identity is kept in.
    pub fn file_in(dir: &Path) -> PathBuf {
        dir.join(Self::DEVICE_FILE)
    }

    /// Reads the identity kept in `dir`, or mints one and saves it there. What the file holds is
    /// [`InvalidData`](io::ErrorKind::InvalidData) if it is no identity.
    pub fn load_or_create(dir: &Path) -> io::Result<Self> {
        let file = Self::file_in(dir);
        let device_id = match fs::read_to_string(&file) {
            Ok(text) => {
                let stored: DeviceFile = serde_json::from_str(&text)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                stored.device_id
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let device_id = Uuid::now_v7().as_hyphenated().to_string();
                fs::create_dir_all(dir)?;
                let stored = DeviceFile {
                    device_id: device_id.clone(),
                };
                fs::write(
                    &file,
                    serde_json::to_string_pretty(&stored).map_err(io::Error::other)?,
                )?;
                device_id
            }
            Err(error) => return Err(error),
        };
        Ok(Self {
            device_id,
            actor: Self::DEFAULT_ACTOR.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_is_minted_once_and_then_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("settings");

        let first = Identity::load_or_create(&config).unwrap();
        let second = Identity::load_or_create(&config).unwrap();

        assert_eq!(first, second);
        assert_eq!(first.actor, Identity::DEFAULT_ACTOR);
        assert!(Uuid::parse_str(&first.device_id).is_ok());
    }

    #[test]
    fn two_installations_get_different_devices() {
        let dir = tempfile::tempdir().unwrap();
        let one = Identity::load_or_create(&dir.path().join("one")).unwrap();
        let two = Identity::load_or_create(&dir.path().join("two")).unwrap();
        assert_ne!(one.device_id, two.device_id);
    }

    #[test]
    fn a_damaged_identity_file_is_an_error_not_a_silent_new_identity() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("device.json"), "not json").unwrap();
        assert_eq!(
            Identity::load_or_create(dir.path()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
