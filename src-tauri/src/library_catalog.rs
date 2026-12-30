use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::Serialize;
use tauri::AppHandle;

use crate::file_management::{FolderNode, ImageFile, THUMBNAIL_RENDERER_VERSION};

/// The catalog's file name, in the library's folder or the folder the user chose for it.
pub const CATALOG_FILE: &str = "library-catalog.sqlite3";
const THUMBNAIL_BATCH_SIZE: usize = 256;
const THUMBNAIL_LOOKUP_BATCH_SIZE: usize = 500;
static THUMBNAIL_WRITER: OnceLock<mpsc::Sender<(String, String)>> = OnceLock::new();
static CATALOG_OPERATION_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFolderSnapshot {
    images: Vec<ImageFile>,
    thumbnails: HashMap<String, String>,
    updated_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogMoveResult {
    database_path: String,
    directory: Option<String>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

fn database_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    // An error, not the defaults, which would start an empty catalog in another place.
    let settings = crate::app_settings::settings_snapshot(app_handle)?;
    let directory = match settings
        .catalog_directory
        .as_deref()
        .map(str::trim)
        .filter(|directory| !directory.is_empty())
    {
        Some(directory) => {
            fs::create_dir_all(directory).map_err(|error| error.to_string())?;
            Path::new(directory)
        }
        None => crate::library::current(app_handle)?.folder(),
    };
    Ok(directory.join(CATALOG_FILE))
}

/// An error when the catalog in `directory`, of a library not open now, cannot be read. A
/// missing one is fine: it is made when the library opens.
pub fn check_readable(directory: &Path) -> Result<(), String> {
    let path = directory.join(CATALOG_FILE);
    if !path.exists() {
        return Ok(());
    }
    Connection::open(&path)
        .and_then(|connection| {
            connection.query_row("SELECT COUNT(*) FROM sqlite_master", [], |_| Ok(()))
        })
        .map_err(|error| format!("The catalog {} cannot be opened: {error}", path.display()))
}

fn open_at(path: PathBuf) -> Result<Connection, String> {
    let mut connection = Connection::open(path).map_err(|error| error.to_string())?;
    connection
        .busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|error| error.to_string())?;
    connection
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS folder_snapshots (
                 cache_key TEXT PRIMARY KEY,
                 images_json TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS thumbnail_index (
                 image_path TEXT PRIMARY KEY,
                 thumbnail_path TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS folder_tree_snapshots (
                 cache_key TEXT PRIMARY KEY,
                 tree_json TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS folder_photo_counts (
                 folder_key TEXT PRIMARY KEY,
                 image_count INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS catalog_meta (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS keyword_index_files (
                 entry_key TEXT PRIMARY KEY,
                 image_path TEXT NOT NULL,
                 stamp TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS keyword_index_tags (
                 entry_key TEXT NOT NULL,
                 tag TEXT NOT NULL,
                 PRIMARY KEY (entry_key, tag)
             );
             CREATE INDEX IF NOT EXISTS keyword_index_tags_by_tag ON keyword_index_tags(tag);
             CREATE TABLE IF NOT EXISTS library_index_photos (
                 entry_key TEXT PRIMARY KEY,
                 photo_json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS editor_round_trips (
                 id TEXT PRIMARY KEY,
                 source_path TEXT NOT NULL,
                 staging_dir TEXT NOT NULL,
                 destination TEXT,
                 saved_file TEXT NOT NULL,
                 saved_len INTEGER NOT NULL,
                 saved_modified INTEGER NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS editor_round_trip_files (
                 session_id TEXT NOT NULL,
                 staged_file TEXT NOT NULL,
                 len INTEGER NOT NULL,
                 modified INTEGER NOT NULL,
                 destination TEXT,
                 PRIMARY KEY (session_id, staged_file)
             );
             CREATE TABLE IF NOT EXISTS duplicate_fingerprints (
                 image_path TEXT PRIMARY KEY,
                 len INTEGER NOT NULL,
                 modified INTEGER NOT NULL,
                 quick TEXT,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL,
                 content TEXT
             );",
        )
        .map_err(|error| error.to_string())?;

    reset_on_version_change(
        &mut connection,
        "thumbnail_renderer_version",
        THUMBNAIL_RENDERER_VERSION,
        "DELETE FROM thumbnail_index",
    )?;
    // The keyword index became the library index (Plan item 78): forgetting its entries and
    // scanned roots makes the next launch read every library root again.
    reset_on_version_change(
        &mut connection,
        "library_index_version",
        LIBRARY_INDEX_VERSION,
        &format!(
            "DELETE FROM keyword_index_files;
             DELETE FROM keyword_index_tags;
             DELETE FROM library_index_photos;
             DELETE FROM catalog_meta WHERE substr(key, 1, {}) = '{KEYWORD_ROOT_META_PREFIX}';",
            KEYWORD_ROOT_META_PREFIX.len()
        ),
    )?;
    Ok(connection)
}

/// What the library index records per photo; a new version empties the index once. `2`: the
/// name before a photo's first rename, for an import's suspected duplicates (Plan item 138).
/// `3`: the `xmp:Label` text last written and the ambiguous-label marker (Plan item 155).
/// `4`: the IPTC fields smart album rules read (`keyword_index::RULE_EXIF_KEYS`, Plan item 148).
const LIBRARY_INDEX_VERSION: &str = "4";

/// Runs `reset_sql` and records `version` under `meta_key` when the catalog holds another version.
fn reset_on_version_change(
    connection: &mut Connection,
    meta_key: &str,
    version: &str,
    reset_sql: &str,
) -> Result<(), String> {
    let stored_version = connection
        .query_row(
            "SELECT value FROM catalog_meta WHERE key=?1",
            [meta_key],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    if stored_version.as_deref() == Some(version) {
        return Ok(());
    }
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute_batch(reset_sql)
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "INSERT INTO catalog_meta(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [meta_key, version],
        )
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())
}

fn open(app_handle: &AppHandle) -> Result<Connection, String> {
    open_at(database_path(app_handle)?)
}

fn cache_key(path: &str, recursive: bool, xmp_sync: bool) -> String {
    format!(
        "{}|{}|{}",
        if recursive { "recursive" } else { "flat" },
        if xmp_sync { "xmp" } else { "sidecar" },
        normalized_path(path)
    )
}

fn normalized_path(path: &str) -> String {
    if cfg!(target_os = "windows") {
        path.replace('\\', "/").trim_end_matches('/').to_lowercase()
    } else {
        path.replace('\\', "/").trim_end_matches('/').to_owned()
    }
}

fn tree_cache_key(path: &str, show_image_counts: bool, hide_empty_folders: bool) -> String {
    format!(
        "{}|{}|{}",
        if show_image_counts {
            "counts"
        } else {
            "no-counts"
        },
        if hide_empty_folders {
            "hide-empty"
        } else {
            "show-empty"
        },
        normalized_path(path)
    )
}

pub fn save_folder_snapshot(
    app_handle: &AppHandle,
    path: &str,
    recursive: bool,
    xmp_sync: bool,
    images: &[ImageFile],
) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    let images_json = serde_json::to_string(images).map_err(|error| error.to_string())?;
    let timestamp = now();
    open(app_handle)?
        .execute(
            "INSERT INTO folder_snapshots(cache_key, images_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(cache_key) DO UPDATE SET images_json=excluded.images_json,
                 updated_at=excluded.updated_at",
            params![cache_key(path, recursive, xmp_sync), images_json, timestamp],
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn record_thumbnail(
    app_handle: &AppHandle,
    image_path: &str,
    thumbnail_path: &str,
) -> Result<(), String> {
    let sender = THUMBNAIL_WRITER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<(String, String)>();
        let writer_handle = app_handle.clone();
        thread::spawn(move || {
            while let Ok(first) = receiver.recv() {
                let mut batch = vec![first];
                while batch.len() < THUMBNAIL_BATCH_SIZE {
                    match receiver.recv_timeout(std::time::Duration::from_millis(10)) {
                        Ok(entry) => batch.push(entry),
                        Err(mpsc::RecvTimeoutError::Timeout) => break,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
                let Ok(mut connection) = open(&writer_handle) else {
                    continue;
                };
                let Ok(transaction) = connection.transaction() else {
                    continue;
                };
                for (image_path, thumbnail_path) in batch {
                    let _ = transaction.execute(
                        "INSERT INTO thumbnail_index(image_path, thumbnail_path, updated_at) VALUES (?1, ?2, ?3)
                         ON CONFLICT(image_path) DO UPDATE SET thumbnail_path=excluded.thumbnail_path, updated_at=excluded.updated_at",
                        params![image_path, thumbnail_path, now()],
                    );
                }
                let _ = transaction.commit();
            }
        });
        sender
    });
    sender
        .send((image_path.to_owned(), thumbnail_path.to_owned()))
        .map_err(|error| error.to_string())
}

// Off the main thread: waiting for the catalog lock or parsing a large snapshot
// must not block other IPC while a folder opens.
#[tauri::command]
pub async fn load_catalog_folder(
    path: String,
    recursive: bool,
    xmp_sync: bool,
    app_handle: AppHandle,
) -> Result<Option<CatalogFolderSnapshot>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        load_catalog_folder_sync(&path, recursive, xmp_sync, &app_handle)
    })
    .await
    .map_err(|error| format!("Catalog folder task failed: {error}"))?
}

fn load_catalog_folder_sync(
    path: &str,
    recursive: bool,
    xmp_sync: bool,
    app_handle: &AppHandle,
) -> Result<Option<CatalogFolderSnapshot>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    let connection = open(app_handle)?;
    let key = cache_key(path, recursive, xmp_sync);
    let stored = connection
        .query_row(
            "SELECT images_json, updated_at FROM folder_snapshots WHERE cache_key=?1",
            [&key],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some((images_json, updated_at)) = stored else {
        return Ok(None);
    };
    let images: Vec<ImageFile> =
        serde_json::from_str(&images_json).map_err(|error| error.to_string())?;
    let mut thumbnails = HashMap::new();
    for image_batch in images.chunks(THUMBNAIL_LOOKUP_BATCH_SIZE) {
        let placeholders = std::iter::repeat_n("?", image_batch.len())
            .collect::<Vec<_>>()
            .join(",");
        let query = format!(
            "SELECT image_path, thumbnail_path FROM thumbnail_index WHERE image_path IN ({placeholders})"
        );
        let mut statement = connection
            .prepare(&query)
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(
                params_from_iter(image_batch.iter().map(|image| image.path.as_str())),
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .map_err(|error| error.to_string())?;
        for row in rows.filter_map(Result::ok) {
            if Path::new(&row.1).is_file() {
                thumbnails.insert(row.0, row.1);
            }
        }
    }
    Ok(Some(CatalogFolderSnapshot {
        images,
        thumbnails,
        updated_at,
    }))
}

pub fn save_folder_tree_snapshots(
    app_handle: &AppHandle,
    trees: &[FolderNode],
    show_image_counts: bool,
    hide_empty_folders: bool,
) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    let mut connection = open(app_handle)?;
    save_folder_tree_snapshots_to_connection(
        &mut connection,
        trees,
        show_image_counts,
        hide_empty_folders,
    )
}

fn save_folder_tree_snapshots_to_connection(
    connection: &mut Connection,
    trees: &[FolderNode],
    show_image_counts: bool,
    hide_empty_folders: bool,
) -> Result<(), String> {
    if trees.is_empty() {
        return Ok(());
    }

    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let timestamp = now();
    for tree in trees {
        let tree_json = serde_json::to_string(tree).map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO folder_tree_snapshots(cache_key, tree_json, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(cache_key) DO UPDATE SET tree_json=excluded.tree_json,
                     updated_at=excluded.updated_at",
                params![
                    tree_cache_key(&tree.path, show_image_counts, hide_empty_folders),
                    tree_json,
                    timestamp
                ],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

fn load_folder_tree_snapshots_from_connection(
    connection: &Connection,
    paths: &[String],
    show_image_counts: bool,
    hide_empty_folders: bool,
) -> Result<Vec<FolderNode>, String> {
    let mut trees = Vec::with_capacity(paths.len());
    for path in paths {
        let stored = connection
            .query_row(
                "SELECT tree_json FROM folder_tree_snapshots WHERE cache_key=?1",
                [tree_cache_key(path, show_image_counts, hide_empty_folders)],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some(tree_json) = stored {
            match serde_json::from_str(&tree_json) {
                Ok(tree) => trees.push(tree),
                Err(error) => {
                    log::warn!("Ignoring invalid cached folder tree for {path}: {error}")
                }
            }
        }
    }
    Ok(trees)
}

#[tauri::command]
pub async fn load_catalog_folder_trees(
    paths: Vec<String>,
    show_image_counts: bool,
    hide_empty_folders: bool,
    app_handle: AppHandle,
) -> Result<Vec<FolderNode>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
        let connection = open(&app_handle)?;
        load_folder_tree_snapshots_from_connection(
            &connection,
            &paths,
            show_image_counts,
            hide_empty_folders,
        )
    })
    .await
    .map_err(|error| format!("Catalog folder-tree task failed: {error}"))?
}

/// The folder tree's remembered photo counts (Plan item 71): photos in each folder and every
/// folder below it, keyed by `catalog_path_key`, so a launch need not walk the library roots.
pub fn load_folder_photo_counts(app_handle: &AppHandle) -> Result<HashMap<String, usize>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    load_folder_photo_counts_from_connection(&open(app_handle)?)
}

fn load_folder_photo_counts_from_connection(
    connection: &Connection,
) -> Result<HashMap<String, usize>, String> {
    let mut statement = connection
        .prepare("SELECT folder_key, image_count FROM folder_photo_counts")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|error| error.to_string())?;
    Ok(rows
        .filter_map(Result::ok)
        .map(|(key, count)| (key, usize::try_from(count).unwrap_or_default()))
        .collect())
}

pub fn save_folder_photo_counts(
    app_handle: &AppHandle,
    counts: &[(String, usize)],
) -> Result<(), String> {
    if counts.is_empty() {
        return Ok(());
    }
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    save_folder_photo_counts_to_connection(&mut open(app_handle)?, counts)
}

fn save_folder_photo_counts_to_connection(
    connection: &mut Connection,
    counts: &[(String, usize)],
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    for (key, count) in counts {
        transaction
            .execute(
                "INSERT INTO folder_photo_counts(folder_key, image_count) VALUES (?1, ?2)
                 ON CONFLICT(folder_key) DO UPDATE SET image_count=excluded.image_count",
                params![key, i64::try_from(*count).unwrap_or(i64::MAX)],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// The key a path is stored under in the catalog's per-folder records (photo counts, scanned
/// keyword roots): separators and, on Windows, case do not matter.
pub fn catalog_path_key(path: &Path) -> String {
    normalized_path(&path.to_string_lossy())
}

const KEYWORD_ROOT_META_PREFIX: &str = "keyword_index_root|";

/// The library roots whose first keyword scan finished (Plan item 71), as `catalog_path_key`s.
pub fn keyword_indexed_roots(
    app_handle: &AppHandle,
) -> Result<std::collections::HashSet<String>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    keyword_indexed_roots_from_connection(&open(app_handle)?)
}

fn keyword_indexed_roots_from_connection(
    connection: &Connection,
) -> Result<std::collections::HashSet<String>, String> {
    let mut statement = connection
        .prepare("SELECT key FROM catalog_meta WHERE substr(key, 1, length(?1))=?1")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([KEYWORD_ROOT_META_PREFIX], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    Ok(rows
        .filter_map(Result::ok)
        .filter_map(|key| {
            key.strip_prefix(KEYWORD_ROOT_META_PREFIX)
                .map(str::to_owned)
        })
        .collect())
}

pub fn mark_keyword_indexed_roots(app_handle: &AppHandle, roots: &[String]) -> Result<(), String> {
    if roots.is_empty() {
        return Ok(());
    }
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    mark_keyword_indexed_roots_in_connection(&open(app_handle)?, roots)
}

fn mark_keyword_indexed_roots_in_connection(
    connection: &Connection,
    roots: &[String],
) -> Result<(), String> {
    for root in roots {
        connection
            .execute(
                "INSERT INTO catalog_meta(key, value) VALUES (?1, '1')
                 ON CONFLICT(key) DO NOTHING",
                [format!(
                    "{KEYWORD_ROOT_META_PREFIX}{}",
                    catalog_path_key(Path::new(root))
                )],
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Forgets the photo counts of `folders` and of every folder above them, whose counts include
/// theirs, so the folder tree counts them again; `include_subfolders` also forgets every folder
/// below them.
pub fn forget_folder_photo_counts(
    app_handle: &AppHandle,
    folders: &[PathBuf],
    include_subfolders: bool,
) -> Result<(), String> {
    if folders.is_empty() {
        return Ok(());
    }
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    forget_folder_photo_counts_in_connection(&mut open(app_handle)?, folders, include_subfolders)
}

fn forget_folder_photo_counts_in_connection(
    connection: &mut Connection,
    folders: &[PathBuf],
    include_subfolders: bool,
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    for folder in folders {
        for ancestor in folder.ancestors() {
            transaction
                .execute(
                    "DELETE FROM folder_photo_counts WHERE folder_key=?1",
                    [catalog_path_key(ancestor)],
                )
                .map_err(|error| error.to_string())?;
        }
        if include_subfolders {
            let prefix = format!("{}/", catalog_path_key(folder));
            transaction
                .execute(
                    "DELETE FROM folder_photo_counts WHERE substr(folder_key, 1, length(?1))=?1",
                    [prefix],
                )
                .map_err(|error| error.to_string())?;
        }
    }
    transaction.commit().map_err(|error| error.to_string())
}

pub fn clear_thumbnail_index(app_handle: &AppHandle) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    open(app_handle)?
        .execute("DELETE FROM thumbnail_index", [])
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn rebase_thumbnail_paths(
    app_handle: &AppHandle,
    old_cache_directory: &std::path::Path,
    new_cache_directory: &std::path::Path,
) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    let mut connection = open(app_handle)?;
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let mut statement = transaction
        .prepare("SELECT image_path, thumbnail_path FROM thumbnail_index")
        .map_err(|error| error.to_string())?;
    let entries = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    drop(statement);
    for (image_path, thumbnail_path) in entries {
        let thumbnail_path = PathBuf::from(thumbnail_path);
        let Ok(relative) = thumbnail_path.strip_prefix(old_cache_directory) else {
            continue;
        };
        let rebased = new_cache_directory.join(relative);
        transaction
            .execute(
                "UPDATE thumbnail_index SET thumbnail_path=?1 WHERE image_path=?2",
                params![rebased.to_string_lossy(), image_path],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// Moves the thumbnail entries of renamed images and their virtual copies to
/// the new paths (`renames`: physical old → new paths), so the Library shows
/// the existing thumbnail until a new one is made.
pub fn follow_thumbnail_renames(
    app_handle: &AppHandle,
    renames: &HashMap<String, String>,
) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    follow_thumbnail_renames_in_connection(&mut open(app_handle)?, renames)
}

fn follow_thumbnail_renames_in_connection(
    connection: &mut Connection,
    renames: &HashMap<String, String>,
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    for (old, new) in renames {
        transaction
            .execute(
                "UPDATE OR REPLACE thumbnail_index
                 SET image_path = ?2 || substr(image_path, length(?1) + 1)
                 WHERE image_path = ?1 OR substr(image_path, 1, length(?1) + 4) = ?1 || '?vc='",
                params![old, new],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// One library image in the library index, keyed independently of its virtual-copy display name.
pub struct KeywordIndexEntry {
    pub key: String,
    pub image_path: String,
    pub stamp: String,
    /// User keyword and AI tags only.
    pub tags: Vec<String>,
    /// What smart albums read of the photo (`keyword_index::IndexedPhoto`), as JSON.
    pub photo_json: String,
}

pub fn load_keyword_index_stamps(
    app_handle: &AppHandle,
) -> Result<HashMap<String, String>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    load_keyword_index_stamps_from_connection(&open(app_handle)?)
}

fn load_keyword_index_stamps_from_connection(
    connection: &Connection,
) -> Result<HashMap<String, String>, String> {
    let mut statement = connection
        .prepare("SELECT entry_key, stamp FROM keyword_index_files")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// Replaces the given entries and removes `removed_keys` in one transaction.
pub fn write_keyword_index(
    app_handle: &AppHandle,
    entries: &[KeywordIndexEntry],
    removed_keys: &[String],
) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    write_keyword_index_to_connection(&mut open(app_handle)?, entries, removed_keys)
}

fn write_keyword_index_to_connection(
    connection: &mut Connection,
    entries: &[KeywordIndexEntry],
    removed_keys: &[String],
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    for key in removed_keys
        .iter()
        .chain(entries.iter().map(|entry| &entry.key))
    {
        transaction
            .execute("DELETE FROM keyword_index_tags WHERE entry_key=?1", [key])
            .map_err(|error| error.to_string())?;
    }
    for key in removed_keys {
        transaction
            .execute("DELETE FROM keyword_index_files WHERE entry_key=?1", [key])
            .map_err(|error| error.to_string())?;
        transaction
            .execute("DELETE FROM library_index_photos WHERE entry_key=?1", [key])
            .map_err(|error| error.to_string())?;
    }
    for entry in entries {
        transaction
            .execute(
                "INSERT INTO keyword_index_files(entry_key, image_path, stamp) VALUES (?1, ?2, ?3)
                 ON CONFLICT(entry_key) DO UPDATE SET image_path=excluded.image_path,
                     stamp=excluded.stamp",
                params![entry.key, entry.image_path, entry.stamp],
            )
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO library_index_photos(entry_key, photo_json) VALUES (?1, ?2)
                 ON CONFLICT(entry_key) DO UPDATE SET photo_json=excluded.photo_json",
                params![entry.key, entry.photo_json],
            )
            .map_err(|error| error.to_string())?;
        for tag in &entry.tags {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO keyword_index_tags(entry_key, tag) VALUES (?1, ?2)",
                    params![entry.key, tag],
                )
                .map_err(|error| error.to_string())?;
        }
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// The indexed photo rows (`KeywordIndexEntry::photo_json`) of `keys` that the index holds.
pub fn library_index_photos_of(
    app_handle: &AppHandle,
    keys: &[String],
) -> Result<HashMap<String, String>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    let connection = open(app_handle)?;
    let mut statement = connection
        .prepare("SELECT photo_json FROM library_index_photos WHERE entry_key=?1")
        .map_err(|error| error.to_string())?;
    let mut photos = HashMap::new();
    for key in keys {
        let photo = statement
            .query_row([key], |row| row.get::<_, String>(0))
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some(photo) = photo {
            photos.insert(key.clone(), photo);
        }
    }
    Ok(photos)
}

/// Every indexed photo row, as JSON.
pub fn library_index_photos(app_handle: &AppHandle) -> Result<Vec<String>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    library_index_photos_from_connection(&open(app_handle)?)
}

fn library_index_photos_from_connection(connection: &Connection) -> Result<Vec<String>, String> {
    let mut statement = connection
        .prepare("SELECT photo_json FROM library_index_photos")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// A file's fingerprints as the duplicate finder last read them (Plan item 151), valid while the
/// file keeps its size and modification time.
#[derive(Clone, Debug, PartialEq)]
pub struct DuplicateFingerprintRow {
    pub image_path: String,
    pub len: u64,
    pub modified: u64,
    /// The quick fingerprint (`image_fingerprint::fingerprint`); none when the file holds no image
    /// data the finder recognises.
    pub quick: Option<String>,
    pub width: u32,
    pub height: u32,
    /// The hash of all of the image data (`image_fingerprint::content_hash`), once read.
    pub content: Option<String>,
}

/// Every stored fingerprint row, by image path.
pub fn load_duplicate_fingerprints(
    app_handle: &AppHandle,
) -> Result<HashMap<String, DuplicateFingerprintRow>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    load_duplicate_fingerprints_from_connection(&open(app_handle)?)
}

fn load_duplicate_fingerprints_from_connection(
    connection: &Connection,
) -> Result<HashMap<String, DuplicateFingerprintRow>, String> {
    let mut statement = connection
        .prepare(
            "SELECT image_path, len, modified, quick, width, height, content
             FROM duplicate_fingerprints",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(DuplicateFingerprintRow {
                image_path: row.get(0)?,
                len: row.get::<_, i64>(1)? as u64,
                modified: row.get::<_, i64>(2)? as u64,
                quick: row.get(3)?,
                width: row.get(4)?,
                height: row.get(5)?,
                content: row.get(6)?,
            })
        })
        .map_err(|error| error.to_string())?;
    Ok(rows
        .filter_map(Result::ok)
        .map(|row| (row.image_path.clone(), row))
        .collect())
}

/// Stores `rows`, replacing those of the same paths, and removes `removed_paths`, in one
/// transaction.
pub fn write_duplicate_fingerprints(
    app_handle: &AppHandle,
    rows: &[DuplicateFingerprintRow],
    removed_paths: &[String],
) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    write_duplicate_fingerprints_to_connection(&mut open(app_handle)?, rows, removed_paths)
}

fn write_duplicate_fingerprints_to_connection(
    connection: &mut Connection,
    rows: &[DuplicateFingerprintRow],
    removed_paths: &[String],
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    for path in removed_paths {
        transaction
            .execute(
                "DELETE FROM duplicate_fingerprints WHERE image_path=?1",
                [path],
            )
            .map_err(|error| error.to_string())?;
    }
    for row in rows {
        transaction
            .execute(
                "INSERT INTO duplicate_fingerprints(image_path, len, modified, quick, width, height, content)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(image_path) DO UPDATE SET len=excluded.len,
                     modified=excluded.modified, quick=excluded.quick, width=excluded.width,
                     height=excluded.height, content=excluded.content",
                params![
                    row.image_path,
                    row.len as i64,
                    row.modified as i64,
                    row.quick,
                    row.width,
                    row.height,
                    row.content
                ],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// How many indexed images carry each tag.
pub fn keyword_tag_counts(app_handle: &AppHandle) -> Result<Vec<(String, usize)>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    keyword_tag_counts_from_connection(&open(app_handle)?)
}

fn keyword_tag_counts_from_connection(
    connection: &Connection,
) -> Result<Vec<(String, usize)>, String> {
    let mut statement = connection
        .prepare("SELECT tag, COUNT(*) FROM keyword_index_tags GROUP BY tag")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
        })
        .map_err(|error| error.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// The images carrying `tag`, or any tag starting with `descendant_prefix`.
pub fn keyword_image_paths(
    app_handle: &AppHandle,
    tag: &str,
    descendant_prefix: Option<&str>,
) -> Result<Vec<String>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    keyword_image_paths_from_connection(&open(app_handle)?, tag, descendant_prefix)
}

fn keyword_image_paths_from_connection(
    connection: &Connection,
    tag: &str,
    descendant_prefix: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut statement = connection
        .prepare(
            "SELECT DISTINCT files.image_path FROM keyword_index_tags tags
             JOIN keyword_index_files files ON files.entry_key = tags.entry_key
             WHERE tags.tag = ?1 OR (?2 IS NOT NULL AND substr(tags.tag, 1, length(?2)) = ?2)
             ORDER BY files.image_path",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![tag, descendant_prefix], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|error| error.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// One external-editor round trip (`editor_round_trip.rs`): since 1.109.0 a
/// hidden working copy beside the source (`staging_dir` is its folder),
/// before that a folder in the app cache.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorRoundTripRow {
    pub id: String,
    pub source_path: String,
    pub staging_dir: String,
    /// Every image in the staging folder that was handled, starting with the
    /// render itself, so only a newer save is promoted.
    pub files: Vec<StagedFileRow>,
    pub created_at: i64,
}

/// A handled file in a round trip's staging folder and the copy beside the
/// source that its saves update (`None` until the editor saves it).
#[derive(Clone, Debug, PartialEq)]
pub struct StagedFileRow {
    pub path: String,
    pub len: u64,
    pub modified: u64,
    pub destination: Option<String>,
}

pub fn save_editor_round_trip(
    app_handle: &AppHandle,
    row: &EditorRoundTripRow,
) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    save_editor_round_trip_to_connection(&open(app_handle)?, row)
}

fn save_editor_round_trip_to_connection(
    connection: &Connection,
    row: &EditorRoundTripRow,
) -> Result<(), String> {
    // The session's own `saved_*` and `destination` columns predate
    // `editor_round_trip_files`; they keep the newest file so older versions
    // still resume the session.
    let newest = row
        .files
        .iter()
        .max_by_key(|file| file.modified)
        .ok_or("An external edit has no staged file")?;
    let destination = row
        .files
        .iter()
        .filter(|file| file.destination.is_some())
        .max_by_key(|file| file.modified)
        .and_then(|file| file.destination.as_deref());
    let transaction = connection
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "INSERT INTO editor_round_trips
                 (id, source_path, staging_dir, destination, saved_file, saved_len, saved_modified, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                 source_path=excluded.source_path,
                 destination=excluded.destination,
                 saved_file=excluded.saved_file,
                 saved_len=excluded.saved_len,
                 saved_modified=excluded.saved_modified",
            params![
                row.id,
                row.source_path,
                row.staging_dir,
                destination,
                newest.path,
                newest.len as i64,
                newest.modified as i64,
                row.created_at,
            ],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM editor_round_trip_files WHERE session_id=?1",
            params![row.id],
        )
        .map_err(|error| error.to_string())?;
    for file in &row.files {
        transaction
            .execute(
                "INSERT INTO editor_round_trip_files
                     (session_id, staged_file, len, modified, destination)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    row.id,
                    file.path,
                    file.len as i64,
                    file.modified as i64,
                    file.destination,
                ],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

pub fn delete_editor_round_trip(app_handle: &AppHandle, id: &str) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    delete_editor_round_trip_from_connection(&open(app_handle)?, id)
}

fn delete_editor_round_trip_from_connection(
    connection: &Connection,
    id: &str,
) -> Result<(), String> {
    let transaction = connection
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM editor_round_trip_files WHERE session_id=?1",
            params![id],
        )
        .and_then(|_| {
            transaction.execute("DELETE FROM editor_round_trips WHERE id=?1", params![id])
        })
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())
}

pub fn load_editor_round_trips(app_handle: &AppHandle) -> Result<Vec<EditorRoundTripRow>, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    load_editor_round_trips_from_connection(&open(app_handle)?)
}

fn load_editor_round_trips_from_connection(
    connection: &Connection,
) -> Result<Vec<EditorRoundTripRow>, String> {
    let mut statement = connection
        .prepare(
            "SELECT id, source_path, staging_dir, destination, saved_file, saved_len, saved_modified, created_at
             FROM editor_round_trips ORDER BY created_at",
        )
        .map_err(|error| error.to_string())?;
    let sessions: Vec<(EditorRoundTripRow, StagedFileRow)> = statement
        .query_map([], |row| {
            Ok((
                EditorRoundTripRow {
                    id: row.get(0)?,
                    source_path: row.get(1)?,
                    staging_dir: row.get(2)?,
                    files: Vec::new(),
                    created_at: row.get(7)?,
                },
                StagedFileRow {
                    path: row.get(4)?,
                    len: row.get::<_, i64>(5)? as u64,
                    modified: row.get::<_, i64>(6)? as u64,
                    destination: row.get(3)?,
                },
            ))
        })
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .collect();

    let mut statement = connection
        .prepare(
            "SELECT staged_file, len, modified, destination
             FROM editor_round_trip_files WHERE session_id=?1 ORDER BY modified",
        )
        .map_err(|error| error.to_string())?;
    sessions
        .into_iter()
        .map(|(mut session, newest)| {
            session.files = statement
                .query_map(params![session.id], |row| {
                    Ok(StagedFileRow {
                        path: row.get(0)?,
                        len: row.get::<_, i64>(1)? as u64,
                        modified: row.get::<_, i64>(2)? as u64,
                        destination: row.get(3)?,
                    })
                })
                .map_err(|error| error.to_string())?
                .filter_map(Result::ok)
                .collect();
            // A session saved before `editor_round_trip_files` existed.
            if session.files.is_empty() {
                session.files.push(newest);
            }
            Ok(session)
        })
        .collect()
}

#[tauri::command]
pub fn get_catalog_location(app_handle: AppHandle) -> Result<String, String> {
    database_path(&app_handle).map(|path| path.to_string_lossy().into_owned())
}

fn copy_catalog(source: &std::path::Path, target: &std::path::Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "The selected catalog location is invalid.".to_string())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temporary = parent.join(format!(".library-catalog-{}.moving", std::process::id()));
    if temporary.exists() {
        fs::remove_file(&temporary).map_err(|error| error.to_string())?;
    }
    let result = (|| {
        fs::copy(source, &temporary).map_err(|error| error.to_string())?;
        fs::File::open(&temporary)
            .and_then(|file| file.sync_all())
            .map_err(|error| error.to_string())?;
        fs::rename(&temporary, target).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

/// Writes a consistent copy of the catalog to `target` with SQLite's backup API, so an
/// open catalog is copied safely (Back Up Settings). `false` when there is no catalog yet.
pub fn back_up_catalog(app_handle: &AppHandle, target: &std::path::Path) -> Result<bool, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    let source = database_path(app_handle)?;
    if !source.exists() {
        return Ok(false);
    }
    open_at(source)?
        .backup("main", target, None)
        .map_err(|error| error.to_string())?;
    Ok(true)
}

/// Replaces the catalog's content with the catalog at `source` (Restore Settings), in this
/// machine's catalog location.
pub fn restore_catalog(app_handle: &AppHandle, source: &std::path::Path) -> Result<(), String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    open_at(database_path(app_handle)?)?
        .restore("main", source, None::<fn(rusqlite::backup::Progress)>)
        .map_err(|error| error.to_string())?;
    // A catalog from an older version gets this version's tables and markers.
    open(app_handle).map(drop)
}

fn remove_catalog_files(path: &std::path::Path) {
    let _ = fs::remove_file(path);
    for suffix in ["-wal", "-shm"] {
        let side_file = PathBuf::from(format!("{}{suffix}", path.to_string_lossy()));
        let _ = fs::remove_file(side_file);
    }
}

#[tauri::command]
pub fn move_library_catalog(
    directory: Option<String>,
    app_handle: AppHandle,
) -> Result<CatalogMoveResult, String> {
    let _operation = CATALOG_OPERATION_LOCK.lock().unwrap();
    let source = database_path(&app_handle)?;
    let mut settings = crate::app_settings::load_settings(app_handle.clone())?;
    let requested_directory = directory
        .as_deref()
        .map(str::trim)
        .filter(|directory| !directory.is_empty());
    let target_directory = match requested_directory {
        Some(directory) => {
            let directory = PathBuf::from(directory);
            fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
            directory
                .canonicalize()
                .map_err(|error| error.to_string())?
        }
        None => crate::library::current(&app_handle)?.folder().to_path_buf(),
    };
    let target = target_directory.join(CATALOG_FILE);
    let configured_directory =
        requested_directory.map(|_| target_directory.to_string_lossy().into_owned());

    if source == target {
        settings.catalog_directory = configured_directory.clone();
        crate::app_settings::save_settings(settings, app_handle)?;
        return Ok(CatalogMoveResult {
            database_path: target.to_string_lossy().into_owned(),
            directory: configured_directory,
        });
    }
    if target.exists() {
        return Err(format!(
            "The selected folder already contains {}.",
            target.file_name().unwrap_or_default().to_string_lossy()
        ));
    }

    if source.exists() {
        let connection = open_at(source.clone())?;
        connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|error| error.to_string())?;
        drop(connection);
        copy_catalog(&source, &target)?;
    } else {
        open_at(target.clone())?;
    }

    if let Err(error) = open_at(target.clone()) {
        remove_catalog_files(&target);
        return Err(format!(
            "The catalog could not be opened in the selected folder: {error}"
        ));
    }

    settings.catalog_directory = configured_directory.clone();
    if let Err(error) = crate::app_settings::save_settings(settings, app_handle.clone()) {
        remove_catalog_files(&target);
        return Err(error);
    }

    if source.exists() {
        if let Err(error) = fs::remove_file(&source) {
            eprintln!("Catalog moved, but the old copy could not be removed: {error}");
        }
        for suffix in ["-wal", "-shm"] {
            let side_file = PathBuf::from(format!("{}{suffix}", source.to_string_lossy()));
            let _ = fs::remove_file(side_file);
        }
    }

    Ok(CatalogMoveResult {
        database_path: target.to_string_lossy().into_owned(),
        directory: configured_directory,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_tree(path: &str) -> FolderNode {
        FolderNode {
            name: "Photos".to_owned(),
            path: path.to_owned(),
            children: Vec::new(),
            is_dir: true,
            image_count: 42,
            contains_images: true,
            has_subdirs: true,
            modified: 10,
            created: 5,
        }
    }

    #[test]
    fn editor_round_trips_load_their_files_and_delete() {
        let temporary = tempfile::tempdir().unwrap();
        let connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        connection
            .execute_batch(
                "INSERT INTO editor_round_trips
                     (id, source_path, staging_dir, destination, saved_file, saved_len, saved_modified, created_at)
                 VALUES ('session', '/photos/IMG_1.CR3?vc=2', '/cache/external-edits/session',
                         '/photos/IMG_1-Edit.jpg', '/cache/external-edits/session/IMG_1-Edit.jpg', 5, 3, 7);
                 INSERT INTO editor_round_trip_files (session_id, staged_file, len, modified, destination)
                 VALUES ('session', '/cache/external-edits/session/IMG_1-Edit.jpg', 5, 3, '/photos/IMG_1-Edit.jpg'),
                        ('session', '/cache/external-edits/session/IMG_1-Edit.tif', 20, 2, NULL);",
            )
            .unwrap();
        let file = |name: &str, len, modified, destination: Option<&str>| StagedFileRow {
            path: format!("/cache/external-edits/session/{name}"),
            len,
            modified,
            destination: destination.map(str::to_owned),
        };
        assert_eq!(
            load_editor_round_trips_from_connection(&connection).unwrap(),
            vec![EditorRoundTripRow {
                id: "session".to_owned(),
                source_path: "/photos/IMG_1.CR3?vc=2".to_owned(),
                staging_dir: "/cache/external-edits/session".to_owned(),
                files: vec![
                    file("IMG_1-Edit.tif", 20, 2, None),
                    file("IMG_1-Edit.jpg", 5, 3, Some("/photos/IMG_1-Edit.jpg")),
                ],
                created_at: 7,
            }]
        );

        // A save of the working copy replaces the files; the source, folder
        // and creation time never change.
        let saved = EditorRoundTripRow {
            id: "session".to_owned(),
            source_path: "/photos/IMG_1.CR3?vc=2".to_owned(),
            staging_dir: "/cache/external-edits/session".to_owned(),
            files: vec![file(
                "IMG_1-Edit.tif",
                30,
                4,
                Some("/photos/IMG_1-Edit.tif"),
            )],
            created_at: 99,
        };
        save_editor_round_trip_to_connection(&connection, &saved).unwrap();
        assert_eq!(
            load_editor_round_trips_from_connection(&connection).unwrap(),
            vec![EditorRoundTripRow {
                created_at: 7,
                ..saved
            }]
        );

        delete_editor_round_trip_from_connection(&connection, "session").unwrap();
        assert!(
            load_editor_round_trips_from_connection(&connection)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn editor_round_trips_saved_before_per_file_tracking_still_load() {
        let temporary = tempfile::tempdir().unwrap();
        let connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        connection
            .execute(
                "INSERT INTO editor_round_trips
                     (id, source_path, staging_dir, destination, saved_file, saved_len, saved_modified, created_at)
                 VALUES ('old', '/photos/IMG_1.CR3', '/cache/external-edits/old',
                         '/photos/IMG_1-Edit.tif', '/cache/external-edits/old/IMG_1-Edit.tif', 20, 3, 7)",
                [],
            )
            .unwrap();
        assert_eq!(
            load_editor_round_trips_from_connection(&connection).unwrap(),
            vec![EditorRoundTripRow {
                id: "old".to_owned(),
                source_path: "/photos/IMG_1.CR3".to_owned(),
                staging_dir: "/cache/external-edits/old".to_owned(),
                files: vec![StagedFileRow {
                    path: "/cache/external-edits/old/IMG_1-Edit.tif".to_owned(),
                    len: 20,
                    modified: 3,
                    destination: Some("/photos/IMG_1-Edit.tif".to_owned()),
                }],
                created_at: 7,
            }]
        );
    }

    #[test]
    fn scanned_keyword_roots_are_remembered_once_each() {
        let temporary = tempfile::tempdir().unwrap();
        let connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        assert!(
            keyword_indexed_roots_from_connection(&connection)
                .unwrap()
                .is_empty()
        );

        let roots = ["/photos".to_string(), "/photos/".to_string()];
        mark_keyword_indexed_roots_in_connection(&connection, &roots).unwrap();
        mark_keyword_indexed_roots_in_connection(&connection, &roots[..1]).unwrap();
        let indexed = keyword_indexed_roots_from_connection(&connection).unwrap();
        assert_eq!(indexed.len(), 1);
        assert!(indexed.contains(&catalog_path_key(Path::new("/photos"))));
    }

    #[test]
    fn duplicate_fingerprints_are_replaced_and_removed_by_path() {
        let temporary = tempfile::tempdir().unwrap();
        let mut connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        let row = |path: &str, content: Option<&str>| DuplicateFingerprintRow {
            image_path: path.to_owned(),
            len: 25_000_000,
            modified: 1_766_000_000_000_000_000,
            quick: Some("quick".to_owned()),
            width: 6240,
            height: 4160,
            content: content.map(str::to_owned),
        };
        let rows = [row("/photos/a.raf", None), row("/photos/b.raf", None)];
        write_duplicate_fingerprints_to_connection(&mut connection, &rows, &[]).unwrap();

        let a_read = row("/photos/a.raf", Some("content"));
        write_duplicate_fingerprints_to_connection(
            &mut connection,
            std::slice::from_ref(&a_read),
            &["/photos/b.raf".to_owned()],
        )
        .unwrap();
        let stored = load_duplicate_fingerprints_from_connection(&connection).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored.get("/photos/a.raf"), Some(&a_read));
    }

    #[test]
    fn forgetting_a_folder_count_also_forgets_the_folders_above_and_optionally_below() {
        let temporary = tempfile::tempdir().unwrap();
        let mut connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        let root = Path::new("/photos");
        let key = |relative: &str| catalog_path_key(&root.join(relative));
        let all = [
            (catalog_path_key(root), 9),
            (key("2024"), 6),
            (key("2024/trip"), 4),
            (key("2024/trip/day1"), 1),
            (key("2024-old"), 3),
            (key("2025"), 3),
        ];
        save_folder_photo_counts_to_connection(&mut connection, &all).unwrap();

        forget_folder_photo_counts_in_connection(&mut connection, &[root.join("2024/trip")], false)
            .unwrap();
        let left = load_folder_photo_counts_from_connection(&connection).unwrap();
        assert!(!left.contains_key(&catalog_path_key(root)));
        assert!(!left.contains_key(&key("2024")));
        assert!(!left.contains_key(&key("2024/trip")));
        assert_eq!(left.get(&key("2024/trip/day1")), Some(&1));
        assert_eq!(left.get(&key("2025")), Some(&3));

        save_folder_photo_counts_to_connection(&mut connection, &all).unwrap();
        forget_folder_photo_counts_in_connection(&mut connection, &[root.join("2024")], true)
            .unwrap();
        let left = load_folder_photo_counts_from_connection(&connection).unwrap();
        assert!(!left.contains_key(&key("2024/trip/day1")));
        assert!(!left.contains_key(&key("2024/trip")));
        // A sibling whose name only starts the same is kept.
        assert_eq!(left.get(&key("2024-old")), Some(&3));
        assert_eq!(left.get(&key("2025")), Some(&3));
    }

    #[test]
    fn folder_tree_snapshots_round_trip_and_keep_setting_variants_separate() {
        let temporary = tempfile::tempdir().unwrap();
        let mut connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        let path = "/photos".to_owned();

        save_folder_tree_snapshots_to_connection(&mut connection, &[test_tree(&path)], true, true)
            .unwrap();

        let restored = load_folder_tree_snapshots_from_connection(
            &connection,
            std::slice::from_ref(&path),
            true,
            true,
        )
        .unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].path, path);
        assert_eq!(restored[0].image_count, 42);

        let different_settings =
            load_folder_tree_snapshots_from_connection(&connection, &[path], false, true).unwrap();
        assert!(different_settings.is_empty());
    }

    #[test]
    fn renderer_upgrade_invalidates_legacy_thumbnail_index_once() {
        let temporary = tempfile::tempdir().unwrap();
        let catalog_path = temporary.path().join("catalog.sqlite3");
        let connection = open_at(catalog_path.clone()).unwrap();
        connection
            .execute(
                "INSERT INTO thumbnail_index(image_path, thumbnail_path, updated_at)
                 VALUES ('image.jpg', 'old.jpg', 1)",
                [],
            )
            .unwrap();
        connection
            .execute(
                "UPDATE catalog_meta SET value='legacy' WHERE key='thumbnail_renderer_version'",
                [],
            )
            .unwrap();
        drop(connection);

        let connection = open_at(catalog_path.clone()).unwrap();
        let count: i64 = connection
            .query_row("SELECT COUNT(*) FROM thumbnail_index", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        connection
            .execute(
                "INSERT INTO thumbnail_index(image_path, thumbnail_path, updated_at)
                 VALUES ('image.jpg', 'current.jpg', 2)",
                [],
            )
            .unwrap();
        drop(connection);

        let connection = open_at(catalog_path).unwrap();
        let count: i64 = connection
            .query_row("SELECT COUNT(*) FROM thumbnail_index", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn renamed_images_keep_their_thumbnails_and_virtual_copies() {
        let temporary = tempfile::tempdir().unwrap();
        let mut connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        for (image, thumbnail) in [
            ("/p/a.jpg", "t1"),
            ("/p/a.jpg?vc=abc123", "t2"),
            ("/p/a.jpg2", "t3"),
            ("/p/b.jpg", "t4"),
        ] {
            connection
                .execute(
                    "INSERT INTO thumbnail_index(image_path, thumbnail_path, updated_at)
                     VALUES (?1, ?2, 1)",
                    params![image, thumbnail],
                )
                .unwrap();
        }
        // a.jpg → b.jpg: b.jpg's stale row gives way.
        let renames = HashMap::from([("/p/a.jpg".to_string(), "/p/b.jpg".to_string())]);
        follow_thumbnail_renames_in_connection(&mut connection, &renames).unwrap();

        let mut statement = connection
            .prepare("SELECT image_path, thumbnail_path FROM thumbnail_index ORDER BY image_path")
            .unwrap();
        let rows: Vec<(String, String)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let expected = [
            ("/p/a.jpg2", "t3"),
            ("/p/b.jpg", "t1"),
            ("/p/b.jpg?vc=abc123", "t2"),
        ]
        .map(|(image, thumbnail)| (image.to_string(), thumbnail.to_string()));
        assert_eq!(rows, expected);
    }

    #[test]
    fn keyword_index_finds_child_keywords_and_replaces_entries() {
        let temporary = tempfile::tempdir().unwrap();
        let mut connection = open_at(temporary.path().join("catalog.sqlite3")).unwrap();
        let entry = |key: &str, tags: &[&str]| KeywordIndexEntry {
            key: key.to_owned(),
            image_path: format!("{key}&name=copy"),
            stamp: "1".to_owned(),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            photo_json: format!(r#"{{"path":"{key}","tags":{tags:?}}}"#),
        };
        write_keyword_index_to_connection(
            &mut connection,
            &[
                entry("/a.jpg", &["user:places", "sky"]),
                entry("/b.jpg", &["user:places|berlin"]),
                entry("/c.jpg", &["user:places|bonn", "user:placesx"]),
            ],
            &[],
        )
        .unwrap();

        let paths = |tag: &str, prefix: Option<&str>| {
            keyword_image_paths_from_connection(&connection, tag, prefix).unwrap()
        };
        assert_eq!(
            paths("user:places", Some("user:places|")),
            ["/a.jpg&name=copy", "/b.jpg&name=copy", "/c.jpg&name=copy"]
        );
        assert_eq!(
            paths("user:places|b", Some("user:places|b|")),
            Vec::<String>::new()
        );
        assert_eq!(paths("sky", None), ["/a.jpg&name=copy"]);

        write_keyword_index_to_connection(
            &mut connection,
            &[entry("/a.jpg", &["user:dog"])],
            &["/c.jpg".to_owned()],
        )
        .unwrap();
        let mut counts = keyword_tag_counts_from_connection(&connection).unwrap();
        counts.sort();
        assert_eq!(
            counts,
            [
                ("user:dog".to_owned(), 1),
                ("user:places|berlin".to_owned(), 1)
            ]
        );
        assert_eq!(
            load_keyword_index_stamps_from_connection(&connection)
                .unwrap()
                .len(),
            2
        );
        // The photo rows follow their entries: replaced with them, removed with them.
        let mut photos = library_index_photos_from_connection(&connection).unwrap();
        photos.sort();
        assert_eq!(
            photos,
            [
                r#"{"path":"/a.jpg","tags":["user:dog"]}"#,
                r#"{"path":"/b.jpg","tags":["user:places|berlin"]}"#,
            ]
        );
    }

    #[test]
    fn a_new_library_index_version_empties_the_index_once() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("catalog.sqlite3");
        let mut connection = open_at(path.clone()).unwrap();
        let entry = KeywordIndexEntry {
            key: "/a.jpg".to_owned(),
            image_path: "/a.jpg".to_owned(),
            stamp: "1".to_owned(),
            tags: vec!["user:dog".to_owned()],
            photo_json: "{}".to_owned(),
        };
        write_keyword_index_to_connection(&mut connection, &[entry], &[]).unwrap();
        mark_keyword_indexed_roots_in_connection(&connection, &["/library".to_owned()]).unwrap();
        connection
            .execute(
                "UPDATE catalog_meta SET value='0' WHERE key='library_index_version'",
                [],
            )
            .unwrap();
        drop(connection);

        let connection = open_at(path).unwrap();
        assert!(
            load_keyword_index_stamps_from_connection(&connection)
                .unwrap()
                .is_empty()
        );
        assert!(
            keyword_tag_counts_from_connection(&connection)
                .unwrap()
                .is_empty()
        );
        assert!(
            library_index_photos_from_connection(&connection)
                .unwrap()
                .is_empty()
        );
        assert!(
            keyword_indexed_roots_from_connection(&connection)
                .unwrap()
                .is_empty()
        );
        // The new version is recorded, so the next open keeps what the scan writes.
        assert_eq!(
            connection
                .query_row(
                    "SELECT value FROM catalog_meta WHERE key='library_index_version'",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            LIBRARY_INDEX_VERSION
        );
    }
}
