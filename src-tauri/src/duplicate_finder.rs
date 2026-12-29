//! The duplicate finder's exact mode (Plan item 151, `docs/DUPLICATE_FINDER_PLAN.md`). Two rules
//! link Library photos (virtual copies left out, as they share their master's file):
//!
//! - **Same image data:** their image data is identical, metadata left out. A quick fingerprint
//!   (`image_fingerprint::fingerprint`) finds candidates; the hash of all of their image data
//!   (`image_fingerprint::content_hash`) settles it, so no group rests on samples.
//! - **Same shot:** one frame saved as different files: the same camera make, model and serial,
//!   capture time with sub-seconds or image ID, file type and pixel size, with different image
//!   data. A camera that records neither sub-seconds nor an image ID needs the same original file
//!   name too (owner decision 7), which keeps burst frames apart.
//!
//! Photos linked by either rule form one group, so no photo is listed twice. The "Likely
//! duplicates" mode (`likely`) adds groups of the other photos by weighted metadata. Fingerprints are kept
//! in the catalog by file size and modification time, so a later search reads only new or changed
//! files. The last result is kept beside `albums.json` until the next search and follows renames,
//! moves and deletions as albums do.

mod likely;
pub mod marks;

use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::{AppState, cancel_task, start_cancellable_task};
use crate::exif_processing::pixel_dimensions;
use crate::file_management::{
    albums_dir, is_cloud_placeholder, library_exif, lock_albums, metadata_modified_nanos,
    write_file_atomically,
};
use crate::image_fingerprint::{content_hash, fingerprint};
use crate::keyword_index::{IndexedCandidate, indexed_duplicate_candidates};
use crate::library_catalog::{
    DuplicateFingerprintRow, load_duplicate_fingerprints, write_duplicate_fingerprints,
};
use crate::tagging::{COLOR_TAG_PREFIX, FLAG_TAG_PREFIX, KEYWORD_PATH_SEPARATOR, USER_TAG_PREFIX};
use likely::{Facts, LikelyRequest, likely_groups};
use marks::{KeywordChanges, MarkRequest, Marks};

const RESULT_FILE: &str = "duplicates.json";
/// The version the result file is written with.
const RESULT_VERSION: u32 = 1;
const PROGRESS_EVENT: &str = "duplicate-finder-progress";
/// File reads are blocking I/O, often on network volumes; they run on a small pool of their own,
/// as the Library index scan's do, so they cannot occupy the pool rendering shares.
const READ_THREADS: usize = 4;
/// Photos read between two progress reports, cancel checks and catalog writes.
const BATCH_SIZE: usize = 200;
/// Extensions the Lossless keeper rule prefers over JPEG.
const LOSSLESS_EXTENSIONS: [&str; 2] = ["tiff", "png"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DuplicateReason {
    SameData,
    SameShot,
    Likely,
}

/// The keeper rules (owner decision 9, after the owner's LrC plugin): the first rule that tells
/// two photos apart decides which one is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeeperRule {
    Edited,
    NotRejected,
    Raw,
    CameraRawOverDng,
    DngOverCameraRaw,
    Lossless,
    Resolution,
    Rating,
    ColorLabel,
    OldestFile,
    NewestFile,
    LargerFile,
    OlderCapture,
    NewerCapture,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    reason: DuplicateReason,
    /// A likely group's confidence in percent: its weakest pair's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confidence: Option<u8>,
    /// The suggested keeper first, then the others by path.
    paths: Vec<String>,
    /// The suggested keeper; none once it was deleted.
    keeper: Option<String>,
    /// The rule that chose the keeper over the next photo; none when no rule told them apart.
    keeper_rule: Option<KeeperRule>,
    /// The photos the user chose to keep (Plan item 175); a culled one is only its reject flag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kept: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct ResultFile {
    version: u32,
    groups: Vec<DuplicateGroup>,
}

/// What to search (`utils/duplicates.tsx`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindDuplicatesRequest {
    /// The photos compared with each other (the current source or the selection); all Library
    /// photos when none.
    pool: Option<Vec<String>>,
    /// The members of each stack whose own copies are left out (owner decision 5); empty when
    /// copies in one stack count.
    #[serde(default)]
    same_stacks: Vec<Vec<String>>,
    /// Photos carrying one of these keywords (at any level, ignoring case) are left out.
    #[serde(default)]
    skip_keywords: Vec<String>,
    /// The keeper rules switched on, in their order.
    keeper_rules: Vec<KeeperRule>,
    /// Also looks for likely duplicates among the photos no exact group holds.
    #[serde(default)]
    likely: Option<LikelyRequest>,
    /// The keywords and album folder to mark the groups with; none on a dry run.
    #[serde(default)]
    marks: Option<MarkRequest>,
}

/// A group as linked, before its keeper is chosen: indices into the photos.
struct Linked {
    reason: DuplicateReason,
    confidence: Option<u8>,
    members: Vec<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindDuplicatesOutcome {
    /// The groups found; none when the search was cancelled (the last result is kept then).
    groups: Option<Vec<DuplicateGroup>>,
    /// The Library index was still being read, so photos may be missing.
    is_index_scanning: bool,
    /// Photos whose file could not be read.
    unreadable: usize,
    /// What the search marked, when asked to.
    marked: Option<Marks>,
    /// Why marking failed; the groups are kept all the same.
    mark_error: Option<String>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Stage {
    Reading,
    Confirming,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    stage: Stage,
    done: usize,
    total: usize,
}

/// What the finder knows of one photo.
#[derive(Clone, Debug, Default)]
struct Photo {
    path: String,
    rating: u8,
    is_edited: bool,
    is_rejected: bool,
    is_raw: bool,
    has_label: bool,
    /// Lowercase, with `jpeg` as `jpg` and `tif` as `tiff`.
    extension: String,
    file_len: u64,
    /// When the file was created, else last modified, in nanoseconds since the epoch.
    file_date: u64,
    /// The capture time's digits, with the sub-seconds after a dot.
    capture_time: Option<String>,
    width: u32,
    height: u32,
    quick: Option<String>,
    content: Option<String>,
    capture_key: Option<String>,
    facts: Facts,
}

fn normalized_extension(path: &Path) -> String {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_lowercase();
    match extension.as_str() {
        "jpeg" => "jpg".to_owned(),
        "tif" => "tiff".to_owned(),
        _ => extension,
    }
}

/// The first of `keys` that `exif` records with a value, trimmed.
fn exif_field<'a>(exif: &'a HashMap<String, String>, keys: &[&str]) -> &'a str {
    keys.iter()
        .filter_map(|key| exif.get(*key))
        .map(|value| value.trim().trim_matches('"').trim())
        .find(|value| !value.is_empty())
        .unwrap_or("")
}

fn digits(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).collect()
}

/// The capture time's digits and its sub-seconds; sub-seconds of only zeros count as none, as
/// some cameras write them for every frame.
fn capture_moment(exif: &HashMap<String, String>) -> Option<(String, String)> {
    let time = digits(exif_field(exif, &["DateTimeOriginal"]));
    if time.is_empty() {
        return None;
    }
    let sub_seconds = digits(exif_field(exif, &["SubSecTimeOriginal", "SubSecTime"]));
    let sub_seconds = if sub_seconds.trim_matches('0').is_empty() {
        String::new()
    } else {
        sub_seconds
    };
    Some((time, sub_seconds))
}

/// What one frame of one camera shares between its files: make, model, serial and capture time,
/// told apart from the frames of the same second by sub-seconds or image ID, else by the original
/// file name (owner decision 7). `None` without a capture time.
fn capture_key(exif: &HashMap<String, String>, original_name: &str) -> Option<String> {
    let (time, sub_seconds) = capture_moment(exif)?;
    let image_id = exif_field(exif, &["ImageUniqueID", "ImageNumber"]);
    let frame = if sub_seconds.is_empty() && image_id.is_empty() {
        format!("{time}|name:{}", original_name.to_lowercase())
    } else {
        format!("{time}.{sub_seconds}|id:{image_id}")
    };
    Some(
        [
            exif_field(exif, &["Make"]),
            exif_field(exif, &["Model"]),
            exif_field(exif, &["BodySerialNumber", "SerialNumber"]),
            &frame,
        ]
        .join("|"),
    )
}

/// Whether `tags` hold a user keyword that is, at any level, one of `skip_keywords` (lowercase).
fn has_skip_keyword(tags: &[String], skip_keywords: &HashSet<String>) -> bool {
    !skip_keywords.is_empty()
        && tags
            .iter()
            .filter_map(|tag| tag.strip_prefix(USER_TAG_PREFIX))
            .flat_map(|keyword| keyword.split(KEYWORD_PATH_SEPARATOR))
            .any(|level| skip_keywords.contains(&level.trim().to_lowercase()))
}

/// Groups of photos (indices into `photos`) linked by the two rules, with their reason: same
/// image data when all hold the same image data, else same shot.
fn link_groups(photos: &[Photo]) -> Vec<Linked> {
    let mut parents: Vec<usize> = (0..photos.len()).collect();
    fn root(parents: &mut [usize], mut index: usize) -> usize {
        while parents[index] != index {
            parents[index] = parents[parents[index]];
            index = parents[index];
        }
        index
    }
    let mut link = |members: &[usize]| {
        for &member in &members[1..] {
            let (a, b) = (root(&mut parents, members[0]), root(&mut parents, member));
            parents[b] = a;
        }
    };

    let mut by_content: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut by_shot: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, photo) in photos.iter().enumerate() {
        if let Some(content) = &photo.content {
            by_content.entry(content).or_default().push(index);
        }
        if let Some(key) = &photo.capture_key {
            let shot = format!("{key}|{}|{}x{}", photo.extension, photo.width, photo.height);
            by_shot.entry(shot).or_default().push(index);
        }
    }
    for members in by_content.values().filter(|members| members.len() > 1) {
        link(members);
    }
    // A frame's files link only when their image data differs; identical ones are linked above.
    let identity = |photo: &Photo| {
        photo
            .content
            .clone()
            .or_else(|| photo.quick.clone())
            .unwrap_or_else(|| format!("path:{}", photo.path))
    };
    for members in by_shot.values().filter(|members| members.len() > 1) {
        let identities: HashSet<String> = members.iter().map(|&i| identity(&photos[i])).collect();
        if identities.len() > 1 {
            link(members);
        }
    }

    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for index in 0..photos.len() {
        groups
            .entry(root(&mut parents, index))
            .or_default()
            .push(index);
    }
    groups
        .into_values()
        .filter(|members| members.len() > 1)
        .map(|members| {
            let first = &photos[members[0]].content;
            let is_same_data = first.is_some()
                && members
                    .iter()
                    .all(|&member| &photos[member].content == first);
            let reason = if is_same_data {
                DuplicateReason::SameData
            } else {
                DuplicateReason::SameShot
            };
            Linked {
                reason,
                confidence: None,
                members,
            }
        })
        .collect()
}

fn is_dng(photo: &Photo) -> bool {
    photo.is_raw && photo.extension == "dng"
}

fn is_camera_raw(photo: &Photo) -> bool {
    photo.is_raw && photo.extension != "dng"
}

/// Which of two photos `rule` prefers: `Greater` for `a`.
fn compare_by(a: &Photo, b: &Photo, rule: KeeperRule) -> Ordering {
    let preferred = |a_wins: bool, b_wins: bool| a_wins.cmp(&b_wins);
    let both_times = || a.capture_time.as_ref().zip(b.capture_time.as_ref());
    match rule {
        KeeperRule::Edited => a.is_edited.cmp(&b.is_edited),
        KeeperRule::NotRejected => b.is_rejected.cmp(&a.is_rejected),
        KeeperRule::Raw => a.is_raw.cmp(&b.is_raw),
        KeeperRule::CameraRawOverDng => {
            preferred(is_camera_raw(a) && is_dng(b), is_camera_raw(b) && is_dng(a))
        }
        KeeperRule::DngOverCameraRaw => {
            preferred(is_dng(a) && is_camera_raw(b), is_dng(b) && is_camera_raw(a))
        }
        KeeperRule::Lossless => {
            let lossless = |photo: &Photo| LOSSLESS_EXTENSIONS.contains(&photo.extension.as_str());
            let jpeg = |photo: &Photo| photo.extension == "jpg";
            preferred(lossless(a) && jpeg(b), lossless(b) && jpeg(a))
        }
        KeeperRule::Resolution => (u64::from(a.width) * u64::from(a.height))
            .cmp(&(u64::from(b.width) * u64::from(b.height))),
        KeeperRule::Rating => a.rating.cmp(&b.rating),
        KeeperRule::ColorLabel => a.has_label.cmp(&b.has_label),
        KeeperRule::OldestFile => b.file_date.cmp(&a.file_date),
        KeeperRule::NewestFile => a.file_date.cmp(&b.file_date),
        KeeperRule::LargerFile => a.file_len.cmp(&b.file_len),
        KeeperRule::OlderCapture => both_times().map_or(Ordering::Equal, |(a, b)| b.cmp(a)),
        KeeperRule::NewerCapture => both_times().map_or(Ordering::Equal, |(a, b)| a.cmp(b)),
    }
}

/// How `rules` rank `a` against `b`, and the rule that decided.
fn rank(a: &Photo, b: &Photo, rules: &[KeeperRule]) -> (Ordering, Option<KeeperRule>) {
    rules
        .iter()
        .map(|&rule| (compare_by(a, b, rule), Some(rule)))
        .find(|(ordering, _)| ordering.is_ne())
        .unwrap_or((Ordering::Equal, None))
}

/// A group with its keeper first: the photo `rules` rank highest (ties by path), and the rule that
/// put it ahead of the next.
fn with_keeper(
    reason: DuplicateReason,
    confidence: Option<u8>,
    members: &[&Photo],
    rules: &[KeeperRule],
) -> DuplicateGroup {
    let mut ranked = members.to_vec();
    ranked.sort_by(|a, b| rank(b, a, rules).0.then_with(|| a.path.cmp(&b.path)));
    let keeper_rule = ranked
        .get(1)
        .and_then(|second| rank(ranked[0], second, rules).1);
    let keeper = ranked[0].path.clone();
    let mut others: Vec<String> = ranked[1..].iter().map(|photo| photo.path.clone()).collect();
    others.sort();
    DuplicateGroup {
        reason,
        confidence,
        paths: std::iter::once(keeper.clone()).chain(others).collect(),
        keeper: Some(keeper),
        keeper_rule,
        kept: Vec::new(),
    }
}

/// The groups to show: all but those whose photos all sit in one of `same_stacks`, each with its
/// keeper, the likeliest first, then by keeper.
fn shown_groups(
    photos: &[Photo],
    linked: Vec<Linked>,
    request: &FindDuplicatesRequest,
) -> Vec<DuplicateGroup> {
    let stacks: Vec<HashSet<&str>> = request
        .same_stacks
        .iter()
        .map(|stack| stack.iter().map(String::as_str).collect())
        .collect();
    let mut groups: Vec<DuplicateGroup> = linked
        .into_iter()
        .filter_map(|linked| {
            let members: Vec<&Photo> = linked.members.iter().map(|&i| &photos[i]).collect();
            let in_one_stack = stacks.iter().any(|stack| {
                members
                    .iter()
                    .all(|photo| stack.contains(photo.path.as_str()))
            });
            (!in_one_stack).then(|| {
                with_keeper(
                    linked.reason,
                    linked.confidence,
                    &members,
                    &request.keeper_rules,
                )
            })
        })
        .collect();
    groups.sort_by(|a, b| {
        let certainty = |group: &DuplicateGroup| Reverse(group.confidence.unwrap_or(u8::MAX));
        certainty(a)
            .cmp(&certainty(b))
            .then_with(|| a.paths.cmp(&b.paths))
    });
    groups
}

/// The exact groups to show, then the likely groups of the photos none of them holds.
fn all_groups(photos: &[Photo], request: &FindDuplicatesRequest) -> Vec<DuplicateGroup> {
    let mut groups = shown_groups(photos, link_groups(photos), request);
    if let Some(likely) = &request.likely {
        let taken: HashSet<&str> = groups
            .iter()
            .flat_map(|group| group.paths.iter().map(String::as_str))
            .collect();
        let free: Vec<usize> = (0..photos.len())
            .filter(|&index| !taken.contains(photos[index].path.as_str()))
            .collect();
        let linked = likely_groups(photos, &free, likely)
            .into_iter()
            .map(|(confidence, members)| Linked {
                reason: DuplicateReason::Likely,
                confidence: Some(confidence),
                members,
            })
            .collect();
        groups.extend(shown_groups(photos, linked, request));
    }
    groups
}

fn file_date(metadata: &fs::Metadata) -> u64 {
    metadata
        .created()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(
            || metadata_modified_nanos(metadata),
            |duration| duration.as_nanos() as u64,
        )
}

/// Reads what the finder needs of `candidate`: its file's size and dates, its fingerprint (from
/// `stored` while the file is unchanged) and its EXIF as the Library reads it. Also returns the
/// row to store when the fingerprint was read now. `None` when the file cannot be read.
fn read_photo(
    candidate: &IndexedCandidate,
    stored: Option<&DuplicateFingerprintRow>,
) -> Option<(Photo, Option<DuplicateFingerprintRow>)> {
    let path = Path::new(&candidate.path);
    let metadata = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    let len = metadata.len();
    let modified = metadata_modified_nanos(&metadata);
    let (row, is_new) = match stored.filter(|row| row.len == len && row.modified == modified) {
        Some(row) => (Some(row.clone()), false),
        // Reading a cloud placeholder would download it; it is compared by its EXIF only.
        None if is_cloud_placeholder(path) => (None, false),
        None => {
            let print = fingerprint(path);
            let row = DuplicateFingerprintRow {
                image_path: candidate.path.clone(),
                len,
                modified,
                width: print.as_ref().map_or(0, |print| print.width),
                height: print.as_ref().map_or(0, |print| print.height),
                quick: print.map(|print| print.quick),
                content: None,
            };
            (Some(row), true)
        }
    };

    let exif = library_exif(path);
    let original_name = candidate.original_name.clone().unwrap_or_else(|| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    let (width, height) = row
        .as_ref()
        .map(|row| (row.width, row.height))
        .filter(|&(width, height)| width > 0 && height > 0)
        .or_else(|| pixel_dimensions(&exif))
        .unwrap_or((0, 0));
    let extension = normalized_extension(path);
    let photo = Photo {
        path: candidate.path.clone(),
        rating: candidate.rating,
        is_edited: candidate.is_edited,
        is_rejected: candidate
            .tags
            .iter()
            .any(|tag| tag.strip_prefix(FLAG_TAG_PREFIX) == Some("rejected")),
        is_raw: candidate.is_raw,
        has_label: candidate
            .tags
            .iter()
            .any(|tag| tag.starts_with(COLOR_TAG_PREFIX)),
        facts: Facts::read(path, &extension, candidate.is_raw, &exif, &original_name),
        extension,
        file_len: len,
        file_date: file_date(&metadata),
        capture_time: capture_moment(&exif).map(|(time, sub)| format!("{time}.{sub}")),
        width,
        height,
        quick: row.as_ref().and_then(|row| row.quick.clone()),
        content: row.as_ref().and_then(|row| row.content.clone()),
        capture_key: capture_key(&exif, &original_name),
    };
    Some((photo, row.filter(|_| is_new)))
}

fn emit_progress(app_handle: &AppHandle, stage: Stage, done: usize, total: usize) {
    let _ = app_handle.emit(PROGRESS_EVENT, Progress { stage, done, total });
}

fn is_cancelled(token: &AtomicBool) -> bool {
    token.load(AtomicOrdering::SeqCst)
}

/// The search itself; `None` when cancelled.
fn search(
    app_handle: &AppHandle,
    request: &FindDuplicatesRequest,
    token: &AtomicBool,
) -> Result<Option<(Vec<DuplicateGroup>, usize, bool)>, String> {
    let (candidates, is_index_scanning) = indexed_duplicate_candidates(app_handle)?;
    let library_paths: Vec<String> = candidates.iter().map(|c| c.path.clone()).collect();
    let pool: Option<HashSet<&str>> = request
        .pool
        .as_ref()
        .map(|pool| pool.iter().map(String::as_str).collect());
    let skip_keywords: HashSet<String> = request
        .skip_keywords
        .iter()
        .map(|keyword| keyword.trim().to_lowercase())
        .filter(|keyword| !keyword.is_empty())
        .collect();
    let candidates: Vec<IndexedCandidate> = candidates
        .into_iter()
        .filter(|candidate| {
            pool.as_ref()
                .is_none_or(|pool| pool.contains(candidate.path.as_str()))
        })
        .filter(|candidate| !has_skip_keyword(&candidate.tags, &skip_keywords))
        .collect();

    let stored = load_duplicate_fingerprints(app_handle)?;
    let read_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(READ_THREADS)
        .build()
        .map_err(|error| error.to_string())?;

    let total = candidates.len();
    let mut photos: Vec<Photo> = Vec::with_capacity(total);
    let mut rows: HashMap<String, DuplicateFingerprintRow> = HashMap::new();
    emit_progress(app_handle, Stage::Reading, 0, total);
    for (batch_index, batch) in candidates.chunks(BATCH_SIZE).enumerate() {
        if is_cancelled(token) {
            return Ok(None);
        }
        let read: Vec<_> = read_pool.install(|| {
            batch
                .par_iter()
                .map(|candidate| read_photo(candidate, stored.get(&candidate.path)))
                .collect()
        });
        let mut new_rows = Vec::new();
        for (photo, new_row) in read.into_iter().flatten() {
            if let Some(row) = new_row {
                new_rows.push(row);
            }
            photos.push(photo);
        }
        write_duplicate_fingerprints(app_handle, &new_rows, &[])?;
        for row in new_rows {
            rows.insert(row.image_path.clone(), row);
        }
        emit_progress(
            app_handle,
            Stage::Reading,
            (batch_index * BATCH_SIZE + batch.len()).min(total),
            total,
        );
    }
    let unreadable = total - photos.len();

    // Photos that share a quick fingerprint have all of their image data hashed.
    let mut by_quick: HashMap<&str, usize> = HashMap::new();
    for photo in &photos {
        if let Some(quick) = &photo.quick {
            *by_quick.entry(quick).or_default() += 1;
        }
    }
    let to_confirm: Vec<usize> = photos
        .iter()
        .enumerate()
        .filter(|(_, photo)| {
            photo.content.is_none()
                && photo
                    .quick
                    .as_deref()
                    .is_some_and(|quick| by_quick[quick] > 1)
        })
        .map(|(index, _)| index)
        .collect();
    let confirm_total = to_confirm.len();
    emit_progress(app_handle, Stage::Confirming, 0, confirm_total);
    for (batch_index, batch) in to_confirm.chunks(BATCH_SIZE).enumerate() {
        if is_cancelled(token) {
            return Ok(None);
        }
        let hashes: Vec<(usize, Option<String>)> = read_pool.install(|| {
            batch
                .par_iter()
                .map(|&index| (index, content_hash(Path::new(&photos[index].path))))
                .collect()
        });
        let mut confirmed_rows = Vec::new();
        for (index, hash) in hashes {
            photos[index].content = hash.clone();
            let path = &photos[index].path;
            if let Some(mut row) = rows
                .remove(path)
                .or_else(|| stored.get(path).cloned())
                .filter(|_| hash.is_some())
            {
                row.content = hash;
                confirmed_rows.push(row);
            }
        }
        write_duplicate_fingerprints(app_handle, &confirmed_rows, &[])?;
        emit_progress(
            app_handle,
            Stage::Confirming,
            (batch_index * BATCH_SIZE + batch.len()).min(confirm_total),
            confirm_total,
        );
    }

    // A search of the whole Library forgets the files that left it.
    if request.pool.is_none() {
        let kept: HashSet<&str> = library_paths.iter().map(String::as_str).collect();
        let removed: Vec<String> = stored
            .keys()
            .filter(|path| !kept.contains(path.as_str()))
            .cloned()
            .collect();
        write_duplicate_fingerprints(app_handle, &[], &removed)?;
    }

    Ok(Some((
        all_groups(&photos, request),
        unreadable,
        is_index_scanning,
    )))
}

fn result_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    Ok(albums_dir(app_handle)?.join(RESULT_FILE))
}

/// The last result; `None` before the first search.
fn read_result(path: &Path) -> Result<Option<Vec<DuplicateGroup>>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let file: ResultFile = serde_json::from_str(&content).map_err(|error| error.to_string())?;
    Ok(Some(file.groups))
}

fn write_result(path: &Path, groups: Vec<DuplicateGroup>) -> Result<(), String> {
    let file = ResultFile {
        version: RESULT_VERSION,
        groups,
    };
    let json = serde_json::to_string(&file).map_err(|error| error.to_string())?;
    write_file_atomically(path, json.as_bytes())
}

/// Makes `kept` the user's kept photos in every group holding a photo of `decided`.
fn set_kept(groups: &mut [DuplicateGroup], decided: &HashSet<&str>, kept: &HashSet<&str>) {
    let holds = |paths: &HashSet<&str>, path: &String| paths.contains(path.as_str());
    for group in groups {
        if group.paths.iter().any(|path| holds(decided, path)) {
            group.kept = group
                .paths
                .iter()
                .filter(|path| holds(kept, path))
                .cloned()
                .collect();
        }
    }
}

/// Lets `follow` move and drop each group's photos, its keeper and its kept ones, then drops the
/// groups left with one photo; true when anything changed.
fn follow_groups(
    groups: &mut Vec<DuplicateGroup>,
    mut follow: impl FnMut(&mut Vec<String>) -> bool,
) -> bool {
    let mut changed = false;
    for group in groups.iter_mut() {
        changed |= follow(&mut group.paths);
        changed |= follow(&mut group.kept);
        let mut keeper: Vec<String> = group.keeper.take().into_iter().collect();
        changed |= follow(&mut keeper);
        group.keeper = keeper.pop();
    }
    let count = groups.len();
    groups.retain(|group| group.paths.len() > 1);
    changed || groups.len() != count
}

/// Keeps the last result and the finder's marks in step with renames, moves and deletions
/// (`sync_album_path_changes`, which holds the album lock); each written only when it changed.
pub(crate) fn follow_path_changes(
    app_handle: &AppHandle,
    mut follow: impl FnMut(&mut Vec<String>) -> bool,
) {
    marks::follow_marks(app_handle, &mut follow);
    let Ok(path) = result_path(app_handle) else {
        return;
    };
    let Ok(Some(mut groups)) = read_result(&path) else {
        return;
    };
    if follow_groups(&mut groups, follow)
        && let Err(error) = write_result(&path, groups)
    {
        log::warn!("Could not update the duplicate search result: {error}");
    }
}

/// Searches the Library for duplicates (Plan item 151), reporting its progress, and keeps the
/// result until the next search. Fails at once while another search runs.
#[tauri::command]
pub async fn find_duplicates(
    request: FindDuplicatesRequest,
    app_handle: AppHandle,
) -> Result<FindDuplicatesOutcome, String> {
    let state = app_handle.state::<AppState>();
    let token = start_cancellable_task(
        &state.duplicate_task_token,
        "A duplicate search is already running.",
    )?;
    let task_slot = state.duplicate_task_token.clone();
    let task_app_handle = app_handle.clone();
    let task = tauri::async_runtime::spawn_blocking(move || {
        let found = search(&task_app_handle, &request, &token)?;
        let Some((groups, unreadable, is_index_scanning)) = found else {
            return Ok(FindDuplicatesOutcome {
                groups: None,
                is_index_scanning: false,
                unreadable: 0,
                marked: None,
                mark_error: None,
            });
        };
        let path = result_path(&task_app_handle)?;
        {
            let _guard = lock_albums();
            write_result(&path, groups.clone())?;
        }
        let (marked, mark_error) = match &request.marks {
            Some(marking) => match marks::mark(&task_app_handle, &groups, marking) {
                Ok(marked) => (Some(marked), None),
                Err(error) => (None, Some(error)),
            },
            None => (None, None),
        };
        Ok(FindDuplicatesOutcome {
            groups: Some(groups),
            is_index_scanning,
            unreadable,
            marked,
            mark_error,
        })
    })
    .await;
    *task_slot.lock().unwrap() = None;
    task.map_err(|error| error.to_string())?
}

/// Stops the running search after the photos it is reading; false when none runs.
#[tauri::command]
pub fn cancel_find_duplicates(app_handle: AppHandle) -> bool {
    cancel_task(&app_handle.state::<AppState>().duplicate_task_token)
}

/// The last search's groups; `None` before the first search.
#[tauri::command]
pub fn get_duplicate_result(app_handle: AppHandle) -> Result<Option<Vec<DuplicateGroup>>, String> {
    let path = result_path(&app_handle)?;
    let _guard = lock_albums();
    read_result(&path)
}

/// The user's Keep and Cull choices in the Duplicates view (Plan item 175), as every photo of
/// the groups they touch stands afterwards; the frontend sets the reject flags.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateDecisions {
    /// The photos shown as Keep and as Cull, chosen or only suggested.
    keep: Vec<String>,
    cull: Vec<String>,
    /// The photos of `keep` the user chose.
    kept: Vec<String>,
    /// The photos these choices rejected, and those they gave back.
    rejected: Vec<String>,
    unrejected: Vec<String>,
    /// The keywords switched on in Find Duplicates.
    keywords: Option<MarkRequest>,
}

/// Saves `decisions`: the kept photos with the result, the rejects with the finder's marks, and
/// the finder's keywords on the photos as they now stand. Returns the keywords that changed.
#[tauri::command]
pub async fn decide_duplicates(
    decisions: DuplicateDecisions,
    app_handle: AppHandle,
) -> Result<KeywordChanges, String> {
    let order_handle = app_handle.clone();
    crate::blocking_command::run_in_file_order(&order_handle, move || {
        let decided: HashSet<&str> = decisions
            .keep
            .iter()
            .chain(&decisions.cull)
            .map(String::as_str)
            .collect();
        let kept: HashSet<&str> = decisions.kept.iter().map(String::as_str).collect();
        {
            let path = result_path(&app_handle)?;
            let _guard = lock_albums();
            if let Some(mut groups) = read_result(&path)? {
                set_kept(&mut groups, &decided, &kept);
                write_result(&path, groups)?;
            }
        }
        marks::record_rejects(&app_handle, &decisions.rejected, &decisions.unrejected)?;
        match &decisions.keywords {
            Some(request) => {
                marks::move_keywords(&app_handle, &decisions.keep, &decisions.cull, request)
            }
            None => Ok(KeywordChanges::default()),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exif(fields: &[(&str, &str)]) -> HashMap<String, String> {
        fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn photo(path: &str) -> Photo {
        Photo {
            path: path.to_owned(),
            extension: normalized_extension(Path::new(path)),
            width: 6240,
            height: 4160,
            ..Photo::default()
        }
    }

    fn with_content(mut photo: Photo, content: &str) -> Photo {
        photo.quick = Some(format!("quick-{content}"));
        photo.content = Some(content.to_owned());
        photo
    }

    fn with_shot(mut photo: Photo, key: &str) -> Photo {
        photo.capture_key = Some(key.to_owned());
        photo
    }

    fn request(rules: &[KeeperRule]) -> FindDuplicatesRequest {
        FindDuplicatesRequest {
            pool: None,
            same_stacks: Vec::new(),
            skip_keywords: Vec::new(),
            keeper_rules: rules.to_vec(),
            likely: None,
            marks: None,
        }
    }

    fn group_paths(photos: &[Photo], request: &FindDuplicatesRequest) -> Vec<Vec<String>> {
        shown_groups(photos, link_groups(photos), request)
            .into_iter()
            .map(|group| group.paths)
            .collect()
    }

    #[test]
    fn a_capture_key_tells_frames_apart_by_sub_seconds_or_image_id_else_by_name() {
        let base = [
            ("Make", "FUJIFILM"),
            ("Model", "X-T5"),
            ("SerialNumber", "123"),
            ("DateTimeOriginal", "2026:12:25 14:03:22"),
        ];
        let frame = |extra: &[(&str, &str)], name: &str| {
            let mut fields = base.to_vec();
            fields.extend_from_slice(extra);
            capture_key(&exif(&fields), name).unwrap()
        };
        assert_ne!(
            frame(&[("SubSecTimeOriginal", "37")], "A.RAF"),
            frame(&[("SubSecTimeOriginal", "47")], "A.RAF")
        );
        // With sub-seconds the name does not matter: a renamed copy still matches.
        assert_eq!(
            frame(&[("SubSecTimeOriginal", "37")], "DSCF1234.JPG"),
            frame(&[("SubSecTimeOriginal", "37")], "Holiday.jpg")
        );
        assert_ne!(
            frame(&[("ImageNumber", "1001")], "A.RAF"),
            frame(&[("ImageNumber", "1002")], "A.RAF")
        );
        // Without either (all-zero sub-seconds count as none), the original name decides.
        assert_eq!(
            frame(&[("SubSecTimeOriginal", "00")], "DSCF1234.JPG"),
            frame(&[], "dscf1234.jpg")
        );
        assert_ne!(frame(&[], "DSCF1234.JPG"), frame(&[], "DSCF1235.JPG"));
        assert_eq!(capture_key(&exif(&[("Make", "FUJIFILM")]), "A.RAF"), None);
    }

    #[test]
    fn photos_with_the_same_image_data_form_one_group() {
        let photos = vec![
            with_content(photo("/a/1.jpg"), "x"),
            with_content(photo("/b/1.jpg"), "x"),
            with_content(photo("/c/2.jpg"), "y"),
        ];
        let groups = link_groups(&photos);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].reason, DuplicateReason::SameData);
        assert_eq!(
            group_paths(&photos, &request(&[])),
            [["/a/1.jpg", "/b/1.jpg"]]
        );
    }

    #[test]
    fn one_frame_saved_as_different_files_is_a_same_shot_group() {
        let photos = vec![
            with_shot(with_content(photo("/a/1.jpg"), "x"), "frame"),
            with_shot(with_content(photo("/b/1.jpg"), "x"), "frame"),
            with_shot(with_content(photo("/c/1.jpg"), "resaved"), "frame"),
            // Same frame but another file type or pixel size is no duplicate.
            with_shot(with_content(photo("/d/1.tif"), "tiff"), "frame"),
            {
                let mut small = with_shot(with_content(photo("/e/1.jpg"), "small"), "frame");
                small.width = 1024;
                small
            },
        ];
        let groups = link_groups(&photos);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].reason, DuplicateReason::SameShot);
        assert_eq!(
            group_paths(&photos, &request(&[])),
            [["/a/1.jpg", "/b/1.jpg", "/c/1.jpg"]]
        );
    }

    #[test]
    fn files_of_one_frame_with_the_same_data_and_no_content_hash_stay_apart() {
        // Identical quick fingerprints whose content could not be read are not proven different.
        let mut a = with_shot(photo("/a/1.jpg"), "frame");
        let mut b = with_shot(photo("/b/1.jpg"), "frame");
        a.quick = Some("same".to_owned());
        b.quick = Some("same".to_owned());
        assert!(link_groups(&[a, b]).is_empty());
    }

    #[test]
    fn groups_inside_one_stack_are_left_out_when_asked() {
        let photos = vec![
            with_content(photo("/a/1.jpg"), "x"),
            with_content(photo("/b/1.jpg"), "x"),
            with_content(photo("/a/2.jpg"), "y"),
            with_content(photo("/a/3.jpg"), "y"),
        ];
        assert_eq!(
            group_paths(&photos, &request(&[])),
            [["/a/1.jpg", "/b/1.jpg"], ["/a/2.jpg", "/a/3.jpg"]]
        );

        let mut stacked = request(&[]);
        stacked.same_stacks = vec![vec!["/a/2.jpg".to_owned(), "/a/3.jpg".to_owned()]];
        assert_eq!(group_paths(&photos, &stacked), [["/a/1.jpg", "/b/1.jpg"]]);
    }

    #[test]
    fn skip_keywords_match_any_level_ignoring_case() {
        let tags = vec![
            "color:red".to_owned(),
            format!("{USER_TAG_PREFIX}Archive{KEYWORD_PATH_SEPARATOR}Keep-Copy"),
        ];
        let skip = |words: &[&str]| words.iter().map(|word| word.to_lowercase()).collect();
        assert!(has_skip_keyword(&tags, &skip(&["keep-copy"])));
        assert!(has_skip_keyword(&tags, &skip(&["ARCHIVE"])));
        assert!(!has_skip_keyword(&tags, &skip(&["red"])));
        assert!(!has_skip_keyword(&tags, &HashSet::new()));
    }

    #[test]
    fn the_first_rule_that_tells_photos_apart_picks_the_keeper() {
        let mut edited = with_content(photo("/b/edited.jpg"), "x");
        edited.is_edited = true;
        edited.rating = 1;
        let mut rated = with_content(photo("/a/rated.jpg"), "x");
        rated.rating = 5;
        let photos = vec![rated, edited];
        let rules = [KeeperRule::Edited, KeeperRule::Rating];

        let groups = shown_groups(&photos, link_groups(&photos), &request(&rules));
        assert_eq!(groups[0].paths, ["/b/edited.jpg", "/a/rated.jpg"]);
        assert_eq!(groups[0].keeper.as_deref(), Some("/b/edited.jpg"));
        assert_eq!(groups[0].keeper_rule, Some(KeeperRule::Edited));

        let groups = shown_groups(&photos, link_groups(&photos), &request(&rules[1..]));
        assert_eq!(groups[0].keeper.as_deref(), Some("/a/rated.jpg"));
        assert_eq!(groups[0].keeper_rule, Some(KeeperRule::Rating));

        // No rule tells them apart: the first by path, with no rule named.
        let groups = shown_groups(&photos, link_groups(&photos), &request(&[]));
        assert_eq!(groups[0].keeper.as_deref(), Some("/a/rated.jpg"));
        assert_eq!(groups[0].keeper_rule, None);
    }

    #[test]
    fn keeper_rules_compare_file_types_and_dates() {
        let mut raw = photo("/a/1.raf");
        raw.is_raw = true;
        let mut dng = photo("/a/1.dng");
        dng.is_raw = true;
        let tiff = photo("/a/1.tif");
        let jpeg = photo("/a/1.jpg");
        assert_eq!(compare_by(&raw, &jpeg, KeeperRule::Raw), Ordering::Greater);
        assert_eq!(
            compare_by(&raw, &dng, KeeperRule::CameraRawOverDng),
            Ordering::Greater
        );
        assert_eq!(
            compare_by(&raw, &dng, KeeperRule::DngOverCameraRaw),
            Ordering::Less
        );
        assert_eq!(
            compare_by(&tiff, &jpeg, KeeperRule::Lossless),
            Ordering::Greater
        );
        assert_eq!(
            compare_by(&tiff, &raw, KeeperRule::Lossless),
            Ordering::Equal
        );

        let mut old = photo("/a/old.jpg");
        old.file_date = 1;
        let mut new = photo("/a/new.jpg");
        new.file_date = 2;
        assert_eq!(
            compare_by(&old, &new, KeeperRule::OldestFile),
            Ordering::Greater
        );
        assert_eq!(
            compare_by(&old, &new, KeeperRule::NewestFile),
            Ordering::Less
        );
        // A capture rule needs both capture times.
        new.capture_time = Some("20261225140322.".to_owned());
        assert_eq!(
            compare_by(&old, &new, KeeperRule::OlderCapture),
            Ordering::Equal
        );
    }

    #[test]
    fn the_result_is_kept_until_the_next_search() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join(RESULT_FILE);
        assert_eq!(read_result(&path).unwrap(), None);
        let group = DuplicateGroup {
            reason: DuplicateReason::SameData,
            confidence: None,
            paths: vec!["/a/1.jpg".to_owned(), "/b/1.jpg".to_owned()],
            keeper: Some("/a/1.jpg".to_owned()),
            keeper_rule: Some(KeeperRule::Edited),
            kept: vec!["/b/1.jpg".to_owned()],
        };
        let likely = DuplicateGroup {
            reason: DuplicateReason::Likely,
            confidence: Some(78),
            ..group.clone()
        };
        write_result(&path, vec![group.clone(), likely.clone()]).unwrap();
        assert_eq!(read_result(&path).unwrap(), Some(vec![group, likely]));
    }

    #[test]
    fn likely_groups_follow_the_exact_ones_and_leave_their_photos_out() {
        let exif: HashMap<String, String> = exif(&[("DateTimeOriginal", "2026:12:25 14:03:22")]);
        let dated = |photo: Photo| Photo {
            facts: Facts::read(Path::new(&photo.path), &photo.extension, false, &exif, ""),
            ..photo
        };
        let photos = vec![
            dated(with_content(photo("/a/1.jpg"), "x")),
            dated(with_content(photo("/b/1.jpg"), "x")),
            dated(with_content(photo("/c/2.jpg"), "y")),
            dated(with_content(photo("/d/3.jpg"), "z")),
        ];
        let mut setup = request(&[]);
        setup.likely = Some(
            serde_json::from_value(serde_json::json!({
                "criteria": [{ "criterion": "captureTime", "importance": "strong" }],
                "threshold": 60,
                "captureTimeSeconds": 0,
                "gpsMeters": 5,
                "fileSizePercent": 0,
            }))
            .unwrap(),
        );
        let groups = all_groups(&photos, &setup);
        let summary: Vec<(DuplicateReason, Option<u8>, Vec<String>)> = groups
            .into_iter()
            .map(|group| (group.reason, group.confidence, group.paths))
            .collect();
        assert_eq!(
            summary,
            [
                (
                    DuplicateReason::SameData,
                    None,
                    vec!["/a/1.jpg".to_owned(), "/b/1.jpg".to_owned()]
                ),
                (
                    DuplicateReason::Likely,
                    Some(100),
                    vec!["/c/2.jpg".to_owned(), "/d/3.jpg".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn the_result_follows_moves_and_drops_groups_left_with_one_photo() {
        let group = |paths: &[&str]| DuplicateGroup {
            reason: DuplicateReason::SameData,
            confidence: None,
            paths: paths.iter().map(|path| path.to_string()).collect(),
            keeper: Some(paths[0].to_owned()),
            keeper_rule: None,
            kept: vec![paths[1].to_owned()],
        };
        let mut groups = vec![
            group(&["/a/1.jpg", "/b/1.jpg"]),
            group(&["/a/2.jpg", "/b/2.jpg", "/c/2.jpg"]),
        ];
        // Renames /a/ to /moved/ and deletes /b/.
        let changed = follow_groups(&mut groups, |paths| {
            let before = paths.clone();
            *paths = before
                .iter()
                .filter(|path| !path.starts_with("/b/"))
                .map(|path| path.replacen("/a/", "/moved/", 1))
                .collect();
            *paths != before
        });
        assert!(changed);
        // The kept /b/2.jpg is gone, so it is no longer among the kept ones.
        let left = DuplicateGroup {
            kept: Vec::new(),
            ..group(&["/moved/2.jpg", "/c/2.jpg"])
        };
        assert_eq!(groups, [left]);

        let mut deleted_keeper = vec![group(&["/a/3.jpg", "/c/3.jpg", "/d/3.jpg"])];
        follow_groups(&mut deleted_keeper, |paths| {
            let count = paths.len();
            paths.retain(|path| !path.starts_with("/a/"));
            paths.len() != count
        });
        assert_eq!(deleted_keeper[0].keeper, None);
        assert_eq!(deleted_keeper[0].paths, ["/c/3.jpg", "/d/3.jpg"]);
        assert_eq!(deleted_keeper[0].kept, ["/c/3.jpg"]);
    }

    #[test]
    fn choices_replace_the_kept_photos_of_their_own_groups_only() {
        let group = |paths: &[&str], kept: &[&str]| DuplicateGroup {
            reason: DuplicateReason::SameData,
            confidence: None,
            paths: paths.iter().map(|path| path.to_string()).collect(),
            keeper: Some(paths[0].to_owned()),
            keeper_rule: None,
            kept: kept.iter().map(|path| path.to_string()).collect(),
        };
        let mut groups = vec![
            group(&["/a/1.jpg", "/b/1.jpg"], &["/a/1.jpg"]),
            group(&["/a/2.jpg", "/b/2.jpg"], &["/b/2.jpg"]),
        ];
        let decided = HashSet::from(["/a/1.jpg", "/b/1.jpg"]);
        let kept = HashSet::from(["/b/1.jpg"]);
        set_kept(&mut groups, &decided, &kept);
        assert_eq!(groups[0].kept, ["/b/1.jpg"]);
        assert_eq!(groups[1].kept, ["/b/2.jpg"]);
    }
}
