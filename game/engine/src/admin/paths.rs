//! Where the household's files live.

use std::path::{Path, PathBuf};

/// Where the records live. The system path is a parameter (never an environment override), so a
/// test points it at a temporary file.
#[derive(Clone, Debug)]
pub struct AdminPaths {
    /// The whole-computer record, read first; `None` where the system has no such place.
    pub system: Option<PathBuf>,
    /// `profile/admin.json`.
    pub user: PathBuf,
    /// `profile/grants.json`.
    pub grants: PathBuf,
}

impl AdminPaths {
    /// The real paths: the system record for this OS, and the profile files.
    pub fn for_this_machine() -> AdminPaths {
        AdminPaths::in_profile(&crate::data_dir::profile_dir(), system_record_path())
    }

    /// The profile files under `profile`, with `system` as the whole-computer record.
    pub fn in_profile(profile: &Path, system: Option<PathBuf>) -> AdminPaths {
        AdminPaths { system, user: profile.join("admin.json"), grants: profile.join("grants.json") }
    }

    /// The writers' advisory lock, `profile/household.lock` (beside `admin.json`).
    pub fn lock_file(&self) -> PathBuf {
        self.user.with_file_name("household.lock")
    }
}

/// The whole-computer record's place: Linux `/etc/axenstax/admin.json`, Windows
/// `%ProgramData%\axenstax\admin.json`. None elsewhere (Android, macOS: §7.10).
///
/// Known limit (Windows, not built now): the build has no known-folder binding, so ProgramData is
/// taken from the environment the game was started with. Resolve it through the OS
/// (`SHGetKnownFolderPath(FOLDERID_ProgramData)`) before Windows ships.
pub fn system_record_path() -> Option<PathBuf> {
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    {
        Some(PathBuf::from("/etc/axenstax/admin.json"))
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Some(base.join("axenstax").join("admin.json"))
    }
    #[cfg(not(any(all(target_os = "linux", not(target_os = "android")), windows)))]
    {
        None
    }
}
