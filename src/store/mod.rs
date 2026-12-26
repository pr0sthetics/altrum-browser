//! SQLite persistence for history, bookmarks and download history.
//!
//! # Why SQLite
//!
//! History search needs case-insensitive substring matching across several
//! terms ordered by recency over tens of thousands of rows, plus atomic
//! multi-row imports and safe concurrent access from several Bowser
//! instances. A bundled SQLite (via `rusqlite`) gives indexed queries,
//! transactions, rollback-journal durability and cross-process locking in a
//! single well-audited dependency, with no server to run. The database file
//! lives at
//! `$XDG_DATA_HOME/bowser/bowser.db` inside the owner-only app data directory.
//!
//! # Schema and compatibility
//!
//! `PRAGMA user_version` is the authoritative schema version. Opening a file
//! with a *newer* version leaves it untouched and disables persistence for
//! this run. A file that is not a SQLite database, fails `PRAGMA quick_check`
//! or contains foreign tables at version 0 is moved aside (never overwritten,
//! never deleted) and a fresh database is created. Older versions are migrated
//! in order by [`migrate`].
//!
//! Every query filters history by `scope`; Phase 2 writes and reads only
//! `'normal'`, leaving the column in place for private-context exclusion.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rusqlite::{params, Connection, ErrorCode, OptionalExtension};

use crate::bookmarks::{self, Bookmark, BookmarkDraft, ImportSummary, MAX_BOOKMARKS};
use crate::downloads::{DownloadRecord, DownloadState, NewDownload};
use crate::history::{self, HistoryEntry, Scope};

/// Current schema version stored in `PRAGMA user_version`.
///
/// Version 2 adds download ownership (`downloads.owner`), the
/// `instances` heartbeat table and the `permissions` table.
pub const SCHEMA_VERSION: i32 = 2;
/// Seconds without a heartbeat after which a remote/unknown instance is
/// considered gone (only used where /proc is unavailable; on Linux the
/// process start token decides).
pub const INSTANCE_STALE_SECS: i64 = 120;
/// Download history rows kept; older finished rows are pruned.
pub const MAX_DOWNLOAD_ROWS: usize = 500;
/// Upper bound for any list query issued by the UI.
pub const MAX_LIST_LIMIT: usize = 500;

const SCHEMA_V1: &str = r#"
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    url         TEXT NOT NULL,
    title       TEXT NOT NULL DEFAULT '',
    visit_count INTEGER NOT NULL DEFAULT 1,
    first_visit INTEGER NOT NULL,
    last_visit  INTEGER NOT NULL,
    scope       TEXT NOT NULL DEFAULT 'normal',
    UNIQUE (url, scope)
);
CREATE INDEX history_scope_last_visit ON history (scope, last_visit DESC);

CREATE TABLE bookmarks (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    url     TEXT NOT NULL UNIQUE,
    title   TEXT NOT NULL,
    folder  TEXT NOT NULL DEFAULT '',
    tags    TEXT NOT NULL DEFAULT '',
    created INTEGER NOT NULL,
    updated INTEGER NOT NULL
);
CREATE INDEX bookmarks_folder ON bookmarks (folder, title);

CREATE TABLE downloads (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    url            TEXT NOT NULL,
    origin         TEXT NOT NULL DEFAULT '',
    filename       TEXT NOT NULL,
    path           TEXT NOT NULL DEFAULT '',
    state          TEXT NOT NULL,
    reason         TEXT NOT NULL DEFAULT '',
    bytes_total    INTEGER NOT NULL DEFAULT 0,
    bytes_received INTEGER NOT NULL DEFAULT 0,
    started_at     INTEGER NOT NULL,
    finished_at    INTEGER,
    scope          TEXT NOT NULL DEFAULT 'normal'
);
CREATE INDEX downloads_started ON downloads (started_at DESC, id DESC);
"#;

/// Migration 1 -> 2: explicit download ownership, live-instance registry and
/// stored website permission decisions. Runs inside one transaction.
const SCHEMA_V2: &str = r#"
ALTER TABLE downloads ADD COLUMN owner TEXT NOT NULL DEFAULT '';

CREATE TABLE instances (
    id           TEXT PRIMARY KEY,
    pid          INTEGER NOT NULL,
    proc_start   TEXT NOT NULL DEFAULT '',
    started_at   INTEGER NOT NULL,
    heartbeat_at INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE permissions (
    origin     TEXT NOT NULL,
    kind       TEXT NOT NULL,
    decision   TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (origin, kind)
) WITHOUT ROWID;
CREATE INDEX instances_heartbeat ON instances (heartbeat_at);
"#;

/// Outcome of trying to open the browser database at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreStatus {
    /// Existing database opened and checked.
    Opened,
    /// A fresh database was created.
    Created,
    /// The old file was unusable; it was kept as a backup and a fresh
    /// database was created. The message names the backup path.
    Recovered(String),
    /// The file belongs to a newer Bowser; it was left untouched and no
    /// database is available this run.
    Incompatible(String),
    /// Persistence is unavailable for another reason (permissions, busy
    /// lock, ...). The browser keeps working without saving history.
    Unavailable(String),
}

impl StoreStatus {
    /// Short machine-readable label used by the settings/storage UI.
    pub fn label(&self) -> &'static str {
        match self {
            StoreStatus::Opened => "opened",
            StoreStatus::Created => "created",
            StoreStatus::Recovered(_) => "recovered",
            StoreStatus::Incompatible(_) => "incompatible",
            StoreStatus::Unavailable(_) => "unavailable",
        }
    }

    /// User-facing notice for startup, if any.
    pub fn notice(&self) -> Option<String> {
        match self {
            StoreStatus::Opened | StoreStatus::Created => None,
            StoreStatus::Recovered(message)
            | StoreStatus::Incompatible(message)
            | StoreStatus::Unavailable(message) => Some(message.clone()),
        }
    }
}

fn db_err(error: rusqlite::Error) -> String {
    match &error {
        rusqlite::Error::SqliteFailure(failure, _)
            if matches!(
                failure.code,
                ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked
            ) =>
        {
            "browser database is busy (another Bowser may be writing); try again".into()
        }
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.code == ErrorCode::ReadOnly
                || failure.code == ErrorCode::PermissionDenied =>
        {
            "browser database is not writable (check permissions on the data directory)".into()
        }
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::DiskFull => {
            "browser database write failed (disk full or I/O error)".into()
        }
        _ => format!("browser database error: {error}"),
    }
}

fn is_corruption(error: &rusqlite::Error) -> bool {
    match error {
        rusqlite::Error::SqliteFailure(failure, _) => matches!(
            failure.code,
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
        ),
        _ => false,
    }
}

/// One stored website-permission decision ("always allow" or "always deny").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionRecord {
    pub origin: String,
    pub kind: String,
    pub decision: String,
    pub updated_at: i64,
}

/// Handle to the browser database. Cheap to clone; all clones share one
/// connection and must stay on the thread that opened it.
#[derive(Clone)]
pub struct Store {
    conn: Rc<RefCell<Connection>>,
    path: PathBuf,
}

impl Store {
    /// Open (or create) the database at `path`.
    ///
    /// Returns `(None, status)` when persistence must not be used this run:
    /// a newer-schema file or an unusable location. A corrupt file is moved
    /// aside and replaced, returning `(Some(store), StoreStatus::Recovered)`.
    pub fn open(path: &Path) -> (Option<Store>, StoreStatus) {
        let existed = match fs::symlink_metadata(path) {
            Ok(meta) => {
                if !meta.is_file() {
                    return (
                        None,
                        StoreStatus::Unavailable(format!(
                            "{} is not a regular file; history, bookmarks and downloads will not be saved",
                            path.display()
                        )),
                    );
                }
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => {
                return (
                    None,
                    StoreStatus::Unavailable(format!(
                        "could not read {} ({error}); history, bookmarks and downloads will not be saved",
                        path.display()
                    )),
                )
            }
        };
        if let Some(parent) = path.parent() {
            if let Err(error) = crate::storage::ensure_private_dir(parent) {
                return (
                    None,
                    StoreStatus::Unavailable(format!(
                        "browser data directory unavailable ({error}); history, bookmarks and downloads will not be saved"
                    )),
                );
            }
        }

        // First attempt: open the existing file (or create it) and inspect it.
        let first = inspect_and_prepare(path, existed);
        match first {
            Ok(Prepared::Ready(conn, status)) => {
                restrict_permissions(path);
                (
                    Some(Store {
                        conn: Rc::new(RefCell::new(conn)),
                        path: path.to_path_buf(),
                    }),
                    status,
                )
            }
            Ok(Prepared::Incompatible(message)) => (None, StoreStatus::Incompatible(message)),
            Ok(Prepared::Unavailable(message)) => (None, StoreStatus::Unavailable(message)),
            Err(Corrupt(detail)) => {
                // Move the unusable file (and its WAL/SHM sidecars) aside so a
                // fresh database can be created; never overwrite the original.
                let mut backup: Option<PathBuf> = None;
                let mut backup_error: Option<String> = None;
                match crate::storage::move_aside_append(path, ".invalid") {
                    Ok(moved) => backup = Some(moved),
                    Err(error) => backup_error = Some(error),
                }
                if backup.is_some() {
                    for suffix in ["-wal", "-shm"] {
                        let mut sidecar = path.as_os_str().to_os_string();
                        sidecar.push(suffix);
                        let sidecar = PathBuf::from(sidecar);
                        if fs::symlink_metadata(&sidecar).is_ok() {
                            // `bowser.db-wal` -> `bowser.db-wal.invalid`.
                            let _ = crate::storage::move_aside_append(&sidecar, ".invalid");
                        }
                    }
                }
                let message = match (&backup, &backup_error) {
                    (Some(moved), _) => format!(
                        "browser data was not usable ({detail}); starting fresh, old file kept as {}",
                        moved.display()
                    ),
                    (None, Some(error)) => format!(
                        "browser data was not usable ({detail}); starting fresh, but the old file could not be moved aside ({error}) and will not be overwritten"
                    ),
                    (None, None) => format!("browser data was not usable ({detail})"),
                };
                if backup.is_none() {
                    return (None, StoreStatus::Unavailable(message));
                }
                match inspect_and_prepare(path, false) {
                    Ok(Prepared::Ready(conn, _)) => {
                        restrict_permissions(path);
                        (
                            Some(Store {
                                conn: Rc::new(RefCell::new(conn)),
                                path: path.to_path_buf(),
                            }),
                            StoreStatus::Recovered(message),
                        )
                    }
                    Ok(Prepared::Incompatible(message)) | Ok(Prepared::Unavailable(message)) => {
                        (None, StoreStatus::Unavailable(message))
                    }
                    Err(Corrupt(detail)) => (
                        None,
                        StoreStatus::Unavailable(format!(
                            "could not create a browser database ({detail}); history, bookmarks and downloads will not be saved"
                        )),
                    ),
                }
            }
        }
    }

    /// Path of the database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    // --- history -------------------------------------------------------------

    /// Record one committed visit to `url` in `scope`. Increments the visit
    /// count of an existing record, refreshes a non-empty title and bumps
    /// `last_visit`. Returns the row id, or `None` when the URL is not an
    /// `http(s)` page (internal pages, `about:blank`, malformed input).
    pub fn record_visit(
        &self,
        url: &str,
        title: &str,
        scope: Scope,
        now: i64,
    ) -> Result<Option<i64>, String> {
        let Some(url) = history::normalize_url(url) else {
            return Ok(None);
        };
        let title = history::normalize_title(title);
        let conn = self.conn.borrow();
        let id = conn
            .query_row(
                "INSERT INTO history (url, title, visit_count, first_visit, last_visit, scope)
                 VALUES (?1, ?2, 1, ?3, ?3, ?4)
                 ON CONFLICT(url, scope) DO UPDATE SET
                     visit_count = visit_count + 1,
                     last_visit = excluded.last_visit,
                     title = CASE WHEN excluded.title <> '' THEN excluded.title ELSE history.title END
                 RETURNING id",
                params![url, title, now, scope.as_str()],
                |row| row.get::<_, i64>(0),
            )
            .map_err(db_err)?;
        Ok(Some(id))
    }

    /// Refresh the stored title of an already recorded page. Engines often
    /// report the document title only after the load-finished signal, when
    /// the visit has already been stored under its domain fallback. A blank
    /// title is ignored so a page that cleared its title keeps the last one.
    /// Returns the number of rows changed (0 when the URL was never recorded).
    pub fn update_history_title(
        &self,
        url: &str,
        title: &str,
        scope: Scope,
    ) -> Result<usize, String> {
        let Some(url) = history::normalize_url(url) else {
            return Ok(0);
        };
        let title = history::normalize_title(title);
        if title.is_empty() {
            return Ok(0);
        }
        let conn = self.conn.borrow();
        conn.execute(
            "UPDATE history SET title = ?1 WHERE url = ?2 AND scope = ?3",
            params![title, url, scope.as_str()],
        )
        .map_err(db_err)
    }

    /// Search history in `scope`: every whitespace-separated term must appear
    /// in the title or URL (`LIKE`, ASCII case-insensitive). Newest first.
    pub fn search_history(
        &self,
        query: &str,
        limit: usize,
        scope: Scope,
    ) -> Result<Vec<HistoryEntry>, String> {
        let limit = limit.clamp(1, MAX_LIST_LIMIT) as i64;
        let terms = history::query_terms(query);
        let mut sql = String::from(
            "SELECT id, url, title, visit_count, first_visit, last_visit FROM history WHERE scope = ?",
        );
        let mut args: Vec<rusqlite::types::Value> = vec![scope.as_str().to_string().into()];
        for term in &terms {
            // bowser_fold is Unicode lowercasing (SQLite LIKE folds ASCII only).
            sql.push_str(
                " AND (bowser_fold(title) LIKE ? ESCAPE '\\' OR bowser_fold(url) LIKE ? ESCAPE '\\')",
            );
            let pattern = history::like_pattern(term);
            args.push(pattern.clone().into());
            args.push(pattern.into());
        }
        sql.push_str(" ORDER BY last_visit DESC, id DESC LIMIT ?");
        args.push(limit.into());
        let conn = self.conn.borrow();
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(args), history_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Delete one history entry. Returns true when a row was removed.
    pub fn delete_history(&self, id: i64) -> Result<bool, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute("DELETE FROM history WHERE id = ?1", params![id])
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    /// Remove every history entry in `scope`. Returns the number removed.
    pub fn clear_history(&self, scope: Scope) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute(
                "DELETE FROM history WHERE scope = ?1",
                params![scope.as_str()],
            )
            .map_err(db_err)?;
        Ok(changed)
    }

    /// Remove entries whose last visit is older than `cutoff`. Returns the
    /// number removed.
    pub fn prune_history(&self, cutoff: i64, scope: Scope) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute(
                "DELETE FROM history WHERE scope = ?1 AND last_visit < ?2",
                params![scope.as_str(), cutoff],
            )
            .map_err(db_err)?;
        Ok(changed)
    }

    /// Total number of history rows in `scope` (used by tests and settings).
    pub fn history_count(&self, scope: Scope) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM history WHERE scope = ?1",
                params![scope.as_str()],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        Ok(count.max(0) as usize)
    }

    /// Every history entry in `scope`, newest first, for user-requested
    /// exports (no artificial list limit; capped at 100 000 rows).
    pub fn export_history(&self, scope: Scope) -> Result<Vec<HistoryEntry>, String> {
        let conn = self.conn.borrow();
        let mut stmt = conn
            .prepare(
                "SELECT id, url, title, visit_count, first_visit, last_visit FROM history
                 WHERE scope = ?1 ORDER BY last_visit DESC, id DESC LIMIT 100000",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![scope.as_str()], history_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    // --- bookmarks -----------------------------------------------------------

    /// Total number of bookmarks.
    pub fn bookmark_count(&self) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM bookmarks", [], |row| row.get(0))
            .map_err(db_err)?;
        Ok(count.max(0) as usize)
    }

    /// Every bookmark, ordered by folder then title (case-insensitive for
    /// ASCII, which is all SQLite's `NOCASE` collation covers).
    pub fn all_bookmarks(&self) -> Result<Vec<Bookmark>, String> {
        let conn = self.conn.borrow();
        let mut stmt = conn
            .prepare(
                "SELECT id, url, title, folder, tags, created, updated FROM bookmarks
                 ORDER BY folder COLLATE NOCASE, title COLLATE NOCASE, id",
            )
            .map_err(db_err)?;
        let rows = stmt.query_map([], bookmark_from_row).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Search bookmarks by title, URL, folder or tags. Every term must match
    /// at least one of those fields.
    pub fn search_bookmarks(&self, query: &str, limit: usize) -> Result<Vec<Bookmark>, String> {
        let limit = limit.clamp(1, MAX_LIST_LIMIT) as i64;
        let terms = history::query_terms(query);
        let mut sql = String::from(
            "SELECT id, url, title, folder, tags, created, updated FROM bookmarks WHERE 1 = 1",
        );
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        for term in &terms {
            sql.push_str(
                " AND (bowser_fold(title) LIKE ? ESCAPE '\\' OR bowser_fold(url) LIKE ? ESCAPE '\\' OR bowser_fold(folder) LIKE ? ESCAPE '\\' OR bowser_fold(tags) LIKE ? ESCAPE '\\')",
            );
            let pattern = history::like_pattern(term);
            for _ in 0..4 {
                args.push(pattern.clone().into());
            }
        }
        sql.push_str(
            " ORDER BY (folder = '') DESC, folder COLLATE NOCASE, title COLLATE NOCASE, id LIMIT ?",
        );
        args.push(limit.into());
        let conn = self.conn.borrow();
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(args), bookmark_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn bookmark_by_url(&self, url: &str) -> Result<Option<Bookmark>, String> {
        let Some(url) = crate::privacy::session_url(url) else {
            return Ok(None);
        };
        let conn = self.conn.borrow();
        conn.query_row(
            "SELECT id, url, title, folder, tags, created, updated FROM bookmarks WHERE url = ?1",
            params![url],
            bookmark_from_row,
        )
        .optional()
        .map_err(db_err)
    }

    pub fn bookmark_by_id(&self, id: i64) -> Result<Option<Bookmark>, String> {
        let conn = self.conn.borrow();
        conn.query_row(
            "SELECT id, url, title, folder, tags, created, updated FROM bookmarks WHERE id = ?1",
            params![id],
            bookmark_from_row,
        )
        .optional()
        .map_err(db_err)
    }

    /// Insert a validated draft. The URL must not already be bookmarked.
    pub fn insert_bookmark(&self, draft: &BookmarkDraft, now: i64) -> Result<Bookmark, String> {
        let conn = self.conn.borrow();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM bookmarks", [], |row| row.get(0))
            .map_err(db_err)?;
        if count >= MAX_BOOKMARKS as i64 {
            return Err(format!(
                "bookmark limit reached ({MAX_BOOKMARKS}); delete or export some first"
            ));
        }
        let tags = draft.tags.join(" ");
        match conn.execute(
            "INSERT INTO bookmarks (url, title, folder, tags, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![draft.url, draft.title, draft.folder, tags, now],
        ) {
            Ok(_) => {}
            Err(error) => {
                return Err(if is_unique_violation(&error) {
                    "that address is already bookmarked".into()
                } else {
                    db_err(error)
                })
            }
        }
        let id = conn.last_insert_rowid();
        Ok(Bookmark {
            id,
            url: draft.url.clone(),
            title: draft.title.clone(),
            folder: draft.folder.clone(),
            tags: draft.tags.clone(),
            created: now,
            updated: now,
        })
    }

    /// Update title, URL, folder and tags of an existing bookmark. Returns
    /// false when `id` no longer exists.
    pub fn update_bookmark(
        &self,
        id: i64,
        draft: &BookmarkDraft,
        now: i64,
    ) -> Result<bool, String> {
        let conn = self.conn.borrow();
        let tags = draft.tags.join(" ");
        match conn.execute(
            "UPDATE bookmarks SET url = ?1, title = ?2, folder = ?3, tags = ?4, updated = ?5 WHERE id = ?6",
            params![draft.url, draft.title, draft.folder, tags, now, id],
        ) {
            Ok(changed) => Ok(changed > 0),
            Err(error) => Err(if is_unique_violation(&error) {
                "another bookmark already uses that address".into()
            } else {
                db_err(error)
            }),
        }
    }

    pub fn delete_bookmark(&self, id: i64) -> Result<bool, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute("DELETE FROM bookmarks WHERE id = ?1", params![id])
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    /// Merge imported drafts in one transaction: existing URLs are skipped
    /// and the bookmark limit is respected.
    pub fn import_bookmarks(
        &self,
        drafts: &[BookmarkDraft],
        now: i64,
    ) -> Result<ImportSummary, String> {
        let mut conn = self.conn.borrow_mut();
        let tx = conn.transaction().map_err(db_err)?;
        let mut summary = ImportSummary::default();
        let mut count: i64 = tx
            .query_row("SELECT COUNT(*) FROM bookmarks", [], |row| row.get(0))
            .map_err(db_err)?;
        {
            let mut exists = tx
                .prepare("SELECT 1 FROM bookmarks WHERE url = ?1")
                .map_err(db_err)?;
            let mut insert = tx
                .prepare(
                    "INSERT INTO bookmarks (url, title, folder, tags, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                )
                .map_err(db_err)?;
            for draft in drafts {
                let found: Option<i64> = exists
                    .query_row(params![draft.url], |row| row.get(0))
                    .optional()
                    .map_err(db_err)?;
                if found.is_some() {
                    summary.skipped_existing += 1;
                    continue;
                }
                if count >= MAX_BOOKMARKS as i64 {
                    summary.limited += 1;
                    continue;
                }
                insert
                    .execute(params![
                        draft.url,
                        draft.title,
                        draft.folder,
                        draft.tags.join(" "),
                        now
                    ])
                    .map_err(db_err)?;
                count += 1;
                summary.added += 1;
            }
        }
        tx.commit().map_err(db_err)?;
        Ok(summary)
    }

    /// Render every bookmark as a Netscape bookmark HTML document.
    pub fn export_bookmarks(&self, now: i64) -> Result<String, String> {
        let all = self.all_bookmarks()?;
        Ok(bookmarks::export_html(&all, now))
    }

    // --- downloads -----------------------------------------------------------

    /// Insert a new download row in state `downloading` without an owner.
    /// Rows without an owner belong to no running instance and are treated as
    /// orphans by the next startup sweep.
    pub fn insert_download(&self, new: &NewDownload) -> Result<i64, String> {
        self.insert_download_owned(new, "")
    }

    /// Insert a new download row owned by the live instance `owner`. Another
    /// instance starting at the same time must never mark it interrupted.
    pub fn insert_download_owned(&self, new: &NewDownload, owner: &str) -> Result<i64, String> {
        let conn = self.conn.borrow();
        conn.execute(
            "INSERT INTO downloads (url, origin, filename, path, state, bytes_total, bytes_received, started_at, scope, owner)
             VALUES (?1, ?2, ?3, ?4, 'downloading', ?5, 0, ?6, 'normal', ?7)",
            params![
                new.url,
                new.origin,
                new.filename,
                new.path,
                new.bytes_total as i64,
                new.started_at,
                owner
            ],
        )
        .map_err(db_err)?;
        Ok(conn.last_insert_rowid())
    }

    /// Update progress of an active download. A zero `total` keeps the
    /// previously known total (the size may only be known after headers).
    pub fn update_download_progress(
        &self,
        id: i64,
        received: u64,
        total: u64,
    ) -> Result<(), String> {
        let conn = self.conn.borrow();
        conn.execute(
            "UPDATE downloads SET bytes_received = ?1,
                 bytes_total = CASE WHEN ?2 > 0 THEN ?2 ELSE bytes_total END
             WHERE id = ?3 AND state = 'downloading'",
            params![received as i64, total as i64, id],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Move a download to a terminal state. Progress figures and the final
    /// path are recorded when provided.
    #[allow(clippy::too_many_arguments)]
    /// Remember the destination chosen for a download (file name as saved
    /// and absolute path) while it is still downloading.
    pub fn set_download_destination(
        &self,
        id: i64,
        filename: &str,
        path: &str,
    ) -> Result<(), String> {
        let conn = self.conn.borrow();
        conn.execute(
            "UPDATE downloads SET filename = ?1, path = ?2 WHERE id = ?3 AND state = 'downloading'",
            params![filename, path, id],
        )
        .map_err(db_err)?;
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn finish_download(
        &self,
        id: i64,
        state: DownloadState,
        received: u64,
        total: u64,
        path: Option<&str>,
        reason: &str,
        finished_at: i64,
    ) -> Result<(), String> {
        let conn = self.conn.borrow();
        conn.execute(
            "UPDATE downloads SET state = ?1, bytes_received = ?2,
                 bytes_total = CASE WHEN ?3 > 0 THEN ?3 ELSE bytes_total END,
                 path = COALESCE(?4, path), reason = ?5, finished_at = ?6
             WHERE id = ?7",
            params![
                state.as_str(),
                received as i64,
                total as i64,
                path,
                reason,
                finished_at,
                id
            ],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Newest first.
    pub fn list_downloads(&self, limit: usize) -> Result<Vec<DownloadRecord>, String> {
        let limit = limit.clamp(1, MAX_LIST_LIMIT) as i64;
        let conn = self.conn.borrow();
        let mut stmt = conn
            .prepare(
                "SELECT id, url, origin, filename, path, state, reason, bytes_total, bytes_received, started_at, finished_at
                 FROM downloads ORDER BY started_at DESC, id DESC LIMIT ?1",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![limit], download_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn download_by_id(&self, id: i64) -> Result<Option<DownloadRecord>, String> {
        let conn = self.conn.borrow();
        conn.query_row(
            "SELECT id, url, origin, filename, path, state, reason, bytes_total, bytes_received, started_at, finished_at
             FROM downloads WHERE id = ?1",
            params![id],
            download_from_row,
        )
        .optional()
        .map_err(db_err)
    }

    /// Downloads left in `downloading` whose owner is not a live instance
    /// (no owner, crashed process, or an instance that unregistered) can never
    /// resume: mark them `interrupted`. Downloads owned by another running
    /// Bowser instance are left alone.
    pub fn mark_interrupted_downloads(&self, now: i64) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let alive = {
            let mut stmt = conn
                .prepare("SELECT id, pid, proc_start, heartbeat_at FROM instances")
                .map_err(db_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .map_err(db_err)?;
            let mut alive: Vec<String> = Vec::new();
            for row in rows {
                let (id, pid, token, heartbeat) = row.map_err(db_err)?;
                if instance_alive(pid.max(0) as u32, &token, heartbeat, now) {
                    alive.push(id);
                }
            }
            alive
        };
        let mut sql = String::from(
            "UPDATE downloads SET state = 'interrupted',
                 reason = 'browser closed before the download finished',
                 finished_at = COALESCE(finished_at, ?1)
             WHERE state = 'downloading'",
        );
        let mut args: Vec<rusqlite::types::Value> = vec![now.into()];
        if !alive.is_empty() {
            sql.push_str(" AND (owner = '' OR owner NOT IN (");
            for (index, id) in alive.iter().enumerate() {
                if index > 0 {
                    sql.push(',');
                }
                sql.push('?');
                args.push(id.clone().into());
            }
            sql.push_str("))");
        }
        let changed = conn
            .execute(&sql, rusqlite::params_from_iter(args))
            .map_err(db_err)?;
        Ok(changed)
    }

    /// Mark every still-active download owned by `owner` as interrupted.
    /// Called by an instance on clean shutdown before it unregisters.
    pub fn interrupt_owned_downloads(&self, owner: &str, now: i64) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute(
                "UPDATE downloads SET state = 'interrupted',
                     reason = 'browser closed before the download finished',
                     finished_at = COALESCE(finished_at, ?2)
                 WHERE state = 'downloading' AND owner = ?1",
                params![owner, now],
            )
            .map_err(db_err)?;
        Ok(changed)
    }

    /// Register (or refresh) this process as a live download-owning instance.
    pub fn register_instance(
        &self,
        id: &str,
        pid: u32,
        proc_start: &str,
        now: i64,
    ) -> Result<(), String> {
        let conn = self.conn.borrow();
        conn.execute(
            "INSERT INTO instances (id, pid, proc_start, started_at, heartbeat_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(id) DO UPDATE SET pid = excluded.pid,
                 proc_start = excluded.proc_start, heartbeat_at = excluded.heartbeat_at",
            params![id, pid as i64, proc_start, now],
        )
        .map_err(db_err)?;
        // Drop rows left behind by instances that are no longer running
        // (crashed or killed) so the registry only lists live processes.
        // Live instances — including one registering concurrently — still
        // match their PID and start token and are kept.
        let mut dead: Vec<String> = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT id, pid, proc_start, heartbeat_at FROM instances WHERE id <> ?1")
                .map_err(db_err)?;
            let rows = stmt
                .query_map(params![id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .map_err(db_err)?;
            for row in rows {
                let (row_id, pid, token, heartbeat) = row.map_err(db_err)?;
                if !instance_alive(pid.max(0) as u32, &token, heartbeat, now) {
                    dead.push(row_id);
                }
            }
        }
        for row_id in dead {
            conn.execute("DELETE FROM instances WHERE id = ?1", params![row_id])
                .map_err(db_err)?;
        }
        // Opportunistically forget instances that have been silent for a week.
        let _ = conn.execute(
            "DELETE FROM instances WHERE heartbeat_at < ?1 AND id <> ?2",
            params![now.saturating_sub(7 * 86_400), id],
        );
        Ok(())
    }

    /// Refresh this instance's heartbeat so other instances know it is alive.
    pub fn heartbeat_instance(&self, id: &str, now: i64) -> Result<(), String> {
        let conn = self.conn.borrow();
        conn.execute(
            "UPDATE instances SET heartbeat_at = ?2 WHERE id = ?1",
            params![id, now],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Remove this instance from the registry (clean shutdown).
    pub fn unregister_instance(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.borrow();
        conn.execute("DELETE FROM instances WHERE id = ?1", params![id])
            .map_err(db_err)?;
        Ok(())
    }

    // --- website permissions -------------------------------------------------

    /// Store an "always" permission decision for `origin` and `kind`.
    pub fn set_permission(
        &self,
        origin: &str,
        kind: &str,
        decision: &str,
        now: i64,
    ) -> Result<(), String> {
        let conn = self.conn.borrow();
        conn.execute(
            "INSERT INTO permissions (origin, kind, decision, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(origin, kind) DO UPDATE SET decision = excluded.decision,
                 updated_at = excluded.updated_at",
            params![origin, kind, decision, now],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Every stored permission decision, newest first.
    pub fn list_permissions(&self) -> Result<Vec<PermissionRecord>, String> {
        let conn = self.conn.borrow();
        let mut stmt = conn
            .prepare(
                "SELECT origin, kind, decision, updated_at FROM permissions
                 ORDER BY origin COLLATE NOCASE, kind",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(PermissionRecord {
                    origin: row.get(0)?,
                    kind: row.get(1)?,
                    decision: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// The stored decision for one origin and kind, if any. Reading it fresh
    /// lets a running window notice a revocation made by another window.
    pub fn get_permission(&self, origin: &str, kind: &str) -> Result<Option<String>, String> {
        let conn = self.conn.borrow();
        let mut stmt = conn
            .prepare("SELECT decision FROM permissions WHERE origin = ?1 AND kind = ?2")
            .map_err(db_err)?;
        let mut rows = stmt.query(params![origin, kind]).map_err(db_err)?;
        match rows.next().map_err(db_err)? {
            Some(row) => Ok(Some(row.get(0).map_err(db_err)?)),
            None => Ok(None),
        }
    }

    /// Remove one stored decision. Returns true when a row was removed.
    pub fn delete_permission(&self, origin: &str, kind: &str) -> Result<bool, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute(
                "DELETE FROM permissions WHERE origin = ?1 AND kind = ?2",
                params![origin, kind],
            )
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    /// Remove every stored permission decision.
    pub fn clear_permissions(&self) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute("DELETE FROM permissions", [])
            .map_err(db_err)?;
        Ok(changed)
    }

    /// Delete finished rows beyond the newest `keep` rows. Active downloads
    /// are always kept.
    pub fn prune_downloads(&self, keep: usize) -> Result<usize, String> {
        let keep = keep as i64;
        let conn = self.conn.borrow();
        let changed = conn
            .execute(
                "DELETE FROM downloads WHERE state <> 'downloading' AND id NOT IN (
                     SELECT id FROM downloads ORDER BY started_at DESC, id DESC LIMIT ?1
                 )",
                params![keep],
            )
            .map_err(db_err)?;
        Ok(changed)
    }

    /// Remove every finished download row (active downloads stay).
    pub fn clear_finished_downloads(&self) -> Result<usize, String> {
        let conn = self.conn.borrow();
        let changed = conn
            .execute("DELETE FROM downloads WHERE state <> 'downloading'", [])
            .map_err(db_err)?;
        Ok(changed)
    }
}

fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::ConstraintViolation
    )
}

fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        // Legacy WAL/SHM sidecars (from files written by older Bowser builds
        // or copied in by hand) are created with the process umask, usually
        // 0644; the 0700 directory already hides them, and this also drops
        // the group/other bits while they are present. The rollback journal
        // itself is created and removed inside each transaction.
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut sidecar = path.as_os_str().to_os_string();
            sidecar.push(suffix);
            let sidecar = PathBuf::from(sidecar);
            if sidecar.exists() {
                let _ = fs::set_permissions(&sidecar, fs::Permissions::from_mode(0o600));
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn history_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    let visit_count: i64 = row.get(3)?;
    Ok(HistoryEntry {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        visit_count: visit_count.clamp(0, i64::from(u32::MAX)) as u32,
        first_visit: row.get(4)?,
        last_visit: row.get(5)?,
    })
}

fn bookmark_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Bookmark> {
    let tags: String = row.get(4)?;
    Ok(Bookmark {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        folder: row.get(3)?,
        tags: bookmarks::normalize_tags([tags.as_str()]),
        created: row.get(5)?,
        updated: row.get(6)?,
    })
}

fn download_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadRecord> {
    let state: String = row.get(5)?;
    let total: i64 = row.get(7)?;
    let received: i64 = row.get(8)?;
    Ok(DownloadRecord {
        id: row.get(0)?,
        url: row.get(1)?,
        origin: row.get(2)?,
        filename: row.get(3)?,
        path: row.get(4)?,
        // Unknown state names (a newer schema) are shown as failed rather
        // than crashing the list.
        state: DownloadState::from_db(&state).unwrap_or(DownloadState::Failed),
        reason: row.get(6)?,
        bytes_total: total.max(0) as u64,
        bytes_received: received.max(0) as u64,
        started_at: row.get(9)?,
        finished_at: row.get(10)?,
    })
}

enum Prepared {
    Ready(Connection, StoreStatus),
    Incompatible(String),
    Unavailable(String),
}

struct Corrupt(String);

fn table_count(conn: &Connection) -> Result<i64, rusqlite::Error> {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('table','view','index','trigger') AND name NOT LIKE 'sqlite_%'",
        [],
        |row| row.get(0),
    )
}

fn quick_check(conn: &Connection) -> Result<bool, rusqlite::Error> {
    let verdict: String = conn.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    Ok(verdict.eq_ignore_ascii_case("ok"))
}

/// Apply migrations from whatever version a validated database reports up to
/// [`SCHEMA_VERSION`]. Each step runs inside the caller's transaction.
fn migrate(conn: &Connection, from: i32) -> Result<(), rusqlite::Error> {
    let mut version = from;
    while version < SCHEMA_VERSION {
        match version {
            0 => {
                conn.execute_batch(SCHEMA_V1)?;
                version = 1;
            }
            1 => {
                conn.execute_batch(SCHEMA_V2)?;
                version = 2;
            }
            // Every version below SCHEMA_VERSION has a migration arm above;
            // this guard only keeps the loop obviously terminating.
            _ => break,
        }
    }
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)",
        params![SCHEMA_VERSION.to_string()],
    )?;
    conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    Ok(())
}

/// Linux process start time token (field 22 of `/proc/<pid>/stat`), used to
/// tell a live instance from an unrelated process that reused its PID.
/// Empty when the information is unavailable (non-Linux, process gone).
pub fn process_start_token(pid: u32) -> String {
    let Ok(text) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return String::new();
    };
    let Some(close) = text.rfind(')') else {
        return String::new();
    };
    // After ")" the fields start at field 3 (state); starttime is field 22.
    text[close + 1..]
        .split_whitespace()
        .nth(19)
        .unwrap_or("")
        .to_string()
}

/// Whether the instance described by a row of `instances` is still running.
pub fn instance_alive(pid: u32, proc_start: &str, heartbeat_at: i64, now: i64) -> bool {
    let linux_proc = Path::new("/proc/self/stat").exists();
    if linux_proc {
        if pid == 0 || !Path::new(&format!("/proc/{pid}")).exists() {
            return false;
        }
        if !proc_start.is_empty() {
            // Same PID and same start token: the very process that registered.
            return process_start_token(pid) == proc_start;
        }
        // No token recorded: require a fresh heartbeat as well.
        return now.saturating_sub(heartbeat_at) <= INSTANCE_STALE_SECS;
    }
    // Without /proc fall back to heartbeat freshness alone.
    pid != 0 && now.saturating_sub(heartbeat_at) <= INSTANCE_STALE_SECS
}

fn inspect_and_prepare(path: &Path, existed: bool) -> Result<Prepared, Corrupt> {
    let mut conn = match Connection::open(path) {
        Ok(conn) => conn,
        Err(error) => {
            return Ok(Prepared::Unavailable(format!(
                "could not open {} ({error}); history, bookmarks and downloads will not be saved",
                path.display()
            )))
        }
    };
    // Bounded wait so a second Bowser instance writing at the same moment
    // does not fail immediately.
    if let Err(error) = conn.busy_timeout(std::time::Duration::from_millis(3000)) {
        return Ok(Prepared::Unavailable(format!(
            "could not configure the browser database ({error}); history, bookmarks and downloads will not be saved"
        )));
    }
    // Unicode-aware case folding for history and bookmark search. SQLite's
    // built-in LIKE/lower() only fold ASCII.
    if let Err(error) = conn.create_scalar_function(
        "bowser_fold",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8
            | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let text: String = ctx.get(0)?;
            Ok(text.to_lowercase())
        },
    ) {
        return Ok(Prepared::Unavailable(format!(
            "could not configure the browser database ({error}); history, bookmarks and downloads will not be saved"
        )));
    }
    let version: i32 = match conn.query_row("PRAGMA user_version", [], |row| row.get(0)) {
        Ok(version) => version,
        Err(error) if is_corruption(&error) && existed => {
            return Err(Corrupt(error.to_string()));
        }
        Err(error) => {
            return Ok(Prepared::Unavailable(format!(
                "could not read the browser database ({error}); history, bookmarks and downloads will not be saved"
            )))
        }
    };
    if version > SCHEMA_VERSION {
        drop(conn);
        return Ok(Prepared::Incompatible(format!(
            "browser data was created by a newer Bowser (schema {version}, this version understands {SCHEMA_VERSION}); it was left untouched and history, bookmarks and downloads will not be saved in this window"
        )));
    }
    if existed && version > 0 {
        match quick_check(&conn) {
            Ok(true) => {}
            Ok(false) => return Err(Corrupt("integrity check failed".into())),
            Err(error) if is_corruption(&error) => return Err(Corrupt(error.to_string())),
            Err(error) => {
                return Ok(Prepared::Unavailable(format!(
                    "could not check the browser database ({error}); history, bookmarks and downloads will not be saved"
                )))
            }
        }
    } else if version == 0 && existed {
        // Version 0 means "never initialised by Bowser". Refuse to touch a
        // file that already contains foreign tables or views.
        match table_count(&conn) {
            Ok(0) => {}
            Ok(_) => {
                drop(conn);
                return Ok(Prepared::Unavailable(format!(
                    "{} contains a database Bowser does not recognise; it was left untouched and history, bookmarks and downloads will not be saved",
                    path.display()
                )));
            }
            Err(error) if is_corruption(&error) => return Err(Corrupt(error.to_string())),
            Err(error) => {
                return Ok(Prepared::Unavailable(format!(
                    "could not inspect the browser database ({error}); history, bookmarks and downloads will not be saved"
                )))
            }
        }
    }
    // A rollback journal (the SQLite default) is used instead of WAL on
    // purpose. POSIX advisory locks are dropped whenever the process closes
    // *any* file descriptor for the database files, and GTK's file chooser
    // does exactly that when it lists the app data directory where the
    // database lives. With WAL, a second connection closing at that moment
    // would checkpoint and delete the WAL file out from under this
    // connection, silently splitting the browser from its database. In
    // rollback-journal mode locks are only held for the duration of a
    // transaction (always on the main thread), so an idle connection cannot
    // lose anything, and concurrent instances simply wait on `busy_timeout`.
    if let Err(error) = conn.pragma_update(None, "journal_mode", "DELETE") {
        return Ok(Prepared::Unavailable(format!(
            "could not enable the database journal ({error}); history, bookmarks and downloads will not be saved"
        )));
    }
    // Full sync makes every committed change durable on disk before it is
    // reported as saved.
    let _ = conn.pragma_update(None, "synchronous", "FULL");
    let _ = conn.pragma_update(None, "temp_store", "MEMORY");
    let _ = conn.pragma_update(None, "secure_delete", "ON");

    let status = if version == SCHEMA_VERSION {
        StoreStatus::Opened
    } else {
        // Migrate inside one transaction so a crash mid-migration leaves the
        // previous version intact.
        let result = (|| -> Result<(), rusqlite::Error> {
            let tx = conn.transaction()?;
            migrate(&tx, version)?;
            tx.commit()
        })();
        match result {
            Ok(()) => {
                if existed {
                    StoreStatus::Opened
                } else {
                    StoreStatus::Created
                }
            }
            Err(error) => {
                return Ok(Prepared::Unavailable(format!(
                    "could not prepare the browser database ({error}); history, bookmarks and downloads will not be saved"
                )))
            }
        }
    };
    Ok(Prepared::Ready(conn, status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "bowser-store-{tag}-{}-{n}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn open_temp(tag: &str) -> (Store, PathBuf) {
        let dir = temp_dir(tag);
        let path = dir.join("bowser.db");
        let (store, status) = Store::open(&path);
        assert_eq!(status, StoreStatus::Created);
        (store.unwrap(), dir)
    }

    #[test]
    fn creates_schema_sets_version_and_restricts_permissions() {
        let (store, dir) = open_temp("create");
        assert_eq!(
            store
                .record_visit("https://example.com/", "Example", Scope::Normal, 1)
                .unwrap(),
            Some(1)
        );
        assert_eq!(store.history_count(Scope::Normal).unwrap(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("bowser.db"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "database must be owner-only");
            let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
        }
        drop(store);
        // Reopening an existing v1 database is not a "created" event.
        let (again, status) = Store::open(&dir.join("bowser.db"));
        assert_eq!(status, StoreStatus::Opened);
        assert_eq!(again.unwrap().history_count(Scope::Normal).unwrap(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_history_title_refreshes_only_the_recorded_page() {
        let (store, dir) = open_temp("title");
        store
            .record_visit("https://a.example/", "a.example", Scope::Normal, 10)
            .unwrap();
        store
            .record_visit("https://b.example/", "B page", Scope::Normal, 20)
            .unwrap();
        // The late title replaces the domain fallback without adding a visit.
        assert_eq!(
            store
                .update_history_title("https://a.example/", "  A   page  ", Scope::Normal)
                .unwrap(),
            1
        );
        let rows = store.search_history("", 10, Scope::Normal).unwrap();
        assert_eq!(rows.len(), 2);
        let a = rows.iter().find(|r| r.url == "https://a.example/").unwrap();
        assert_eq!(a.title, "A page");
        assert_eq!(a.visit_count, 1);
        assert_eq!(a.last_visit, 10);
        let b = rows.iter().find(|r| r.url == "https://b.example/").unwrap();
        assert_eq!(b.title, "B page");
        // A blank title, an unknown URL, an internal page or a non-normal
        // scope never rewrites history.
        assert_eq!(
            store
                .update_history_title("https://a.example/", "   ", Scope::Normal)
                .unwrap(),
            0
        );
        assert_eq!(
            store
                .update_history_title("https://missing.example/", "X", Scope::Normal)
                .unwrap(),
            0
        );
        assert_eq!(
            store
                .update_history_title("browser://history/", "X", Scope::Normal)
                .unwrap(),
            0
        );
        assert_eq!(
            store
                .update_history_title("https://a.example/", "Private", Scope::Private)
                .unwrap(),
            0
        );
        let a = store
            .search_history("a.example", 10, Scope::Normal)
            .unwrap()
            .into_iter()
            .find(|r| r.url == "https://a.example/")
            .unwrap();
        assert_eq!(a.title, "A page");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_version_zero_database_is_initialised_as_v1() {
        let dir = temp_dir("migrate");
        let path = dir.join("bowser.db");
        {
            // sqlite3 creates a zero-byte file only on first write; force a
            // real empty database file with no tables and user_version 0.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE scratch(x); DROP TABLE scratch;")
                .unwrap();
            assert_eq!(table_count(&conn).unwrap(), 0);
        }
        let (store, status) = Store::open(&path);
        assert_eq!(status, StoreStatus::Opened);
        let store = store.unwrap();
        store
            .record_visit("https://example.org/", "Org", Scope::Normal, 5)
            .unwrap();
        let conn = Connection::open(&path).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_schema_is_left_completely_untouched() {
        let dir = temp_dir("newer");
        let path = dir.join("bowser.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE future (x TEXT); INSERT INTO future VALUES ('keep me');",
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 99).unwrap();
        }
        let before = fs::read(&path).unwrap();
        let (store, status) = Store::open(&path);
        assert!(store.is_none());
        assert!(matches!(status, StoreStatus::Incompatible(_)));
        assert!(status.notice().unwrap().contains("newer Bowser"));
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "file bytes must not change"
        );
        assert!(!dir.join("bowser.db.invalid").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn foreign_database_without_bowser_version_is_not_touched() {
        let dir = temp_dir("foreign");
        let path = dir.join("bowser.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE other_app (x TEXT); INSERT INTO other_app VALUES ('data');",
            )
            .unwrap();
        }
        let before = fs::read(&path).unwrap();
        let (store, status) = Store::open(&path);
        assert!(store.is_none());
        assert!(matches!(status, StoreStatus::Unavailable(_)));
        assert_eq!(fs::read(&path).unwrap(), before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_database_is_moved_aside_and_replaced() {
        let dir = temp_dir("corrupt");
        let path = dir.join("bowser.db");
        let garbage = b"this is definitely not a sqlite database".repeat(50);
        fs::write(&path, &garbage).unwrap();
        fs::write(dir.join("bowser.db-wal"), b"stale wal").unwrap();
        let (store, status) = Store::open(&path);
        assert!(matches!(status, StoreStatus::Recovered(_)), "{status:?}");
        let message = status.notice().unwrap();
        assert!(message.contains("bowser.db.invalid"), "{message}");
        assert_eq!(fs::read(dir.join("bowser.db.invalid")).unwrap(), garbage);
        // SQLite may consume or rewrite a stale WAL while attempting to open
        // a corrupt database, so sidecar backups are best effort; the main
        // file's original bytes are always preserved.
        if dir.join("bowser.db-wal.invalid").exists() {
            assert_eq!(
                fs::read(dir.join("bowser.db-wal.invalid")).unwrap(),
                b"stale wal"
            );
        }
        let store = store.unwrap();
        store
            .record_visit("https://example.com/", "Fresh", Scope::Normal, 10)
            .unwrap();
        assert_eq!(store.history_count(Scope::Normal).unwrap(), 1);

        // A second corrupt file never overwrites the first backup.
        drop(store);
        fs::write(&path, b"garbage again").unwrap();
        let (store2, status2) = Store::open(&path);
        assert!(matches!(status2, StoreStatus::Recovered(_)));
        assert_eq!(fs::read(dir.join("bowser.db.invalid")).unwrap(), garbage);
        assert_eq!(
            fs::read(dir.join("bowser.db.invalid.1")).unwrap(),
            b"garbage again"
        );
        assert!(store2.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_directory_at_the_database_path_disables_persistence_without_touching_it() {
        let dir = temp_dir("dir");
        let path = dir.join("bowser.db");
        fs::create_dir(&path).unwrap();
        let (store, status) = Store::open(&path);
        assert!(store.is_none());
        assert!(matches!(status, StoreStatus::Unavailable(_)));
        assert!(path.is_dir());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_upserts_visits_searches_and_strips_credentials() {
        let (store, dir) = open_temp("history");
        let id = store
            .record_visit(
                "https://user:secret@example.com/a?b=1",
                "First title",
                Scope::Normal,
                100,
            )
            .unwrap()
            .unwrap();
        let again = store
            .record_visit(
                "https://example.com/a?b=1",
                "Second title",
                Scope::Normal,
                200,
            )
            .unwrap()
            .unwrap();
        assert_eq!(id, again, "same URL aggregates into one row");
        // Empty title on a revisit keeps the previous title.
        store
            .record_visit("https://example.com/a?b=1", "   ", Scope::Normal, 300)
            .unwrap();
        store
            .record_visit(
                "https://doc.rust-lang.org/std/",
                "Rust std",
                Scope::Normal,
                250,
            )
            .unwrap();
        store
            .record_visit(
                "https://example.org/100%_done",
                "Percent",
                Scope::Normal,
                150,
            )
            .unwrap();
        // Not recordable: internal pages, blank, malformed.
        assert_eq!(
            store
                .record_visit("browser://history/", "x", Scope::Normal, 1)
                .unwrap(),
            None
        );
        assert_eq!(
            store
                .record_visit("about:blank", "x", Scope::Normal, 1)
                .unwrap(),
            None
        );
        assert_eq!(
            store
                .record_visit("javascript:alert(1)", "x", Scope::Normal, 1)
                .unwrap(),
            None
        );

        let all = store.search_history("", 100, Scope::Normal).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].url, "https://example.com/a?b=1");
        assert_eq!(all[0].visit_count, 3);
        assert_eq!(all[0].title, "Second title");
        assert_eq!(all[0].first_visit, 100);
        assert_eq!(all[0].last_visit, 300);
        assert!(
            !all.iter().any(|e| e.url.contains("secret")),
            "credentials leaked"
        );

        let found = store.search_history("example", 100, Scope::Normal).unwrap();
        assert_eq!(found.len(), 2);
        let found = store
            .search_history("rust STD", 100, Scope::Normal)
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Rust std");
        // LIKE wildcards in the query are matched literally.
        let found = store.search_history("100%_", 100, Scope::Normal).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Percent");
        assert_eq!(
            store.search_history("%", 100, Scope::Normal).unwrap().len(),
            1
        );
        // Limit is honoured.
        assert_eq!(store.search_history("", 1, Scope::Normal).unwrap().len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_scopes_are_isolated_but_share_the_url_space() {
        let (store, dir) = open_temp("scope");
        store
            .record_visit("https://example.com/", "Normal", Scope::Normal, 10)
            .unwrap();
        store
            .record_visit("https://example.com/", "Private", Scope::Private, 20)
            .unwrap();
        store
            .record_visit(
                "https://private.example/",
                "Private only",
                Scope::Private,
                30,
            )
            .unwrap();
        assert_eq!(store.history_count(Scope::Normal).unwrap(), 1);
        assert_eq!(store.history_count(Scope::Private).unwrap(), 2);
        let normal = store.search_history("", 100, Scope::Normal).unwrap();
        assert_eq!(normal.len(), 1);
        assert_eq!(normal[0].title, "Normal");
        assert_eq!(
            normal[0].visit_count, 1,
            "a private visit must not bump the normal count"
        );
        assert_eq!(
            store
                .search_history("private", 100, Scope::Normal)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(store.clear_history(Scope::Normal).unwrap(), 1);
        assert_eq!(store.history_count(Scope::Private).unwrap(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_delete_clear_and_retention() {
        let (store, dir) = open_temp("retention");
        store
            .record_visit("https://old.example/", "Old", Scope::Normal, 1_000)
            .unwrap();
        store
            .record_visit("https://mid.example/", "Mid", Scope::Normal, 500_000)
            .unwrap();
        let newest = store
            .record_visit("https://new.example/", "New", Scope::Normal, 1_000_000)
            .unwrap()
            .unwrap();
        assert!(!store.delete_history(999_999).unwrap());
        assert!(store.delete_history(newest).unwrap());
        assert_eq!(store.history_count(Scope::Normal).unwrap(), 2);
        assert!(
            !store.delete_history(newest).unwrap(),
            "second delete is a no-op"
        );

        // Retention: keep the last 10 days before `now`.
        let cutoff = history::retention_cutoff(1_000_000, 10).unwrap();
        assert_eq!(cutoff, 1_000_000 - 10 * 86_400);
        assert_eq!(store.prune_history(cutoff, Scope::Normal).unwrap(), 1);
        let left = store.search_history("", 100, Scope::Normal).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].title, "Mid");
        assert_eq!(store.clear_history(Scope::Normal).unwrap(), 1);
        assert_eq!(store.history_count(Scope::Normal).unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    fn draft(url: &str, title: &str, folder: &str, tags: &[&str]) -> BookmarkDraft {
        bookmarks::make_draft(
            url,
            title,
            folder,
            &tags.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
        .unwrap()
    }

    #[test]
    fn bookmarks_crud_dedupe_search_and_limits() {
        let (store, dir) = open_temp("bookmarks");
        let a = store
            .insert_bookmark(&draft("https://example.com/", "Example", "", &[]), 10)
            .unwrap();
        assert_eq!(a.id, 1);
        assert_eq!(a.created, 10);
        let dup = store
            .insert_bookmark(&draft("https://example.com/", "Other", "X", &[]), 11)
            .unwrap_err();
        assert!(dup.contains("already bookmarked"), "{dup}");
        // Credentials are normalised before the uniqueness check.
        let dup = store
            .insert_bookmark(&draft("https://u:p@example.com/", "Other", "", &[]), 11)
            .unwrap_err();
        assert!(dup.contains("already bookmarked"), "{dup}");

        let b = store
            .insert_bookmark(
                &draft(
                    "https://rust-lang.org/",
                    "Rust",
                    "Work/Docs",
                    &["Lang", "rust"],
                ),
                20,
            )
            .unwrap();
        store
            .insert_bookmark(
                &draft("https://news.example/", "News", "Reading", &["news"]),
                30,
            )
            .unwrap();
        assert_eq!(store.bookmark_count().unwrap(), 3);
        assert_eq!(
            store
                .bookmark_by_url("https://user:pw@rust-lang.org/")
                .unwrap()
                .unwrap()
                .id,
            b.id
        );
        assert!(store
            .bookmark_by_url("browser://history/")
            .unwrap()
            .is_none());

        // Update: title, URL, folder and tags.
        assert!(store
            .update_bookmark(
                b.id,
                &draft(
                    "https://www.rust-lang.org/",
                    "Rust Language",
                    "Dev",
                    &["rust"]
                ),
                40
            )
            .unwrap());
        let updated = store.bookmark_by_id(b.id).unwrap().unwrap();
        assert_eq!(updated.url, "https://www.rust-lang.org/");
        assert_eq!(updated.title, "Rust Language");
        assert_eq!(updated.folder, "Dev");
        assert_eq!(updated.tags, vec!["rust"]);
        assert_eq!(updated.created, 20);
        assert_eq!(updated.updated, 40);
        // Moving a bookmark onto another bookmark's URL is refused.
        let clash = store
            .update_bookmark(a.id, &draft("https://news.example/", "Clash", "", &[]), 41)
            .unwrap_err();
        assert!(clash.contains("already uses"), "{clash}");
        assert!(!store
            .update_bookmark(9999, &draft("https://none.example/", "None", "", &[]), 42)
            .unwrap());

        // Search covers title, URL, folder and tags with AND across terms.
        assert_eq!(store.search_bookmarks("rust", 50).unwrap().len(), 1);
        assert_eq!(
            store.search_bookmarks("work docs", 50).unwrap().len(),
            0,
            "folder was changed to Dev"
        );
        assert_eq!(store.search_bookmarks("dev rust", 50).unwrap().len(), 1);
        assert_eq!(store.search_bookmarks("reading", 50).unwrap().len(), 1);
        assert_eq!(store.search_bookmarks("news.example", 50).unwrap().len(), 1);
        assert_eq!(store.search_bookmarks("nothing-here", 50).unwrap().len(), 0);

        // Folder with no bookmarks disappears when its last bookmark moves.
        let reading = store.search_bookmarks("Reading", 50).unwrap()[0].clone();
        assert!(store.delete_bookmark(reading.id).unwrap());
        assert!(!store.delete_bookmark(reading.id).unwrap());
        assert_eq!(store.bookmark_count().unwrap(), 2);

        // Export renders what is stored.
        let html = store.export_bookmarks(1000).unwrap();
        let (parsed, skipped) = bookmarks::parse_html(&html);
        assert_eq!(skipped, 0);
        assert_eq!(parsed.len(), 2);
        assert!(parsed
            .iter()
            .any(|d| d.url == "https://www.rust-lang.org/" && d.folder == "Dev"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bookmark_import_merges_transactionally_and_skips_existing() {
        let (store, dir) = open_temp("import");
        store
            .insert_bookmark(&draft("https://existing.example/", "Existing", "", &[]), 1)
            .unwrap();
        let drafts = vec![
            draft("https://existing.example/", "Dup", "", &[]),
            draft("https://new1.example/", "New 1", "Imported/Sub", &["a"]),
            draft("https://new2.example/", "New 2", "", &[]),
            draft("https://new1.example/", "Dup in import", "", &[]),
        ];
        let summary = store.import_bookmarks(&drafts, 50).unwrap();
        assert_eq!(summary.added, 2);
        assert_eq!(summary.skipped_existing, 2);
        assert_eq!(summary.limited, 0);
        assert_eq!(store.bookmark_count().unwrap(), 3);
        let imported = store
            .bookmark_by_url("https://new1.example/")
            .unwrap()
            .unwrap();
        assert_eq!(imported.folder, "Imported/Sub");
        assert_eq!(imported.tags, vec!["a"]);
        assert_eq!(imported.created, 50);
        let _ = fs::remove_dir_all(&dir);
    }

    fn new_download(url: &str, started: i64) -> NewDownload {
        NewDownload {
            url: url.into(),
            origin: crate::downloads::origin_of(url),
            filename: "file.bin".into(),
            path: "/tmp/file.bin".into(),
            bytes_total: 0,
            started_at: started,
        }
    }

    #[test]
    fn download_lifecycle_is_persisted_and_interrupted_rows_are_recovered() {
        let (store, dir) = open_temp("downloads");
        let a = store
            .insert_download(&new_download("https://example.com/a.bin", 100))
            .unwrap();
        let b = store
            .insert_download(&new_download("https://example.com/b.bin", 200))
            .unwrap();
        let c = store
            .insert_download(&new_download("https://example.com/c.bin", 300))
            .unwrap();
        let rows = store.list_downloads(100).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, c, "newest first");
        assert_eq!(rows[0].state, DownloadState::Downloading);
        assert_eq!(rows[0].origin, "https://example.com");

        store.update_download_progress(a, 512, 0).unwrap();
        store.update_download_progress(a, 1024, 2048).unwrap();
        store
            .set_download_destination(a, "renamed.bin", "/home/u/Downloads/renamed.bin")
            .unwrap();
        let row = store.download_by_id(a).unwrap().unwrap();
        assert_eq!(row.bytes_received, 1024);
        assert_eq!(row.bytes_total, 2048);
        assert_eq!(row.filename, "renamed.bin");
        assert_eq!(row.path, "/home/u/Downloads/renamed.bin");

        store
            .finish_download(
                a,
                DownloadState::Completed,
                2048,
                2048,
                Some("/tmp/file.bin"),
                "",
                400,
            )
            .unwrap();
        store
            .finish_download(
                b,
                DownloadState::Failed,
                10,
                100,
                None,
                "network error",
                401,
            )
            .unwrap();
        // Progress updates never touch a terminal row.
        store.update_download_progress(a, 9999, 9999).unwrap();
        let row = store.download_by_id(a).unwrap().unwrap();
        assert_eq!(row.state, DownloadState::Completed);
        assert_eq!(row.bytes_received, 2048);
        assert_eq!(row.finished_at, Some(400));
        let failed = store.download_by_id(b).unwrap().unwrap();
        assert_eq!(failed.state, DownloadState::Failed);
        assert_eq!(failed.reason, "network error");
        assert_eq!(failed.path, "/tmp/file.bin", "path kept when none supplied");

        // Simulate a restart: c was still downloading and must become interrupted.
        assert_eq!(store.mark_interrupted_downloads(500).unwrap(), 1);
        let c_row = store.download_by_id(c).unwrap().unwrap();
        assert_eq!(c_row.state, DownloadState::Interrupted);
        assert_eq!(c_row.finished_at, Some(500));
        assert!(c_row.reason.contains("closed"));
        assert_eq!(store.mark_interrupted_downloads(600).unwrap(), 0);

        // Complete b so only finished rows exist, then prune.
        store
            .finish_download(b, DownloadState::Completed, 100, 100, None, "", 410)
            .unwrap();
        // Add two more and keep only the newest 2 rows.
        let d = store
            .insert_download(&new_download("https://example.com/d.bin", 700))
            .unwrap();
        let e = store
            .insert_download(&new_download("https://example.com/e.bin", 800))
            .unwrap();
        assert_eq!(store.prune_downloads(2).unwrap(), 3);
        let left: Vec<i64> = store
            .list_downloads(100)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(left, vec![e, d], "active downloads are always kept");
        // Clearing finished rows keeps active ones.
        store
            .finish_download(d, DownloadState::Completed, 1, 1, None, "", 900)
            .unwrap();
        assert_eq!(store.clear_finished_downloads().unwrap(), 1);
        let left: Vec<i64> = store
            .list_downloads(100)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(left, vec![e]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_instances_share_one_database_safely() {
        let dir = temp_dir("concurrent");
        let path = dir.join("bowser.db");
        let (first, status) = Store::open(&path);
        assert_eq!(status, StoreStatus::Created);
        let first = first.unwrap();
        let (second, status) = Store::open(&path);
        assert_eq!(status, StoreStatus::Opened);
        let second = second.unwrap();

        // Interleaved writes from both connections are serialised by SQLite
        // and every row is visible to both.
        first
            .record_visit("https://a.example/", "A", Scope::Normal, 1)
            .unwrap();
        second
            .record_visit("https://b.example/", "B", Scope::Normal, 2)
            .unwrap();
        first
            .record_visit("https://a.example/", "A", Scope::Normal, 3)
            .unwrap();
        second
            .insert_bookmark(&draft("https://b.example/", "B", "", &[]), 2)
            .unwrap();
        assert_eq!(first.history_count(Scope::Normal).unwrap(), 2);
        assert_eq!(second.history_count(Scope::Normal).unwrap(), 2);
        assert_eq!(
            first
                .search_history("a.example", 10, Scope::Normal)
                .unwrap()[0]
                .visit_count,
            2
        );
        assert!(first
            .bookmark_by_url("https://b.example/")
            .unwrap()
            .is_some());

        // A write transaction in one connection is visible after commit in the
        // other, and an import rolls back completely if it cannot finish.
        let summary = second
            .import_bookmarks(
                &[
                    draft("https://b.example/", "Dup", "", &[]),
                    draft("https://c.example/", "C", "", &[]),
                ],
                9,
            )
            .unwrap();
        assert_eq!((summary.added, summary.skipped_existing), (1, 1));
        assert_eq!(first.bookmark_count().unwrap(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn database_locks_survive_folder_listing_and_another_connection_closing() {
        // Regression: the app data folder also holds the import/export
        // bookmarks file, so GTK's file chooser lists (and opens/closes) the
        // database files. Closing any descriptor for a file releases the
        // process's POSIX locks on it, and with WAL a second connection
        // closing right then would checkpoint and delete the WAL out from
        // under the browser. With the rollback journal nothing is delegated
        // to a sidecar, so the store stays attached to the database file.
        let dir = temp_dir("fdclose");
        let path = dir.join("bowser.db");
        let (store, status) = Store::open(&path);
        assert!(matches!(status, StoreStatus::Created));
        let store = store.unwrap();
        store
            .record_visit("https://one.example/", "One", Scope::Normal, 10)
            .unwrap();

        // Simulate the file chooser opening and closing every file it lists.
        let mut listed = 0;
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if let Ok(file) = fs::File::open(entry.path()) {
                    drop(file);
                    listed += 1;
                }
            }
        }
        assert!(
            listed >= 1,
            "the listing helper must have opened the database"
        );

        // Another connection opens, reads and closes (a second instance or a
        // tool looking at the database while Bowser is running).
        {
            let other = Connection::open(&path).unwrap();
            let count: i64 = other
                .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 1);
        }

        // The original store keeps writing to the same live database file.
        store
            .record_visit("https://two.example/", "Two", Scope::Normal, 20)
            .unwrap();
        let reader = Connection::open(&path).unwrap();
        let urls: i64 = reader
            .query_row(
                "SELECT COUNT(*) FROM history WHERE url IN ('https://one.example/', 'https://two.example/')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(urls, 2);
        // Lock in the journal mode this test depends on: a WAL connection
        // can be detached from the database by the listing above.
        let journal: String = reader
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal, "delete");
        drop(reader);
        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_rows_or_unknown_download_state_degrade_gracefully() {
        let (store, dir) = open_temp("degrade");
        {
            let conn = Connection::open(store.path()).unwrap();
            conn.execute(
                "INSERT INTO downloads (url, origin, filename, state, started_at) VALUES ('https://x.example/', '', 'x', 'mystery', 1)",
                [],
            )
            .unwrap();
        }
        let rows = store.list_downloads(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, DownloadState::Failed);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_v1_database_to_v2_preserving_history_bookmarks_and_downloads() {
        let dir = temp_dir("migrate-v2");
        let path = dir.join("bowser.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('schema_version', '1')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO history (url, title, visit_count, first_visit, last_visit, scope)
                 VALUES ('https://old.example/', 'Old page', 3, 10, 20, 'normal')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO bookmarks (url, title, folder, tags, created, updated)
                 VALUES ('https://old.example/', 'Old bookmark', 'Reading', 'keep', 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO downloads (url, origin, filename, state, started_at)
                 VALUES ('https://old.example/file.bin', 'https://old.example', 'file.bin', 'completed', 5)",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
        }
        // Opening with the old schema migrates; a v1 file is not "created".
        let (store, status) = Store::open(&path);
        assert_eq!(status, StoreStatus::Opened);
        let store = store.unwrap();
        let history = store.export_history(Scope::Normal).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].title, "Old page");
        assert_eq!(history[0].visit_count, 3);
        assert_eq!(store.all_bookmarks().unwrap()[0].title, "Old bookmark");
        let downloads = store.list_downloads(10).unwrap();
        assert_eq!(downloads.len(), 1);
        assert_eq!(downloads[0].filename, "file.bin");
        // New tables and the owner column are usable, and the version is 2.
        let owner: String = {
            let conn = Connection::open(&path).unwrap();
            let version: i32 = conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION);
            assert_eq!(version, 2);
            let meta: String = conn
                .query_row(
                    "SELECT value FROM meta WHERE key = 'schema_version'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(meta, "2");
            conn.query_row("SELECT owner FROM downloads LIMIT 1", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(owner, "");
        store
            .set_permission("https://old.example", "camera", "allow", 30)
            .unwrap();
        assert_eq!(store.list_permissions().unwrap().len(), 1);
        let instance = store
            .insert_download_owned(&new_download("https://new.example/x.bin", 50), "inst-a")
            .unwrap();
        assert!(instance > 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_ownership_keeps_live_instance_rows_and_recovers_orphans() {
        let dir = temp_dir("owners");
        let path = dir.join("bowser.db");
        let (first, _) = Store::open(&path);
        let first = first.unwrap();
        let (second, _) = Store::open(&path);
        let second = second.unwrap();
        let pid = std::process::id();
        let token = process_start_token(pid);
        // Both instances are this live test process; ids differ.
        first.register_instance("inst-a", pid, &token, 100).unwrap();
        second
            .register_instance("inst-b", pid, &token, 100)
            .unwrap();

        let mine = first
            .insert_download_owned(&new_download("https://example.com/a.bin", 100), "inst-a")
            .unwrap();
        let unowned = second
            .insert_download(&new_download("https://example.com/u.bin", 100))
            .unwrap();

        // The second instance starting (or sweeping after a restart) while
        // the first is downloading must not touch the first's active row.
        assert_eq!(second.mark_interrupted_downloads(110).unwrap(), 1);
        assert_eq!(
            first.download_by_id(mine).unwrap().unwrap().state,
            DownloadState::Downloading
        );
        assert_eq!(
            second.download_by_id(unowned).unwrap().unwrap().state,
            DownloadState::Interrupted
        );

        // A crashed instance (PID that does not exist) is swept from the
        // registry as soon as any instance registers, and its download rows
        // are treated as orphans.
        if Path::new("/proc/self/stat").exists() {
            second
                .register_instance("inst-crashed", 4_000_000, "", 100)
                .unwrap();
            // The next instance to register (or refresh its own row) sweeps
            // entries whose process is gone.
            first.register_instance("inst-a", pid, &token, 101).unwrap();
            let dead_rows: i64 = second
                .conn
                .borrow()
                .query_row(
                    "SELECT count(*) FROM instances WHERE id = 'inst-crashed'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                dead_rows, 0,
                "dead instance rows are pruned on registration"
            );
            let live_rows: i64 = second
                .conn
                .borrow()
                .query_row(
                    "SELECT count(*) FROM instances WHERE id IN ('inst-a', 'inst-b')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                live_rows, 2,
                "live instance rows survive another instance registering"
            );
            let orphan = second
                .insert_download_owned(
                    &new_download("https://example.com/c.bin", 100),
                    "inst-crashed",
                )
                .unwrap();
            assert_eq!(second.mark_interrupted_downloads(120).unwrap(), 1);
            assert_eq!(
                second.download_by_id(orphan).unwrap().unwrap().state,
                DownloadState::Interrupted
            );
        }

        // Heartbeats keep a live owner alive; unregistering makes its rows
        // recoverable by the next startup sweep.
        first.heartbeat_instance("inst-a", 130).unwrap();
        assert_eq!(second.mark_interrupted_downloads(140).unwrap(), 0);
        assert_eq!(first.interrupt_owned_downloads("inst-a", 150).unwrap(), 1);
        assert_eq!(
            second.download_by_id(mine).unwrap().unwrap().state,
            DownloadState::Interrupted
        );
        first.unregister_instance("inst-a").unwrap();
        assert_eq!(
            second.mark_interrupted_downloads(160).unwrap(),
            0,
            "already interrupted"
        );
        // A second active row owned by an unregistered instance is an orphan.
        let late = first
            .insert_download_owned(&new_download("https://example.com/late.bin", 170), "inst-a")
            .unwrap();
        assert_eq!(second.mark_interrupted_downloads(180).unwrap(), 1);
        assert_eq!(
            second.download_by_id(late).unwrap().unwrap().state,
            DownloadState::Interrupted
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn permission_decisions_are_stored_replaced_deleted_and_cleared() {
        let (store, dir) = open_temp("permissions");
        store
            .set_permission("https://a.example", "camera", "allow", 10)
            .unwrap();
        store
            .set_permission("https://a.example", "microphone", "deny", 11)
            .unwrap();
        store
            .set_permission("https://b.example", "geolocation", "allow", 12)
            .unwrap();
        let list = store.list_permissions().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].origin, "https://a.example");
        assert_eq!(list[0].decision, "allow");
        // Replacing an existing (origin, kind) updates in place.
        store
            .set_permission("https://a.example", "camera", "deny", 20)
            .unwrap();
        let list = store.list_permissions().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].decision, "deny");
        assert_eq!(list[0].updated_at, 20);
        assert!(store
            .delete_permission("https://a.example", "camera")
            .unwrap());
        assert!(!store
            .delete_permission("https://a.example", "camera")
            .unwrap());
        assert_eq!(store.list_permissions().unwrap().len(), 2);
        assert_eq!(store.clear_permissions().unwrap(), 2);
        assert!(store.list_permissions().unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn permission_revoked_in_one_instance_is_immediately_visible_to_another() {
        let dir = temp_dir("permission-sync");
        let path = dir.join("bowser.db");
        let (first, _) = Store::open(&path);
        let first = first.unwrap();
        let (second, _) = Store::open(&path);
        let second = second.unwrap();

        assert_eq!(
            second
                .get_permission("https://a.example", "camera")
                .unwrap(),
            None
        );
        first
            .set_permission("https://a.example", "camera", "allow", 10)
            .unwrap();
        // The second window sees the grant without reopening the database.
        assert_eq!(
            second
                .get_permission("https://a.example", "camera")
                .unwrap(),
            Some("allow".to_string())
        );
        assert_eq!(second.list_permissions().unwrap().len(), 1);

        // A revocation made in the second window is visible to the first on
        // its next read, and nothing stale remains in either list.
        assert!(second
            .delete_permission("https://a.example", "camera")
            .unwrap());
        assert_eq!(
            first.get_permission("https://a.example", "camera").unwrap(),
            None
        );
        assert!(first.list_permissions().unwrap().is_empty());

        // Clearing from one connection empties the other as well.
        second
            .set_permission("https://a.example", "microphone", "deny", 11)
            .unwrap();
        first
            .set_permission("https://b.example", "geolocation", "allow", 12)
            .unwrap();
        assert_eq!(first.clear_permissions().unwrap(), 2);
        assert!(second.list_permissions().unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_and_bookmark_search_fold_non_ascii_case() {
        let (store, dir) = open_temp("unicode");
        for (url, title, at) in [
            ("https://example.com/strasse", "Straße nach Hause", 10),
            ("https://example.com/cyrillic", "Привет мир", 20),
            ("https://example.com/turkish", "İstanbul Rehberi", 30),
            ("https://example.com/greek", "Αθήνα Οδηγός", 40),
        ] {
            store.record_visit(url, title, Scope::Normal, at).unwrap();
        }
        // Uppercase sharp S folds to the lowercase sharp S in the title.
        let hits = store.search_history("STRAẞE", 10, Scope::Normal).unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].title, "Straße nach Hause");
        let hits = store.search_history("ПРИВЕТ", 10, Scope::Normal).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Привет мир");
        let hits = store.search_history("İSTANBUL", 10, Scope::Normal).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "İstanbul Rehberi");
        let hits = store.search_history("αθήνα", 10, Scope::Normal).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Αθήνα Οδηγός");
        assert!(store
            .search_history("страс", 10, Scope::Normal)
            .unwrap()
            .is_empty());

        store
            .insert_bookmark(
                &draft(
                    "https://example.com/cyrillic",
                    "Привет мир",
                    "Чтение",
                    &["Книги"],
                ),
                50,
            )
            .unwrap();
        store
            .insert_bookmark(
                &draft("https://example.com/strasse", "Straße", "Lesen", &[]),
                51,
            )
            .unwrap();
        assert_eq!(store.search_bookmarks("ПРИВЕТ", 10).unwrap().len(), 1);
        assert_eq!(store.search_bookmarks("книги", 10).unwrap().len(), 1);
        assert_eq!(store.search_bookmarks("ЧТЕНИЕ", 10).unwrap().len(), 1);
        assert_eq!(store.search_bookmarks("STRAẞE", 10).unwrap().len(), 1);
        assert_eq!(store.search_bookmarks("LESEN", 10).unwrap().len(), 1);
        assert!(store.search_bookmarks("xyz", 10).unwrap().is_empty());

        // Export covers every entry in the scope, including history older
        // than any UI page limit, newest first.
        store
            .record_visit("https://example.com/private", "Private", Scope::Private, 60)
            .unwrap();
        let exported = store.export_history(Scope::Normal).unwrap();
        assert_eq!(exported.len(), 4);
        assert_eq!(exported[0].title, "Αθήνα Οδηγός");
        assert_eq!(store.export_history(Scope::Private).unwrap().len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
