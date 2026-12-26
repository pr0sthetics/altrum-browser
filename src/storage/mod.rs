//! XDG-aware local paths, the Phase 1 session file and private file writes.
//!
//! Everything Altrum writes on disk lives under two app-scoped directories:
//! `$XDG_CONFIG_HOME/altrum` and `$XDG_DATA_HOME/altrum`. On Unix the app
//! directories are kept at mode 0700 and files at 0600; the session file is
//! replaced atomically (temp file, fsync, rename, directory fsync) so a crash
//! mid-write leaves the previous session intact.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::privacy;

pub const SESSION_VERSION: u32 = 1;
/// Upper bound accepted when *reading* a session file. The live tab limit in
/// the app is lower, so a normal save never truncates anything; a hand-edited
/// or foreign file with more tabs is truncated with a visible notice.
pub const MAX_SESSION_TABS: usize = 256;
/// Refuse to parse session files larger than this (they are plain JSON).
pub const MAX_SESSION_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SESSION_TITLE_CHARS: usize = 160;
/// How many distinct temporary names a single atomic write may try before
/// giving up. Collisions are already astronomically unlikely; the bound only
/// guarantees termination.
const TEMP_NAME_ATTEMPTS: u32 = 32;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionTab {
    pub url: String,
    pub title: Option<String>,
    pub pinned: bool,
    pub zoom: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionFile {
    pub version: u32,
    pub active: usize,
    pub tabs: Vec<SessionTab>,
}

impl Default for SessionFile {
    fn default() -> Self {
        Self {
            version: SESSION_VERSION,
            active: 0,
            tabs: Vec::new(),
        }
    }
}

/// What was found at the session path.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionLoad {
    /// No file exists yet (first run).
    Missing,
    /// A usable session plus human-readable notes about anything that had to
    /// be adjusted while loading (never silently discarded).
    Loaded {
        session: SessionFile,
        notes: Vec<String>,
    },
    /// The file exists but cannot be used. `incompatible` marks a file from a
    /// newer Altrum, which must not be overwritten by this version.
    Failed { message: String, incompatible: bool },
}

impl SessionFile {
    /// Drop anything that is not a plain web page URL, strip embedded
    /// credentials, and clamp all bounds. The returned session is always safe
    /// to hand to the navigation layer or write to disk.
    pub fn sanitized(mut self) -> Self {
        self.tabs.retain_mut(|tab| {
            let Some(url) = privacy::session_url(&tab.url) else {
                return false;
            };
            tab.url = url;
            tab.title = tab.title.take().map(|title| {
                title
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_SESSION_TITLE_CHARS)
                    .collect::<String>()
            });
            tab.zoom = tab
                .zoom
                .filter(|zoom| zoom.is_finite() && (0.25..=5.0).contains(zoom));
            true
        });
        self.tabs.truncate(MAX_SESSION_TABS);
        if self.tabs.is_empty() {
            self.active = 0;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        self.version = SESSION_VERSION;
        self
    }

    /// Load and sanitise a session file, reporting why it is unusable or what
    /// had to be adjusted.
    ///
    /// The file format version is inspected before any tab data is
    /// deserialised, so a newer Altrum's file is recognised as incompatible
    /// (and left untouched) even when its tab records look nothing like this
    /// version's. Within a supported version, loading is tolerant at record
    /// granularity: a malformed tab entry is skipped with a note while every
    /// well-formed entry is restored, and the active-tab index is remapped to
    /// the nearest surviving tab instead of pointing at a shifted one.
    pub fn load(path: &Path) -> SessionLoad {
        let metadata = match fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return SessionLoad::Missing
            }
            Err(error) => {
                return SessionLoad::Failed {
                    message: format!("could not read {}: {error}", path.display()),
                    incompatible: false,
                }
            }
        };
        if !metadata.is_file() {
            return SessionLoad::Failed {
                message: format!("{} is not a regular file", path.display()),
                incompatible: false,
            };
        }
        if metadata.len() > MAX_SESSION_BYTES {
            return SessionLoad::Failed {
                message: format!(
                    "session file is {} bytes (limit {}); not loaded",
                    metadata.len(),
                    MAX_SESSION_BYTES
                ),
                incompatible: false,
            };
        }
        let source = match fs::read_to_string(path) {
            Ok(source) => source,
            Err(error) => {
                return SessionLoad::Failed {
                    message: format!("could not read {}: {error}", path.display()),
                    incompatible: false,
                }
            }
        };
        if source.len() as u64 > MAX_SESSION_BYTES {
            return SessionLoad::Failed {
                message: format!("session file exceeds {MAX_SESSION_BYTES} bytes; not loaded"),
                incompatible: false,
            };
        }
        // Parse as a generic JSON value first: `#[serde(default)]` lets a
        // struct be deserialised from a JSON *array* too, which is not a
        // session file. Only a top-level object is accepted.
        let value: serde_json::Value = match serde_json::from_str(&source) {
            Ok(value) => value,
            Err(error) => {
                return SessionLoad::Failed {
                    message: format!("session file is not valid: {error}"),
                    incompatible: false,
                }
            }
        };
        let Some(object) = value.as_object() else {
            return SessionLoad::Failed {
                message: "session file is not a JSON object".to_string(),
                incompatible: false,
            };
        };

        // 1. Version, before anything else is interpreted.
        match object.get("version") {
            None => {}
            Some(serde_json::Value::Number(number)) => {
                let newer = number
                    .as_u64()
                    .map(|v| v > u64::from(SESSION_VERSION))
                    .or_else(|| {
                        number
                            .as_f64()
                            .filter(|v| v.is_finite() && *v > f64::from(SESSION_VERSION))
                            .map(|_| true)
                    })
                    .unwrap_or(false);
                if newer {
                    return SessionLoad::Failed {
                        message: format!(
                            "session file version {} is newer than supported version {SESSION_VERSION}",
                            number
                        ),
                        incompatible: true,
                    };
                }
                let supported = number
                    .as_u64()
                    .is_some_and(|v| v <= u64::from(SESSION_VERSION));
                if !supported {
                    return SessionLoad::Failed {
                        message: "session file has an invalid version field".to_string(),
                        incompatible: false,
                    };
                }
            }
            Some(_) => {
                return SessionLoad::Failed {
                    message: "session file has an invalid version field".to_string(),
                    incompatible: false,
                }
            }
        }

        // 2. Tabs, record by record. A bad record never discards its
        //    neighbours; the original index is kept for active-tab remapping.
        let empty = Vec::new();
        let items = match object.get("tabs") {
            None => &empty,
            Some(serde_json::Value::Array(items)) => items,
            Some(_) => {
                return SessionLoad::Failed {
                    message: "session file is not valid: `tabs` is not a list".to_string(),
                    incompatible: false,
                }
            }
        };
        let total_records = items.len();
        let mut records: Vec<(usize, SessionTab)> = Vec::with_capacity(items.len());
        let mut malformed = 0usize;
        for (original_index, entry) in items.iter().enumerate() {
            match serde_json::from_value::<SessionTab>(entry.clone()) {
                Ok(tab) => records.push((original_index, tab)),
                Err(_) => malformed += 1,
            }
        }

        // 3. The saved active index; an unreadable value falls back to 0.
        let (raw_active, active_was_valid) = match object.get("active") {
            None => (0usize, true),
            Some(serde_json::Value::Number(number)) => match number.as_u64() {
                Some(value) => (usize::try_from(value).unwrap_or(usize::MAX), true),
                None => (0usize, false),
            },
            Some(_) => (0usize, false),
        };

        // 4. Notes describe everything that was dropped or changed.
        let mut notes = Vec::new();
        if malformed == 1 {
            notes.push("1 malformed saved tab entry was skipped".to_string());
        } else if malformed > 1 {
            notes.push(format!(
                "{malformed} malformed saved tab entries were skipped"
            ));
        }
        if total_records > MAX_SESSION_TABS {
            notes.push(format!(
                "session had {total_records} tabs; only the first {MAX_SESSION_TABS} were restored"
            ));
        }
        let skipped = records
            .iter()
            .filter(|(_, tab)| privacy::session_url(&tab.url).is_none())
            .count();
        if skipped > 0 {
            notes.push(format!(
                "{skipped} saved {} skipped (not http(s) pages)",
                if skipped == 1 { "tab was" } else { "tabs were" }
            ));
        }
        let scrubbed = records
            .iter()
            .filter(|(_, tab)| {
                url::Url::parse(tab.url.trim())
                    .is_ok_and(|url| !url.username().is_empty() || url.password().is_some())
            })
            .count();
        if scrubbed > 0 {
            notes.push(format!(
                "credentials were removed from {scrubbed} saved {}",
                if scrubbed == 1 { "URL" } else { "URLs" }
            ));
        }

        // 5. Sanitise each surviving record, remembering where it came from.
        let mut tabs: Vec<SessionTab> = Vec::new();
        let mut original_indices: Vec<usize> = Vec::new();
        for (original_index, mut tab) in records {
            let Some(url) = privacy::session_url(&tab.url) else {
                continue;
            };
            tab.url = url;
            tab.title = tab.title.take().map(|title| {
                title
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_SESSION_TITLE_CHARS)
                    .collect::<String>()
            });
            tab.zoom = tab
                .zoom
                .filter(|zoom| zoom.is_finite() && (0.25..=5.0).contains(zoom));
            tabs.push(tab);
            original_indices.push(original_index);
        }
        tabs.truncate(MAX_SESSION_TABS);
        original_indices.truncate(MAX_SESSION_TABS);

        // 6. Active tab: the saved index counts the *saved* list, so it is
        //    resolved against original positions after entries were removed.
        //    Prefer the surviving tab at or before the saved position, else
        //    the first surviving tab.
        let active = if tabs.is_empty() {
            0
        } else {
            let requested = raw_active.min(total_records.saturating_sub(1));
            let chosen = original_indices
                .iter()
                .rposition(|&original| original <= requested)
                .unwrap_or(0);
            if active_was_valid && raw_active < total_records {
                if original_indices.get(chosen) != Some(&raw_active) {
                    notes.push(
                        "the saved active tab was not usable; a neighbouring tab was selected"
                            .to_string(),
                    );
                }
            } else if !active_was_valid {
                notes.push(
                    "the saved active-tab index was invalid; the first tab was selected"
                        .to_string(),
                );
            }
            chosen
        };

        SessionLoad::Loaded {
            session: SessionFile {
                version: SESSION_VERSION,
                active,
                tabs,
            },
            notes,
        }
    }

    /// Serialise the sanitised session as the exact bytes written to disk.
    pub fn to_json(&self) -> Result<String, String> {
        let clean = self.clone().sanitized();
        let mut json =
            serde_json::to_string_pretty(&clean).map_err(|e| format!("serialize session: {e}"))?;
        json.push('\n');
        // Never write a file that this same version would refuse to load.
        if json.len() as u64 > MAX_SESSION_BYTES {
            return Err(format!(
                "session would be {} bytes, over the {MAX_SESSION_BYTES}-byte limit; not saved",
                json.len()
            ));
        }
        Ok(json)
    }

    /// Write the sanitised session atomically so a crash mid-write cannot
    /// corrupt the previous file. Returns an error string suitable for a
    /// status-line notice.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = self.to_json()?;
        write_atomic(path, json.as_bytes())
    }
}

/// Create `dir` (and missing parents) if needed and restrict it to the owner.
pub fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("chmod 700 {}: {e}", dir.display()))?;
    }
    Ok(())
}

/// A fresh unpredictable 64-bit value for temporary file names. Reads
/// `/dev/urandom` when available; falls back to a time/pid/counter mix (the
/// name is still unique because files are opened with `O_EXCL` and retried).
fn random_u64() -> u64 {
    use std::io::Read;
    if let Ok(mut source) = fs::File::open("/dev/urandom") {
        let mut bytes = [0u8; 8];
        if source.read_exact(&mut bytes).is_ok() {
            return u64::from_le_bytes(bytes);
        }
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = u64::from(std::process::id());
    let mut x = nanos ^ (pid << 32) ^ count.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Create a brand-new temporary file next to `parent` for a file called
/// `file_name`: owner-only (`0600`), never an existing path (including a stale
/// temp from a crashed writer or a symlink planted by someone else) because
/// the open uses `O_CREAT | O_EXCL` and retries with a new random name on
/// collision.
fn create_unique_temp(
    parent: &Path,
    file_name: &std::ffi::OsStr,
) -> Result<(fs::File, PathBuf), String> {
    for _ in 0..TEMP_NAME_ATTEMPTS {
        let mut tmp_name = file_name.to_os_string();
        tmp_name.push(format!(".tmp.{}.{:016x}", std::process::id(), random_u64()));
        let tmp = parent.join(&tmp_name);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&tmp) {
            Ok(file) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
                }
                return Ok((file, tmp));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("create {}: {error}", tmp.display())),
        }
    }
    Err(format!(
        "could not create a unique temporary file in {}",
        parent.display()
    ))
}

/// Replace `path` atomically with `contents`, creating it with owner-only
/// permissions. The parent directory is created privately if missing.
///
/// Every call creates its own unique temporary file in the target directory
/// (`<name>.tmp.<pid>.<random>`, mode `0600`, `O_EXCL`), writes and fsyncs it,
/// then renames it over `path` and fsyncs the directory. Two Altrum instances
/// (or a config write and anything else) writing at the same time can never
/// interleave into one file or reuse each other's temporary file; the loser
/// of the final rename replaces the file as a whole. A failed write removes
/// its own temp file and leaves the previous file untouched.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    ensure_private_dir(parent)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("{} has no file name", path.display()))?;
    let (mut file, tmp) = create_unique_temp(parent, file_name)?;

    let result = file
        .write_all(contents)
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("write {}: {e}", tmp.display()));
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("replace {}: {error}", path.display()));
    }
    // Directory sync so the rename itself survives a crash (best effort: a
    // failure here does not undo the already-atomic replacement).
    #[cfg(unix)]
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// An exclusive advisory lock (`flock`) on the session file for this profile.
///
/// Altrum allows several instances, but only the instance holding this lock
/// writes (or moves aside) the session file. A second instance on the same
/// profile still restores the session snapshot read-only (atomic replacement
/// makes reading safe at any time) and tells the user that its tabs will not
/// be saved, instead of two windows silently overwriting each other's
/// session. The lock is per data directory, which is the natural boundary for
/// future named profiles (each profile has its own directory and lock) and
/// private windows (which do not touch the session at all). The kernel drops
/// the lock when the process exits or dies; the lock file itself stays behind
/// at mode `0600` — its existence means nothing, only a live `flock` does.
pub struct SessionLock {
    _file: fs::File,
}

impl SessionLock {
    /// Try to take the lock without blocking. `Ok(None)` means another open
    /// file description (another instance, or another lock holder) has it.
    pub fn try_acquire(path: &Path) -> Result<Option<Self>, String> {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
        ensure_private_dir(parent)?;
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(path)
            .map_err(|e| format!("open {}: {e}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
        }
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            extern "C" {
                fn flock(fd: i32, operation: i32) -> i32;
            }
            const LOCK_EX: i32 = 2;
            const LOCK_NB: i32 = 4;
            // SAFETY: `flock` only operates on the open file description owned
            // by `file`, which outlives the call.
            let result = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
            if result != 0 {
                let error = io::Error::last_os_error();
                return if error.kind() == io::ErrorKind::WouldBlock {
                    Ok(None)
                } else {
                    Err(format!("lock {}: {error}", path.display()))
                };
            }
        }
        Ok(Some(Self { _file: file }))
    }
}

/// Lock path guarding `session_path()`.
pub fn session_lock_path() -> PathBuf {
    app_data_dir().join("session.json.lock")
}

/// Open (creating if needed) an owner-only file used for advisory flock
/// coordination. The kernel releases locks when the file description closes;
/// the file's existence alone never means anything.
fn open_private_lock_file(path: &Path) -> Result<fs::File, String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    ensure_private_dir(parent)?;
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
    }
    Ok(file)
}

/// Coordinates clear-on-exit between every normal Altrum instance using the
/// same profile directory.
///
/// Only the last normal window may clear cookies, cache and site storage.
/// Every normal instance holds a shared lock on exit-lock for its lifetime.
/// When an instance closes it serialises the decision with the exit-close
/// gate, drops its shared lock, and tries a non-blocking exclusive lock:
///
/// * exclusive lock obtained: no other normal window is alive, so this is the
///   last one; if it has clear-on-exit on, or a previous closing window left
///   the clear-on-exit.pending marker, it clears before exiting;
/// * exclusive lock refused: another normal window is still open, so this one
///   exits immediately and (when clear-on-exit is on) only writes the pending
///   marker for the last window.
///
/// The gate closes the race between two windows closing at the same moment:
/// only one can drop its shared lock and test for "last" at a time, while a
/// new instance starting meanwhile blocks on the shared lock until the last
/// window's clear has finished (or it stays open after a failed clear).
///
/// Private windows never create this coordinator: they neither block clearing
/// nor trigger it. If coordination fails, the app keeps the window open rather
/// than clearing data another window may still be using.
pub struct ExitCoordinator {
    lock_path: PathBuf,
    gate_path: PathBuf,
    pending_path: PathBuf,
    shared: Option<fs::File>,
    exclusive: Option<fs::File>,
}

impl ExitCoordinator {
    /// Join the profile's normal-instance set by taking a shared lock. Blocks
    /// while the last closing window is clearing data.
    pub fn acquire(
        lock_path: &Path,
        gate_path: &Path,
        pending_path: &Path,
    ) -> Result<Self, String> {
        let file = open_private_lock_file(lock_path)?;
        file.lock_shared()
            .map_err(|e| format!("lock {}: {e}", lock_path.display()))?;
        Ok(Self {
            lock_path: lock_path.to_path_buf(),
            gate_path: gate_path.to_path_buf(),
            pending_path: pending_path.to_path_buf(),
            shared: Some(file),
            exclusive: None,
        })
    }

    /// Serialise close decisions across instances. Hold the returned file
    /// until this close either decides to remain open or hands over to the
    /// asynchronous clear; dropping it releases the gate.
    pub fn lock_gate(&self) -> Result<fs::File, String> {
        let file = open_private_lock_file(&self.gate_path)?;
        file.lock()
            .map_err(|e| format!("lock {}: {e}", self.gate_path.display()))?;
        Ok(file)
    }

    /// True when an earlier closing window asked for clear-on-exit and no
    /// later last-window clear has completed yet.
    pub fn has_pending(&self) -> Result<bool, String> {
        match fs::metadata(&self.pending_path) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("check {}: {error}", self.pending_path.display())),
        }
    }

    /// Remember that a clear is owed. Written before any window exits or
    /// starts clearing, so a crash mid-clear leaves the marker for the next
    /// last-window close.
    pub fn mark_pending(&self) -> Result<(), String> {
        write_private_file(&self.pending_path, "clear-on-exit\n")
    }

    /// Remove the pending marker once the engine reported a successful clear.
    pub fn clear_pending(&self) -> Result<(), String> {
        match fs::remove_file(&self.pending_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("remove {}: {error}", self.pending_path.display())),
        }
    }

    /// Called with the close gate held: drop this instance's shared lock and
    /// try to take the exclusive lock without blocking. Ok(true) means this
    /// is the last normal window and the exclusive lock is now held (keeping
    /// new instances waiting until this one exits or re-joins).
    pub fn try_become_last(&mut self) -> Result<bool, String> {
        self.shared.take();
        let file = open_private_lock_file(&self.lock_path)?;
        match file.try_lock() {
            Ok(()) => {
                self.exclusive = Some(file);
                Ok(true)
            }
            Err(fs::TryLockError::WouldBlock) => Ok(false),
            Err(fs::TryLockError::Error(error)) => {
                Err(format!("lock {}: {error}", self.lock_path.display()))
            }
        }
    }

    /// Re-join the normal-instance set after a failed clear (or a failed close
    /// step): release any exclusive lock and take a shared lock again, so this
    /// still-open window keeps blocking other windows from being "last".
    pub fn reacquire_shared(&mut self) -> Result<(), String> {
        self.exclusive.take();
        let file = open_private_lock_file(&self.lock_path)?;
        file.lock_shared()
            .map_err(|e| format!("lock {}: {e}", self.lock_path.display()))?;
        self.shared = Some(file);
        Ok(())
    }
}

/// Lock path used to tell whether another normal window is still open.
pub fn exit_lock_path() -> PathBuf {
    app_data_dir().join("exit-lock")
}

/// Gate serialising simultaneous close decisions.
pub fn exit_close_gate_path() -> PathBuf {
    app_data_dir().join("exit-close.gate")
}

/// Pending clear-on-exit marker (owner-only).
pub fn exit_pending_path() -> PathBuf {
    app_data_dir().join("clear-on-exit.pending")
}

/// Move an unusable file aside to a fresh `*.invalid` name **without ever
/// overwriting an existing backup**, and return the backup path.
///
/// The first choice is `session.json.invalid`; if that exists the next free
/// `session.json.invalid.1`, `.2`, ... is used. The claim is made with a hard
/// link, which fails atomically if the destination already exists (filesystems
/// without hard links fall back to a checked rename), and the original path is
/// removed only after the backup exists.
pub fn move_aside(path: &Path) -> Result<PathBuf, String> {
    move_aside_append(path, ".invalid")
}

/// Like [`move_aside`], but names the backup by appending `suffix` to the
/// full file name (`altrum.db` + `.invalid` -> `altrum.db.invalid`, then
/// `.invalid.1`, ...). Used for the database and its WAL/SHM sidecars so the
/// original extension is kept in the backup name.
pub fn move_aside_append(path: &Path, suffix: &str) -> Result<PathBuf, String> {
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("{} has no file name", path.display()))?
        .to_os_string();
    let mut base_name = file_name;
    base_name.push(suffix);
    let base = path.with_file_name(&base_name);
    let mut last_error = String::new();
    for attempt in 0..1000u32 {
        let candidate = if attempt == 0 {
            base.clone()
        } else {
            let mut name = base_name.clone();
            name.push(format!(".{attempt}"));
            base.with_file_name(name)
        };
        match fs::hard_link(path, &candidate) {
            Ok(()) => {
                if let Err(error) = fs::remove_file(path) {
                    let _ = fs::remove_file(&candidate);
                    return Err(format!(
                        "kept the backup but could not remove {}: {error}",
                        path.display()
                    ));
                }
                return Ok(candidate);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                last_error = error.to_string();
                // Filesystem without hard links: fall back to rename, but only
                // when the destination is still free.
                if fs::symlink_metadata(&candidate).is_err() {
                    match fs::rename(path, &candidate) {
                        Ok(()) => return Ok(candidate),
                        Err(rename_error) => last_error = rename_error.to_string(),
                    }
                }
            }
        }
    }
    Err(format!(
        "could not move {} aside: {last_error}",
        path.display()
    ))
}

/// Write a small owner-only file (used for the first-run config file).
pub fn write_private_file(path: &Path, contents: &str) -> Result<(), String> {
    write_atomic(path, contents.as_bytes())
}

fn env_dir(variable: &str) -> Option<PathBuf> {
    env::var_os(variable)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn home_dir() -> Option<PathBuf> {
    env_dir("HOME").or_else(|| env_dir("USERPROFILE"))
}

/// Base directory under which `altrum/` lives for configuration.
pub fn config_root() -> PathBuf {
    env_dir("XDG_CONFIG_HOME")
        .or_else(|| home_dir().map(|home| home.join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"))
}

/// Base directory under which `altrum/` lives for app-owned data.
pub fn data_root() -> PathBuf {
    env_dir("XDG_DATA_HOME")
        .or_else(|| home_dir().map(|home| home.join(".local").join("share")))
        .unwrap_or_else(|| PathBuf::from(".local").join("share"))
}

// Keep a single profile choice for the process. Re-evaluating during a
// session could switch databases or clear-on-exit locks while tabs are open.
fn select_profile(config: &Path, data: &Path) -> &'static str {
    let exists = |name: &str| config.join(name).is_dir() || data.join(name).is_dir();
    if !exists("altrum") && exists("bowser") {
        "bowser"
    } else {
        "altrum"
    }
}

fn profile_name() -> &'static str {
    static PROFILE: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    PROFILE.get_or_init(|| select_profile(&config_root(), &data_root()))
}

pub fn app_config_dir() -> PathBuf {
    config_root().join(profile_name())
}

pub fn app_data_dir() -> PathBuf {
    data_root().join(profile_name())
}

pub fn session_path() -> PathBuf {
    app_data_dir().join("session.json")
}

/// Browser-owned SQLite database (history, bookmarks, download history).
/// WebKit-managed data lives separately under `app_data_dir()/webkit`.
pub fn db_path() -> PathBuf {
    app_data_dir().join(format!("{}.db", profile_name()))
}

/// Default folder for exporting bookmarks from the UI / command palette.
pub fn bookmarks_export_path() -> PathBuf {
    app_data_dir().join("bookmarks.html")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_choice_keeps_config_and_data_together() {
        let root = temp_dir("profile");
        let config = root.join("config");
        let data = root.join("data");
        assert_eq!(select_profile(&config, &data), "altrum");
        fs::create_dir_all(data.join("bowser")).unwrap();
        assert_eq!(select_profile(&config, &data), "bowser");
        fs::create_dir_all(config.join("bowser")).unwrap();
        fs::remove_dir(data.join("bowser")).unwrap();
        assert_eq!(select_profile(&config, &data), "bowser");
        fs::create_dir_all(data.join("altrum")).unwrap();
        assert_eq!(select_profile(&config, &data), "altrum");
        fs::remove_dir_all(root).unwrap();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "altrum-storage-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitize_keeps_only_web_urls_and_clamps_fields() {
        let session = SessionFile {
            version: 99,
            active: 20,
            tabs: vec![
                SessionTab {
                    url: "https://example.com/path".into(),
                    title: Some("x".repeat(500)),
                    pinned: true,
                    zoom: Some(1.5),
                },
                SessionTab {
                    url: "browser://newtab/".into(),
                    ..Default::default()
                },
                SessionTab {
                    url: "file:///etc/passwd".into(),
                    ..Default::default()
                },
                SessionTab {
                    url: "not a url".into(),
                    ..Default::default()
                },
                SessionTab {
                    url: "http://example.org/".into(),
                    zoom: Some(f64::NAN),
                    ..Default::default()
                },
            ],
        }
        .sanitized();
        assert_eq!(session.version, SESSION_VERSION);
        assert_eq!(session.tabs.len(), 2);
        assert_eq!(session.tabs[0].title.as_ref().unwrap().chars().count(), 160);
        assert_eq!(session.tabs[0].zoom, Some(1.5));
        assert_eq!(session.tabs[1].zoom, None);
        assert_eq!(session.active, 1);
    }

    #[test]
    fn empty_session_resets_active() {
        let session = SessionFile {
            active: 7,
            tabs: vec![],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(session.active, 0);
    }

    #[test]
    fn credentials_are_stripped_on_sanitize_and_save() {
        let session = SessionFile {
            active: 0,
            tabs: vec![SessionTab {
                url: "https://user:secret@example.com/private?x=1".into(),
                title: Some("t".into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let clean = session.clone().sanitized();
        assert_eq!(clean.tabs[0].url, "https://example.com/private?x=1");

        let dir = temp_dir("creds");
        let path = dir.join("session.json");
        // Even an unsanitised value handed straight to `save` never reaches disk.
        session.save(&path).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("secret"), "{raw}");
        assert!(!raw.contains("user@"), "{raw}");
        assert!(raw.contains("https://example.com/private?x=1"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn json_round_trip_preserves_pin_order_active_and_zoom() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("session.json");
        let session = SessionFile {
            active: 1,
            tabs: vec![
                SessionTab {
                    url: "https://pinned.example/".into(),
                    title: Some("Pinned".into()),
                    pinned: true,
                    zoom: Some(1.25),
                },
                SessionTab {
                    url: "https://example.com/".into(),
                    title: Some("Example".into()),
                    pinned: false,
                    zoom: Some(0.8),
                },
            ],
            ..Default::default()
        };
        session.save(&path).unwrap();
        match SessionFile::load(&path) {
            SessionLoad::Loaded {
                session: loaded,
                notes,
            } => {
                assert!(notes.is_empty(), "{notes:?}");
                assert_eq!(loaded, session);
            }
            other => panic!("unexpected {other:?}"),
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_file_is_reported_as_missing() {
        let dir = temp_dir("missing");
        assert_eq!(
            SessionFile::load(&dir.join("nope.json")),
            SessionLoad::Missing
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn malformed_incomplete_and_wrong_shape_files_fail_with_a_reason() {
        let dir = temp_dir("malformed");
        for (name, body) in [
            ("empty.json", ""),
            ("broken.json", "{\"version\": 1, \"tabs\": ["),
            ("garbage.json", "not json at all"),
            ("wrong.json", "{\"version\": 1, \"tabs\": \"nope\"}"),
            ("array.json", "[]"),
        ] {
            let path = dir.join(name);
            fs::write(&path, body).unwrap();
            match SessionFile::load(&path) {
                SessionLoad::Failed {
                    message,
                    incompatible,
                } => {
                    assert!(!message.is_empty(), "{name}");
                    assert!(!incompatible, "{name}");
                }
                other => panic!("{name}: unexpected {other:?}"),
            }
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn incomplete_objects_with_missing_fields_get_defaults() {
        let dir = temp_dir("incomplete");
        let path = dir.join("session.json");
        // No `version`, no `pinned`/`zoom`; one tab with no title at all.
        fs::write(
            &path,
            r#"{"active": 0, "tabs": [{"url": "https://example.com/"}]}"#,
        )
        .unwrap();
        match SessionFile::load(&path) {
            SessionLoad::Loaded { session, notes } => {
                assert!(notes.is_empty(), "{notes:?}");
                assert_eq!(session.version, SESSION_VERSION);
                assert_eq!(session.tabs.len(), 1);
                assert_eq!(session.tabs[0].url, "https://example.com/");
                assert!(!session.tabs[0].pinned);
                assert_eq!(session.tabs[0].zoom, None);
            }
            other => panic!("unexpected {other:?}"),
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_version_is_refused_and_flagged_incompatible() {
        let dir = temp_dir("version");
        let path = dir.join("session.json");
        fs::write(&path, r#"{"version": 2, "active": 0, "tabs": []}"#).unwrap();
        match SessionFile::load(&path) {
            SessionLoad::Failed {
                message,
                incompatible,
            } => {
                assert!(incompatible);
                assert!(message.contains("version 2"), "{message}");
            }
            other => panic!("unexpected {other:?}"),
        }
        // The refused file is left untouched on disk.
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("\"version\": 2"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn oversized_file_is_refused_without_reading_it() {
        let dir = temp_dir("oversized");
        let path = dir.join("session.json");
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_SESSION_BYTES + 1).unwrap();
        drop(file);
        match SessionFile::load(&path) {
            SessionLoad::Failed {
                message,
                incompatible,
            } => {
                assert!(!incompatible);
                assert!(message.contains("limit"), "{message}");
            }
            other => panic!("unexpected {other:?}"),
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn loading_reports_skipped_scrubbed_and_truncated_tabs() {
        let dir = temp_dir("notes");
        let path = dir.join("session.json");
        let mut tabs = vec![
            SessionTab {
                url: "https://user:pw@example.com/a".into(),
                ..Default::default()
            },
            SessionTab {
                url: "file:///etc/passwd".into(),
                ..Default::default()
            },
            SessionTab {
                url: "browser://newtab/".into(),
                ..Default::default()
            },
        ];
        for index in 0..(MAX_SESSION_TABS + 4) {
            tabs.push(SessionTab {
                url: format!("https://site{index}.example/"),
                ..Default::default()
            });
        }
        let total = tabs.len();
        let file = SessionFile {
            version: SESSION_VERSION,
            active: 0,
            tabs,
        };
        fs::write(&path, serde_json::to_string(&file).unwrap()).unwrap();
        match SessionFile::load(&path) {
            SessionLoad::Loaded { session, notes } => {
                assert_eq!(session.tabs.len(), MAX_SESSION_TABS);
                assert_eq!(session.tabs[0].url, "https://example.com/a");
                let all = notes.join("\n");
                assert!(all.contains(&format!("{total} tabs")), "{all}");
                assert!(all.contains("2 saved tabs were skipped"), "{all}");
                assert!(
                    all.contains("credentials were removed from 1 saved URL"),
                    "{all}"
                );
            }
            other => panic!("unexpected {other:?}"),
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn saved_files_are_owner_only_and_leave_no_temp_behind() {
        use std::os::unix::fs::PermissionsExt;
        let base = temp_dir("perms");
        let dir = base.join("altrum");
        let path = dir.join("session.json");
        SessionFile::default().save(&path).unwrap();
        let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700, "dir mode {dir_mode:o}");
        assert_eq!(file_mode, 0o600, "file mode {file_mode:o}");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(leftovers.len(), 1, "unexpected files: {leftovers:?}");
        assert_eq!(leftovers[0], "session.json");
        let _ = fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn a_predictable_temp_path_is_never_touched() {
        use std::os::unix::fs::PermissionsExt;
        let base = temp_dir("predictable");
        let dir = base.join("altrum");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        // Something else already sits at the predictable name, both as a
        // file others can write and as a symlink to a victim file. The save
        // must use its own fresh temporary file and leave both alone.
        let victim = base.join("victim.txt");
        fs::write(&victim, "do not touch").unwrap();
        fs::set_permissions(&victim, fs::Permissions::from_mode(0o644)).unwrap();
        let predictable = dir.join("session.json.tmp");
        std::os::unix::fs::symlink(&victim, &predictable).unwrap();
        SessionFile {
            active: 0,
            tabs: vec![SessionTab {
                url: "https://example.com/".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
        .save(&path)
        .unwrap();
        assert_eq!(fs::read_to_string(&victim).unwrap(), "do not touch");
        assert!(fs::symlink_metadata(&predictable)
            .unwrap()
            .file_type()
            .is_symlink());
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // The stale predictable file is not part of the session and is ignored.
        assert!(matches!(
            SessionFile::load(&path),
            SessionLoad::Loaded { session, .. } if session.tabs.len() == 1
        ));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn concurrent_saves_never_interleave_or_leave_temps_behind() {
        use std::sync::{Arc, Barrier};
        let base = temp_dir("concurrent");
        let dir = base.join("altrum");
        let path = dir.join("session.json");
        let workers = 8usize;
        let barrier = Arc::new(Barrier::new(workers));
        let mut handles = Vec::new();
        for worker in 0..workers {
            let path = path.clone();
            let barrier = barrier.clone();
            handles.push(std::thread::spawn(move || {
                // Each writer always writes a session whose first tab URL and
                // tab count uniquely identify that writer and write attempt.
                for round in 0..40 {
                    let tabs = (0..=(worker % 7 + round % 5))
                        .map(|i| SessionTab {
                            url: format!("https://w{worker}-r{round}-t{i}.example/"),
                            title: Some("x".repeat(160)),
                            pinned: i % 2 == 0,
                            zoom: Some(1.0 + (i as f64) / 10.0),
                        })
                        .collect::<Vec<_>>();
                    let session = SessionFile {
                        version: SESSION_VERSION,
                        active: usize::MAX / 2,
                        tabs,
                    };
                    if round == 0 {
                        // Maximise overlap: every writer starts together.
                        barrier.wait();
                    }
                    session.save(&path).unwrap();
                    // Every intermediate file, whenever read, is one complete
                    // session from exactly one writer.
                    match SessionFile::load(&path) {
                        SessionLoad::Loaded { session, notes } => {
                            assert!(notes.is_empty(), "{notes:?}");
                            assert!(!session.tabs.is_empty());
                            let first = &session.tabs[0].url;
                            assert!(first.starts_with("https://w"), "{first}");
                        }
                        other => panic!("observed a non-session file: {other:?}"),
                    }
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["session.json".to_string()],
            "leftovers: {names:?}"
        );
        let final_session = match SessionFile::load(&path) {
            SessionLoad::Loaded { session, .. } => session,
            other => panic!("final file is not a valid session: {other:?}"),
        };
        // The last writer was allowed to replace the file only as a whole.
        assert!(final_session.tabs.len() <= 12);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_leftover_partial_temp_from_an_interrupted_write_is_ignored() {
        let base = temp_dir("partial");
        let dir = base.join("altrum");
        let path = dir.join("session.json");
        let good = SessionFile {
            active: 0,
            tabs: vec![SessionTab {
                url: "https://good.example/".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        good.save(&path).unwrap();
        // A crash mid-write can only leave the writer's own uniquely named
        // temp file behind; the real file is still the previous valid one.
        let partial = dir.join("session.json.tmp.4242.0123456789abcdef");
        fs::write(
            &partial,
            "{\"version\": 1, \"tabs\": [{\"url\": \"https://par",
        )
        .unwrap();
        match SessionFile::load(&path) {
            SessionLoad::Loaded { session, notes } => {
                assert_eq!(session, good);
                assert!(notes.is_empty());
            }
            other => panic!("unexpected {other:?}"),
        }
        let changed = SessionFile {
            active: 0,
            tabs: vec![SessionTab {
                url: "https://next.example/".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        changed.save(&path).unwrap();
        assert!(partial.exists(), "another writer's file is not deleted");
        assert!(matches!(
            SessionFile::load(&path),
            SessionLoad::Loaded { session, .. } if session.tabs[0].url == "https://next.example/"
        ));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn malformed_individual_tab_records_are_skipped_and_valid_ones_preserved() {
        let dir = temp_dir("malformed-records");
        let path = dir.join("session.json");
        fs::write(
            &path,
            r#"{
                "version": 1,
                "active": 0,
                "tabs": [
                    {"url": "https://one.example/", "title": "One", "pinned": true, "zoom": 1.25},
                    {"url": 42, "pinned": "yes"},
                    "not an object",
                    null,
                    {"url": "https://two.example/", "title": "Two", "zoom": "big"},
                    {"url": "https://three.example/", "title": "Three", "zoom": 0.9},
                    {"url": "file:///etc/passwd"},
                    {"url": "https://four.example/", "title": 9}
                ]
            }"#,
        )
        .unwrap();
        match SessionFile::load(&path) {
            SessionLoad::Loaded { session, notes } => {
                let urls: Vec<_> = session.tabs.iter().map(|t| t.url.as_str()).collect();
                assert_eq!(
                    urls,
                    vec!["https://one.example/", "https://three.example/"],
                    "well-formed records survive their malformed neighbours"
                );
                assert!(session.tabs[0].pinned);
                assert_eq!(session.tabs[0].zoom, Some(1.25));
                assert_eq!(session.tabs[1].title.as_deref(), Some("Three"));
                let all = notes.join("\n");
                assert!(
                    all.contains("5 malformed saved tab entries were skipped"),
                    "{all}"
                );
                assert!(
                    all.contains("1 saved tab was skipped (not http(s) pages)"),
                    "{all}"
                );
            }
            other => panic!("unexpected {other:?}"),
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_version_is_detected_before_tab_records_are_parsed() {
        let dir = temp_dir("version-first");
        for (name, body) in [
            (
                "future-shape.json",
                r#"{"version": 7, "tabs": "this version stores tabs as an object", "active": {"tab": 3}}"#,
            ),
            (
                "future-records.json",
                r#"{"version": 2, "tabs": [{"url": "https://example.com/"}]}"#,
            ),
            ("future-fraction.json", r#"{"version": 1.5, "tabs": []}"#),
        ] {
            let path = dir.join(name);
            fs::write(&path, body).unwrap();
            match SessionFile::load(&path) {
                SessionLoad::Failed {
                    message,
                    incompatible,
                } => {
                    assert!(incompatible, "{name}: {message}");
                    assert!(
                        message.contains("newer than supported"),
                        "{name}: {message}"
                    );
                }
                other => panic!("{name}: unexpected {other:?}"),
            }
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                body,
                "{name}: untouched"
            );
        }
        let dir = temp_dir("version-invalid");
        for (name, body) in [
            ("string.json", r#"{"version": "2", "tabs": []}"#),
            ("negative.json", r#"{"version": -1, "tabs": []}"#),
            ("bool.json", r#"{"version": true, "tabs": []}"#),
        ] {
            let path = dir.join(name);
            fs::write(&path, body).unwrap();
            match SessionFile::load(&path) {
                SessionLoad::Failed {
                    message,
                    incompatible,
                } => {
                    assert!(!incompatible, "{name}: {message}");
                    assert!(message.contains("version"), "{name}: {message}");
                }
                other => panic!("{name}: unexpected {other:?}"),
            }
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn active_tab_is_remapped_when_entries_are_removed_or_shift() {
        let dir = temp_dir("active-remap");
        let load = |name: &str, body: &str| {
            let path = dir.join(name);
            fs::write(&path, body).unwrap();
            match SessionFile::load(&path) {
                SessionLoad::Loaded { session, notes } => (session, notes.join("\n")),
                other => panic!("{name}: unexpected {other:?}"),
            }
        };

        // Tab 2 (the active one) survives, invalid tab 1 is removed: the saved
        // index 2 must become 1, not stay 2 and point at nothing / get clamped.
        let (session, notes) = load(
            "before.json",
            r#"{"version": 1, "active": 2, "tabs": [
                {"url": "https://a.example/"},
                {"url": "file:///etc/passwd"},
                {"url": "https://c.example/"}
            ]}"#,
        );
        assert_eq!(session.tabs.len(), 2);
        assert_eq!(session.active, 1);
        assert_eq!(session.tabs[session.active].url, "https://c.example/");
        assert!(notes.contains("1 saved tab was skipped"), "{notes}");
        assert!(!notes.contains("active tab"), "{notes}");

        // The active record itself is malformed: choose the nearest surviving
        // tab before it, and say so.
        let (session, notes) = load(
            "active-malformed.json",
            r#"{"version": 1, "active": 2, "tabs": [
                {"url": "https://a.example/"},
                {"url": "https://b.example/"},
                {"url": 12345}
            ]}"#,
        );
        assert_eq!(session.tabs.len(), 2);
        assert_eq!(session.active, 1);
        assert_eq!(session.tabs[session.active].url, "https://b.example/");
        assert!(notes.contains("active tab was not usable"), "{notes}");

        // No surviving tab before the saved position: use the first survivor.
        let (session, notes) = load(
            "first-malformed.json",
            r#"{"version": 1, "active": 0, "tabs": [
                {"url": null},
                {"url": "https://b.example/"},
                {"url": "https://c.example/"}
            ]}"#,
        );
        assert_eq!(session.active, 0);
        assert_eq!(session.tabs[session.active].url, "https://b.example/");
        assert!(notes.contains("active tab was not usable"), "{notes}");

        // Active index pointing past the end still selects the last survivor.
        let (session, _) = load(
            "past-end.json",
            r#"{"version": 1, "active": 99, "tabs": [
                {"url": "https://a.example/"},
                {"url": "https://b.example/"}
            ]}"#,
        );
        assert_eq!(session.active, 1);
        assert_eq!(session.tabs[session.active].url, "https://b.example/");

        // An unreadable active value selects the first tab and is reported.
        let (session, notes) = load(
            "active-type.json",
            r#"{"version": 1, "active": "second", "tabs": [
                {"url": "https://a.example/"},
                {"url": "https://b.example/"}
            ]}"#,
        );
        assert_eq!(session.active, 0);
        assert!(notes.contains("active-tab index was invalid"), "{notes}");

        // The active tab was dropped only by the 256-tab limit: the last
        // restored tab is selected.
        let mut body = String::from(r#"{"version": 1, "active": 257, "tabs": ["#);
        for index in 0..258 {
            if index > 0 {
                body.push(',');
            }
            body.push_str(&format!(r#"{{"url": "https://s{index}.example/"}}"#));
        }
        body.push_str("]}");
        let (session, notes) = load("truncated.json", &body);
        assert_eq!(session.tabs.len(), MAX_SESSION_TABS);
        assert_eq!(session.active, MAX_SESSION_TABS - 1);
        assert!(
            notes.contains("only the first 256 were restored"),
            "{notes}"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn session_larger_than_the_load_limit_is_never_written() {
        let base = temp_dir("too-large");
        let dir = base.join("altrum");
        let path = dir.join("session.json");
        // Start with a valid previous session.
        let previous = SessionFile {
            active: 0,
            tabs: vec![SessionTab {
                url: "https://previous.example/".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        previous.save(&path).unwrap();
        // A single URL long enough to push the serialized form over 8 MiB.
        let huge = format!(
            "https://example.com/{}",
            "a".repeat(MAX_SESSION_BYTES as usize + 1024)
        );
        let oversized = SessionFile {
            version: SESSION_VERSION,
            active: 0,
            tabs: vec![SessionTab {
                url: huge,
                ..Default::default()
            }],
        };
        let error = oversized.to_json().unwrap_err();
        assert!(error.contains("limit"), "{error}");
        let error = oversized.save(&path).unwrap_err();
        assert!(error.contains("limit"), "{error}");
        // The previous valid session is intact and still loads.
        match SessionFile::load(&path) {
            SessionLoad::Loaded { session, .. } => assert_eq!(session, previous),
            other => panic!("unexpected {other:?}"),
        }
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "no temp left behind: {names:?}");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn move_aside_never_overwrites_an_existing_backup() {
        let dir = temp_dir("backup");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        let first_backup = dir.join("session.json.invalid");
        fs::write(&first_backup, "older backup").unwrap();

        fs::write(&path, "broken one").unwrap();
        let backup = move_aside(&path).unwrap();
        assert_eq!(backup, dir.join("session.json.invalid.1"));
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "broken one");
        assert_eq!(fs::read_to_string(&first_backup).unwrap(), "older backup");

        fs::write(&path, "broken two").unwrap();
        let backup = move_aside(&path).unwrap();
        assert_eq!(backup, dir.join("session.json.invalid.2"));
        assert_eq!(fs::read_to_string(&backup).unwrap(), "broken two");
        assert_eq!(fs::read_to_string(&first_backup).unwrap(), "older backup");
        assert_eq!(
            fs::read_to_string(dir.join("session.json.invalid.1")).unwrap(),
            "broken one"
        );

        // With no existing backup, the plain name is used.
        let other = dir.join("other.json");
        fs::write(&other, "x").unwrap();
        assert_eq!(move_aside(&other).unwrap(), dir.join("other.json.invalid"));
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn profile_session_lock_is_exclusive_and_released_on_drop() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("lock");
        let path = dir.join("session.json.lock");
        let first = SessionLock::try_acquire(&path).unwrap();
        assert!(first.is_some());
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // A second acquisition (another open file description, as another
        // process would have) must be refused while the first is held.
        assert!(SessionLock::try_acquire(&path).unwrap().is_none());
        drop(first);
        let second = SessionLock::try_acquire(&path).unwrap();
        assert!(
            second.is_some(),
            "lock is released when the holder drops it"
        );
        assert!(SessionLock::try_acquire(&path).unwrap().is_none());
        drop(second);
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_failure_does_not_clobber_the_previous_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("readonly");
        let path = dir.join("session.json");
        SessionFile::default().save(&path).unwrap();
        let before = fs::read_to_string(&path).unwrap();
        // Make the directory read-only so the temp file cannot be created.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
        let result = SessionFile {
            active: 1,
            tabs: vec![SessionTab {
                url: "https://example.com/".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
        .save(&path);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        // Running as root ignores permission bits; only assert when it failed.
        if result.is_err() {
            assert_eq!(fs::read_to_string(&path).unwrap(), before);
            let leftovers: Vec<_> = fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            assert_eq!(leftovers, vec![std::ffi::OsString::from("session.json")]);
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn exit_coordinator_clears_only_for_the_last_normal_window_and_survives_retries() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("exitcoord");
        let lock = dir.join("exit-lock");
        let gate = dir.join("exit-close.gate");
        let pending = dir.join("clear-on-exit.pending");
        let open = |dir: &Path| {
            ExitCoordinator::acquire(
                &dir.join("exit-lock"),
                &dir.join("exit-close.gate"),
                &dir.join("clear-on-exit.pending"),
            )
            .unwrap()
        };
        let mut first = ExitCoordinator::acquire(&lock, &gate, &pending).unwrap();
        let mut second = ExitCoordinator::acquire(&lock, &gate, &pending).unwrap();
        assert!(!first.has_pending().unwrap());

        // First window closes while the second is still open: it is NOT last,
        // so it only records the pending request and leaves the shared set.
        {
            let g = first.lock_gate().unwrap();
            assert!(!first.try_become_last().unwrap());
            first.mark_pending().unwrap();
            drop(g);
        }
        drop(first);
        assert!(second.has_pending().unwrap());
        for path in [&lock, &gate, &pending] {
            let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{}", path.display());
        }

        // The last window sees the pending marker and becomes last.
        {
            let g = second.lock_gate().unwrap();
            assert!(second.try_become_last().unwrap());
            assert!(second.has_pending().unwrap());
            second.clear_pending().unwrap();
            assert!(!second.has_pending().unwrap());
            // Gate is normally dropped once the clear starts.
            drop(g);
        }

        // A failed clear re-joins the shared set: this window stays open and
        // blocks another instance from becoming "last" while it is alive.
        second.reacquire_shared().unwrap();
        let mut third = open(&dir);
        {
            let g = third.lock_gate().unwrap();
            assert!(
                !third.try_become_last().unwrap(),
                "the still-open failed window keeps another from clearing"
            );
            drop(g);
        }
        drop(third);
        {
            let g = second.lock_gate().unwrap();
            assert!(second.try_become_last().unwrap());
            drop(g);
        }
        drop(second);

        // Stale pending marker after every instance died (for example a crash
        // mid-clear): the next last window still honours it.
        let fourth = open(&dir);
        fourth.mark_pending().unwrap();
        drop(fourth);
        let mut fifth = open(&dir);
        {
            let g = fifth.lock_gate().unwrap();
            assert!(fifth.try_become_last().unwrap());
            assert!(fifth.has_pending().unwrap());
            fifth.clear_pending().unwrap();
            assert!(!fifth.has_pending().unwrap());
            drop(g);
        }
        drop(fifth);

        // With no pending request, the last window that becomes last has
        // nothing to clear.
        let mut sixth = open(&dir);
        {
            let g = sixth.lock_gate().unwrap();
            assert!(sixth.try_become_last().unwrap());
            assert!(!sixth.has_pending().unwrap());
            drop(g);
        }
        drop(sixth);
        let _ = fs::remove_dir_all(dir);
    }
}
