//! A native lobby card names a particular save. A re-list can move another
//! card to its index and another process can replace a save at the same path.
//! Check both under the journal's advisory lock at confirmation (Spec 02 §8.4).

use std::{fs, io, path::Path, time::SystemTime};

use super::{WorldEntry, WorldMeta, world_dir};

pub(crate) const CHANGED: &str =
    "This world changed or moved. Check the refreshed list and try again.";

/// Reservation is exclusive even when two copies of the game choose the same
/// name. An error may leave a non-empty folder. Never delete its contents.
pub(crate) fn create(meta: &WorldMeta) -> Result<String, String> {
    let folder = super::reserve_world_folder(&meta.display_name)?;
    if let Err(why) = super::save_world_meta(&folder, meta) {
        let _ = fs::remove_dir(world_dir(&folder));
        return Err(why);
    }
    // The world's first save may be minutes away, and an automatic save syncs the world's
    // own folder only. Give the new folder's name its best chance now.
    super::sync_dir(&world_dir(&folder));
    super::sync_dir(&super::worlds_root());
    Ok(folder)
}

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    kind: fs::FileType,
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl FileStamp {
    fn read(path: &Path) -> io::Result<Self> {
        let meta = fs::symlink_metadata(path)?;
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            kind: meta.file_type(),
            length: meta.len(),
            modified: meta.modified()?,
            created: meta.created().ok(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        })
    }

    fn optional(path: &Path) -> io::Result<Option<Self>> {
        match Self::read(path) {
            Ok(stamp) => Ok(Some(stamp)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Fixed-cost observations at listing and on explicit actions only. The
/// primary and autosave each have their own commit and metadata records.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Stamp {
    folder: FileStamp,
    /// `None` for a world whose only save is an automatic one.
    record: Option<FileStamp>,
    info: Option<FileStamp>,
    autosave_dir: Option<FileStamp>,
    autosave: Option<FileStamp>,
    autosave_info: Option<FileStamp>,
}

impl Stamp {
    pub(crate) fn read(dir: &Path) -> Option<Self> {
        // A lossy folder name or a link cannot identify a world we own.
        dir.file_name()?.to_str()?;
        let folder = FileStamp::read(dir).ok()?;
        if !folder.kind.is_dir() {
            return None;
        }
        let recovery = dir.join("autosave");
        let autosave_dir = FileStamp::optional(&recovery).ok()?;
        // A damaged autosave folder must not prevent deliberate deletion.
        let (autosave, autosave_info) = if autosave_dir.as_ref().is_some_and(|s| s.kind.is_dir()) {
            (
                FileStamp::optional(&recovery.join("world.dat")).ok()?,
                FileStamp::optional(&recovery.join("world_meta.json")).ok()?,
            )
        } else {
            (None, None)
        };
        let record = FileStamp::optional(&dir.join("world.dat")).ok()?;
        // Neither save: nothing here names a world.
        record.as_ref().or(autosave.as_ref())?;
        Some(Self {
            folder,
            record,
            info: FileStamp::optional(&dir.join("world_meta.json")).ok()?,
            autosave_dir,
            autosave,
            autosave_info,
        })
    }

    /// The world's only save is an automatic one: its first session ended without a save
    /// of the player's own.
    pub(crate) fn only_autosave(&self) -> bool {
        self.record.is_none()
    }
}

pub(crate) struct Target {
    folder: String,
    pub(crate) title: String,
    stamp: Stamp,
}

impl Target {
    pub(crate) fn capture(entry: &WorldEntry) -> Option<Self> {
        let stamp = entry.lobby_stamp.as_ref()?;
        if Stamp::read(&world_dir(&entry.folder_name)).as_ref() != Some(stamp) {
            return None;
        }
        Some(Self {
            folder: entry.folder_name.clone(),
            title: entry.meta.display_name.clone(),
            stamp: stamp.clone(),
        })
    }

    /// Hold the world and its save lock only for this action. A world open in another
    /// process, or a save in progress, refuses the click.
    fn checked(&self, current: Option<&WorldEntry>) -> Result<(crate::world_session::WorldSession, fs::File), String> {
        if !current.is_some_and(|e| {
            e.folder_name == self.folder && e.lobby_stamp.as_ref() == Some(&self.stamp)
        }) {
            return Err(CHANGED.into());
        }
        let dir = world_dir(&self.folder);
        let open = crate::world_session::open(&dir)?;
        let lock = super::try_lock_beside(&dir)
            .map_err(|_| "Could not lock this world. Check the folder permissions.")?
            .ok_or("This world is being saved. Try again once the save finishes.")?;
        self.check_disk(&dir)?;
        Ok((open, lock))
    }

    fn check_disk(&self, dir: &Path) -> Result<(), String> {
        if Stamp::read(dir).as_ref() != Some(&self.stamp) {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    pub(crate) fn delete(&self, current: Option<&WorldEntry>) -> Result<(), String> {
        let _held = self.checked(current)?;
        // The owner can still deliberately delete a damaged or newer save.
        super::delete_world(&self.folder)
    }

    pub(crate) fn edit(
        &self,
        current: Option<&WorldEntry>,
        title: String,
        description: String,
    ) -> Result<(), String> {
        let _held = self.checked(current)?;
        let dir = world_dir(&self.folder);
        if crate::save_transaction::pending(&dir)? {
            return Err("This world needs recovery before it can be edited.".into());
        }
        if let Some(why) = super::meta_write_blocked(&dir) {
            return Err(why);
        }
        // Preserve even unrecognised fields in a valid document. Only
        // genuinely legacy worlds without metadata need the usual defaults.
        let path = dir.join("world_meta.json");
        let mut info: serde_json::Value = if self.stamp.info.is_some() {
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?
        } else {
            serde_json::to_value(super::peek_world_meta(&self.folder)?)
                .map_err(|e| e.to_string())?
        };
        let fields = info
            .as_object_mut()
            .ok_or("This world's information is damaged.")?;
        fields.insert("display_name".into(), title.into());
        fields.insert("description".into(), description.into());
        let bytes = serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?;
        self.check_disk(&dir)?;
        super::write_atomic_unique_tmp(&path, &bytes)
    }
}
