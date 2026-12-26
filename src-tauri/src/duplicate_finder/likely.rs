//! The duplicate finder's "Likely duplicates" mode (Plan item 151, owner decision 8): photos whose
//! metadata agrees closely enough, after the owner's LrC plugin. Each criterion the user switches
//! on has an importance: Required criteria must match, the others add their weight when they match.
//! A pair's confidence is its matched weight over all enabled weight; at or above the threshold,
//! and with at least one *anchor* matched (name, capture time, file size, pixel size or location;
//! context such as camera and lens alone never makes a duplicate), the pair is linked.
//!
//! Two fixes over the plugin: groups are complete-linked (a photo joins a group only when it
//! matched every member, so a chain A~B~C does not make A and C duplicates) and a group shows its
//! weakest pair's confidence. Candidate pairs come only from sets of criteria that could reach the
//! threshold together, each found by grouping on equal values and a sorted window for tolerances,
//! so no search compares every photo with every other.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::NaiveDateTime;
use serde::Deserialize;

use super::{Photo, exif_field};
use crate::formats::HEIF_EXTENSIONS;

/// The mean Earth radius (IUGG), in metres.
const EARTH_RADIUS_METERS: f64 = 6_371_008.8;
/// The most enabled criteria a search considers: the candidate sets are found among all subsets.
const MAX_SCORED_CRITERIA: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Criterion {
    FileName,
    BaseName,
    OriginalName,
    FileType,
    FileSize,
    CaptureTime,
    Make,
    Model,
    Serial,
    Lens,
    FocalLength,
    Aperture,
    ShutterSpeed,
    Iso,
    Dimensions,
    Gps,
}

impl Criterion {
    /// Criteria that can tell a copy from a different photo on their own; context such as camera,
    /// lens and exposure cannot.
    fn is_anchor(self) -> bool {
        matches!(
            self,
            Self::FileName
                | Self::BaseName
                | Self::OriginalName
                | Self::FileSize
                | Self::CaptureTime
                | Self::Dimensions
                | Self::Gps
        )
    }

    /// Criteria matched within a tolerance, so candidates are found in a sorted window; the others
    /// match on equal values.
    fn is_windowed(self) -> bool {
        matches!(self, Self::CaptureTime | Self::FileSize | Self::Gps)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Importance {
    Required,
    Strong,
    Medium,
    Weak,
}

impl Importance {
    /// The plugin's weights; Required criteria must match and add nothing.
    fn weight(self) -> u32 {
        match self {
            Self::Required => 0,
            Self::Strong => 30,
            Self::Medium => 15,
            Self::Weak => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CriterionSetting {
    criterion: Criterion,
    importance: Importance,
}

/// The "Likely duplicates" setup (`utils/duplicates.tsx`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LikelyRequest {
    /// The criteria switched on; a criterion listed twice counts once.
    criteria: Vec<CriterionSetting>,
    /// The lowest confidence, in percent, that links two photos.
    threshold: u8,
    /// How far apart two capture times may be.
    capture_time_seconds: f64,
    /// How far apart two locations may be.
    gps_meters: f64,
    /// How much two file sizes may differ, in percent of the larger.
    file_size_percent: f64,
}

/// The side of a RAW+JPEG/HEIF pair a file is on (`utils/pairs.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PairSide {
    Raw,
    Rendered,
}

/// What the likely mode reads of a photo besides `Photo`'s own fields; text lowercase with its
/// spaces collapsed, numbers rounded to two decimals.
#[derive(Clone, Debug, Default)]
pub(super) struct Facts {
    file_name: String,
    base_name: String,
    original_name: String,
    /// The folder and base name the files of one shot share (`utils/pairs.ts`).
    shot: String,
    pair_side: Option<PairSide>,
    /// The capture time in whole seconds, and its sub-seconds when the camera wrote any.
    capture_seconds: Option<i64>,
    capture_fraction: Option<f64>,
    make: String,
    model: String,
    serial: String,
    lens: String,
    focal_length: String,
    aperture: String,
    shutter_speed: String,
    iso: String,
    /// Latitude and longitude in degrees.
    gps: Option<(f64, f64)>,
}

fn normalized_text(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The first number in `value` ("f/2.8", "50 mm"), rounded to two decimals; empty without one.
fn rounded_number(value: &str) -> String {
    let start = value.find(|c: char| c.is_ascii_digit());
    let number: String = start.map_or_else(String::new, |start| {
        value[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect()
    });
    number
        .parse::<f64>()
        .map_or_else(|_| String::new(), |number| format!("{number:.2}"))
}

/// Degrees from "41 deg 24 min 12.2 sec" (as the Library writes them, `MetadataPanel.tsx`) or a
/// plain decimal, negative for the south or west `reference`.
fn coordinate(value: &str, reference: &str) -> Option<f64> {
    let parts: Vec<f64> = value
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter_map(|part| part.parse().ok())
        .collect();
    let degrees = parts.first()?
        + parts.get(1).map_or(0.0, |minutes| minutes / 60.0)
        + parts.get(2).map_or(0.0, |seconds| seconds / 3600.0);
    let reference = reference.trim().to_uppercase();
    Some(
        if reference.starts_with('S') || reference.starts_with('W') {
            -degrees
        } else {
            degrees
        },
    )
}

fn distance_meters((lat_a, lon_a): (f64, f64), (lat_b, lon_b): (f64, f64)) -> f64 {
    let (lat_a, lat_b) = (lat_a.to_radians(), lat_b.to_radians());
    let half_lat = (lat_b - lat_a) / 2.0;
    let half_lon = (lon_b - lon_a).to_radians() / 2.0;
    let h = half_lat.sin().powi(2) + lat_a.cos() * lat_b.cos() * half_lon.sin().powi(2);
    2.0 * EARTH_RADIUS_METERS * h.sqrt().min(1.0).asin()
}

impl Facts {
    pub(super) fn read(
        path: &Path,
        extension: &str,
        is_raw: bool,
        exif: &HashMap<String, String>,
        original_name: &str,
    ) -> Self {
        let lossy = |name: &std::ffi::OsStr| name.to_string_lossy().into_owned();
        let file_name = path.file_name().map(lossy).unwrap_or_default();
        let base_name = path.file_stem().map(lossy).unwrap_or_default();
        let folder = path
            .parent()
            .map(|folder| lossy(folder.as_os_str()))
            .unwrap_or_default();
        let pair_side = if is_raw {
            Some(PairSide::Raw)
        } else if extension == "jpg" || HEIF_EXTENSIONS.contains(&extension) {
            Some(PairSide::Rendered)
        } else {
            None
        };

        let time = super::digits(exif_field(exif, &["DateTimeOriginal"]));
        let capture_seconds = time
            .get(..14)
            .and_then(|time| NaiveDateTime::parse_from_str(time, "%Y%m%d%H%M%S").ok())
            .map(|time| time.and_utc().timestamp());
        let sub_seconds = super::digits(exif_field(exif, &["SubSecTimeOriginal", "SubSecTime"]));
        let capture_fraction = (!sub_seconds.trim_matches('0').is_empty())
            .then(|| format!("0.{sub_seconds}").parse().ok())
            .flatten();

        let gps = coordinate(
            exif_field(exif, &["GPSLatitude"]),
            exif_field(exif, &["GPSLatitudeRef"]),
        )
        .zip(coordinate(
            exif_field(exif, &["GPSLongitude"]),
            exif_field(exif, &["GPSLongitudeRef"]),
        ));
        let text = |keys: &[&str]| normalized_text(exif_field(exif, keys));
        let number = |keys: &[&str]| rounded_number(exif_field(exif, keys));
        Self {
            file_name: file_name.to_lowercase(),
            base_name: base_name.to_lowercase(),
            original_name: original_name.to_lowercase(),
            shot: format!("{folder}\u{0}{base_name}"),
            pair_side,
            capture_seconds,
            capture_fraction,
            make: text(&["Make"]),
            model: text(&["Model"]),
            serial: text(&["BodySerialNumber", "SerialNumber"]),
            lens: text(&["LensModel"]),
            focal_length: number(&["FocalLength"]),
            aperture: number(&["FNumber"]),
            shutter_speed: text(&["ExposureTime"]),
            iso: number(&["PhotographicSensitivity", "ISOSpeedRatings", "ISO"]),
            gps,
        }
    }
}

/// The request made ready to compare with: criteria split by importance, tolerances checked.
struct Setup {
    required: Vec<Criterion>,
    scored: Vec<(Criterion, u32)>,
    total_weight: u32,
    has_required_anchor: bool,
    threshold: u8,
    capture_time_seconds: f64,
    gps_meters: f64,
    file_size_fraction: f64,
}

fn tolerance(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// A confidence in percent, rounded half up as the plugin does; full when only Required criteria
/// are on.
fn confidence(weight: u32, total_weight: u32) -> u8 {
    (weight * 100 + total_weight / 2)
        .checked_div(total_weight)
        .map_or(100, |percent| percent as u8)
}

impl Setup {
    fn new(request: &LikelyRequest) -> Self {
        let mut seen = HashSet::new();
        let settings: Vec<&CriterionSetting> = request
            .criteria
            .iter()
            .filter(|setting| seen.insert(setting.criterion))
            .collect();
        let required: Vec<Criterion> = settings
            .iter()
            .filter(|setting| setting.importance == Importance::Required)
            .map(|setting| setting.criterion)
            .collect();
        let scored: Vec<(Criterion, u32)> = settings
            .iter()
            .filter(|setting| setting.importance != Importance::Required)
            .map(|setting| (setting.criterion, setting.importance.weight()))
            .take(MAX_SCORED_CRITERIA)
            .collect();
        Self {
            has_required_anchor: required.iter().any(|criterion| criterion.is_anchor()),
            total_weight: scored.iter().map(|(_, weight)| weight).sum(),
            required,
            scored,
            threshold: request.threshold.min(100),
            capture_time_seconds: tolerance(request.capture_time_seconds),
            gps_meters: tolerance(request.gps_meters),
            file_size_fraction: tolerance(request.file_size_percent) / 100.0,
        }
    }

    fn has_anchor(&self) -> bool {
        self.has_required_anchor || self.scored.iter().any(|(c, _)| c.is_anchor())
    }

    fn passes(&self, weight: u32) -> bool {
        confidence(weight, self.total_weight) >= self.threshold
    }

    /// The value a criterion compares on equality; `None` when the photo lacks it.
    fn exact_key(photo: &Photo, criterion: Criterion) -> Option<String> {
        let facts = &photo.facts;
        let key = match criterion {
            Criterion::FileName => facts.file_name.clone(),
            Criterion::BaseName => facts.base_name.clone(),
            Criterion::OriginalName => facts.original_name.clone(),
            Criterion::FileType => photo.extension.clone(),
            Criterion::Make => facts.make.clone(),
            Criterion::Model => facts.model.clone(),
            Criterion::Serial => facts.serial.clone(),
            Criterion::Lens => facts.lens.clone(),
            Criterion::FocalLength => facts.focal_length.clone(),
            Criterion::Aperture => facts.aperture.clone(),
            Criterion::ShutterSpeed => facts.shutter_speed.clone(),
            Criterion::Iso => facts.iso.clone(),
            // Either orientation: a rotated export keeps its pixels.
            Criterion::Dimensions if photo.width > 0 && photo.height > 0 => {
                let (long, short) = if photo.width >= photo.height {
                    (photo.width, photo.height)
                } else {
                    (photo.height, photo.width)
                };
                format!("{long}x{short}")
            }
            Criterion::Dimensions
            | Criterion::FileSize
            | Criterion::CaptureTime
            | Criterion::Gps => String::new(),
        };
        (!key.is_empty()).then_some(key)
    }

    /// A windowed criterion's value to sort on; `None` when the photo lacks it.
    fn window_value(photo: &Photo, criterion: Criterion) -> Option<f64> {
        match criterion {
            Criterion::CaptureTime => photo.facts.capture_seconds.map(|seconds| seconds as f64),
            Criterion::FileSize => (photo.file_len > 0).then_some(photo.file_len as f64),
            Criterion::Gps => photo.facts.gps.map(|(latitude, _)| latitude),
            _ => None,
        }
    }

    /// Whether `high` (sorted at or after `low`) may still match `low` in the window: a superset
    /// of the matches, which `matches` settles.
    fn in_window(&self, criterion: Criterion, low: f64, high: f64) -> bool {
        match criterion {
            // A whole second's slack, for times with and without sub-seconds.
            Criterion::CaptureTime => high - low <= self.capture_time_seconds + 1.0,
            Criterion::FileSize => high - low <= self.file_size_fraction * high,
            // In degrees of latitude, each spanning the radius times π/180 metres.
            Criterion::Gps => {
                high - low <= self.gps_meters / EARTH_RADIUS_METERS.to_radians() + 1e-9
            }
            _ => false,
        }
    }

    fn matches(&self, a: &Photo, b: &Photo, criterion: Criterion) -> bool {
        match criterion {
            Criterion::CaptureTime => {
                let (Some(seconds_a), Some(seconds_b)) =
                    (a.facts.capture_seconds, b.facts.capture_seconds)
                else {
                    return false;
                };
                // Sub-seconds count only when both have them: a copy may have lost them.
                let gap = match (a.facts.capture_fraction, b.facts.capture_fraction) {
                    (Some(fraction_a), Some(fraction_b)) => {
                        ((seconds_a - seconds_b) as f64 + fraction_a - fraction_b).abs()
                    }
                    _ => (seconds_a - seconds_b).abs() as f64,
                };
                gap <= self.capture_time_seconds + 1e-9
            }
            Criterion::FileSize => {
                let (low, high) = (a.file_len.min(b.file_len), a.file_len.max(b.file_len));
                low > 0 && (high - low) as f64 <= self.file_size_fraction * high as f64
            }
            Criterion::Gps => a
                .facts
                .gps
                .zip(b.facts.gps)
                .is_some_and(|(a, b)| distance_meters(a, b) <= self.gps_meters + 1e-9),
            _ => Self::exact_key(a, criterion)
                .is_some_and(|key| Self::exact_key(b, criterion) == Some(key)),
        }
    }

    /// The pair's confidence when it is linked.
    fn compare(&self, a: &Photo, b: &Photo) -> Option<u8> {
        let is_own_pair = a.facts.shot == b.facts.shot
            && a.facts.pair_side.is_some()
            && b.facts.pair_side.is_some()
            && a.facts.pair_side != b.facts.pair_side;
        if is_own_pair
            || !self
                .required
                .iter()
                .all(|&criterion| self.matches(a, b, criterion))
        {
            return None;
        }
        let mut weight = 0;
        let mut has_anchor = self.has_required_anchor;
        for &(criterion, criterion_weight) in &self.scored {
            if self.matches(a, b, criterion) {
                weight += criterion_weight;
                has_anchor |= criterion.is_anchor();
            }
        }
        let confidence = confidence(weight, self.total_weight);
        (has_anchor && confidence >= self.threshold).then_some(confidence)
    }

    /// The smallest sets of scored criteria that link a pair when all of them match: every
    /// linked pair matches all of one of them.
    fn linking_sets(&self) -> Vec<Vec<Criterion>> {
        let count = self.scored.len();
        let links = |mask: u32| {
            let members = (0..count).filter(|&bit| mask & (1 << bit) != 0);
            let weight: u32 = members.clone().map(|bit| self.scored[bit].1).sum();
            let has_anchor = self.has_required_anchor
                || members.clone().any(|bit| self.scored[bit].0.is_anchor());
            has_anchor && self.passes(weight)
        };
        (0..1u32 << count)
            .filter(|&mask| {
                links(mask)
                    && (0..count)
                        .filter(|&bit| mask & (1 << bit) != 0)
                        .all(|bit| !links(mask & !(1 << bit)))
            })
            .map(|mask| {
                (0..count)
                    .filter(|&bit| mask & (1 << bit) != 0)
                    .map(|bit| self.scored[bit].0)
                    .collect()
            })
            .collect()
    }

    /// The pairs among `candidates` that match all of `criteria`'s values or windows.
    fn candidate_pairs(
        &self,
        photos: &[Photo],
        candidates: &[usize],
        criteria: &[Criterion],
        pairs: &mut HashSet<(usize, usize)>,
    ) {
        let sweep = criteria.iter().copied().find(|c| c.is_windowed());
        let exact: Vec<Criterion> = criteria
            .iter()
            .copied()
            .filter(|c| !c.is_windowed())
            .collect();
        let mut groups: HashMap<Vec<String>, Vec<(f64, usize)>> = HashMap::new();
        for &index in candidates {
            let photo = &photos[index];
            let key: Option<Vec<String>> = exact
                .iter()
                .map(|&criterion| Self::exact_key(photo, criterion))
                .collect();
            let value = match sweep {
                Some(criterion) => Self::window_value(photo, criterion),
                None => Some(0.0),
            };
            if let Some((key, value)) = key.zip(value) {
                groups.entry(key).or_default().push((value, index));
            }
        }
        for members in groups.values_mut().filter(|members| members.len() > 1) {
            members.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (position, &(low, a)) in members.iter().enumerate() {
                for &(high, b) in &members[position + 1..] {
                    if sweep.is_some_and(|criterion| !self.in_window(criterion, low, high)) {
                        break;
                    }
                    pairs.insert((a.min(b), a.max(b)));
                }
            }
        }
    }
}

/// Merges linked pairs, strongest first, into groups whose every two photos are linked; each with
/// its weakest pair's confidence.
fn complete_link(mut links: Vec<(usize, usize, u8)>) -> Vec<(u8, Vec<usize>)> {
    links.sort_by(|a, b| b.2.cmp(&a.2).then((a.0, a.1).cmp(&(b.0, b.1))));
    let linked: HashMap<(usize, usize), u8> = links.iter().map(|&(a, b, c)| ((a, b), c)).collect();
    let confidence_of = |a: usize, b: usize| linked.get(&(a.min(b), a.max(b))).copied();

    let mut groups: Vec<(u8, Vec<usize>)> = Vec::new();
    let mut group_of: HashMap<usize, usize> = HashMap::new();
    for &(a, b, _) in &links {
        let (group_a, group_b) = (group_of.get(&a).copied(), group_of.get(&b).copied());
        if group_a.is_some() && group_a == group_b {
            continue;
        }
        let members = |group: Option<usize>, photo: usize| {
            group.map_or((u8::MAX, vec![photo]), |group| groups[group].clone())
        };
        let ((confidence_a, members_a), (confidence_b, members_b)) =
            (members(group_a, a), members(group_b, b));
        let weakest = members_a
            .iter()
            .flat_map(|&x| members_b.iter().map(move |&y| (x, y)))
            .map(|(x, y)| confidence_of(x, y))
            .try_fold(confidence_a.min(confidence_b), |weakest, confidence| {
                confidence.map(|confidence| weakest.min(confidence))
            });
        let Some(weakest) = weakest else {
            continue;
        };
        let target = group_a.or(group_b).unwrap_or_else(|| {
            groups.push((weakest, Vec::new()));
            groups.len() - 1
        });
        for &photo in members_a.iter().chain(&members_b) {
            group_of.insert(photo, target);
        }
        let mut merged: Vec<usize> = members_a.into_iter().chain(members_b).collect();
        merged.sort_unstable();
        merged.dedup();
        groups[target] = (weakest, merged);
        if let Some(emptied) = group_a.zip(group_b).map(|(_, group_b)| group_b) {
            groups[emptied].1.clear();
        }
    }
    groups
        .into_iter()
        .filter(|(_, members)| members.len() > 1)
        .collect()
}

/// The likely groups among `candidates` (indices into `photos`), each with its confidence; none
/// when no anchor criterion is switched on.
pub(super) fn likely_groups(
    photos: &[Photo],
    candidates: &[usize],
    request: &LikelyRequest,
) -> Vec<(u8, Vec<usize>)> {
    let setup = Setup::new(request);
    if !setup.has_anchor() {
        return Vec::new();
    }
    let mut pairs = HashSet::new();
    for set in setup.linking_sets() {
        let criteria: Vec<Criterion> = setup.required.iter().copied().chain(set).collect();
        setup.candidate_pairs(photos, candidates, &criteria, &mut pairs);
    }
    let links: Vec<(usize, usize, u8)> = pairs
        .into_iter()
        .filter_map(|(a, b)| {
            setup
                .compare(&photos[a], &photos[b])
                .map(|confidence| (a, b, confidence))
        })
        .collect();
    complete_link(links)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(criterion: Criterion, importance: Importance) -> CriterionSetting {
        CriterionSetting {
            criterion,
            importance,
        }
    }

    fn request(criteria: &[(Criterion, Importance)], threshold: u8) -> LikelyRequest {
        LikelyRequest {
            criteria: criteria.iter().map(|&(c, i)| setting(c, i)).collect(),
            threshold,
            capture_time_seconds: 0.0,
            gps_meters: 5.0,
            file_size_percent: 0.0,
        }
    }

    fn shot(path: &str, time: &str, model: &str) -> Photo {
        let exif: HashMap<String, String> = [("DateTimeOriginal", time), ("Model", model)]
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        let path_ref = Path::new(path);
        let extension = super::super::normalized_extension(path_ref);
        let name = path_ref.file_name().unwrap().to_string_lossy().into_owned();
        Photo {
            path: path.to_owned(),
            is_raw: extension == "raf",
            facts: Facts::read(path_ref, &extension, extension == "raf", &exif, &name),
            extension,
            width: 6240,
            height: 4160,
            file_len: 1000,
            ..Photo::default()
        }
    }

    fn groups(photos: &[Photo], request: &LikelyRequest) -> Vec<(u8, Vec<usize>)> {
        let candidates: Vec<usize> = (0..photos.len()).collect();
        let mut groups = likely_groups(photos, &candidates, request);
        groups.sort_by(|a, b| a.1.cmp(&b.1));
        groups
    }

    use Criterion::*;
    use Importance::*;

    #[test]
    fn facts_read_times_numbers_and_locations() {
        let exif: HashMap<String, String> = [
            ("DateTimeOriginal", "2026:12:25 14:03:22"),
            ("SubSecTimeOriginal", "370"),
            ("FNumber", "f/2.8"),
            ("FocalLength", "50 mm"),
            ("GPSLatitude", "41 deg 24 min 12.2 sec"),
            ("GPSLatitudeRef", "N"),
            ("GPSLongitude", "2 deg 10 min 26.5 sec"),
            ("GPSLongitudeRef", "W"),
        ]
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
        let facts = Facts::read(Path::new("/a/DSCF1.JPG"), "jpg", false, &exif, "DSCF1.JPG");
        assert_eq!(facts.capture_fraction, Some(0.37));
        assert!(facts.capture_seconds.is_some());
        assert_eq!(facts.aperture, "2.80");
        assert_eq!(facts.focal_length, "50.00");
        let (latitude, longitude) = facts.gps.unwrap();
        assert!((latitude - 41.403_389).abs() < 1e-5);
        assert!((longitude + 2.174_028).abs() < 1e-5);
        assert_eq!(facts.base_name, "dscf1");
        assert_eq!(facts.pair_side, Some(PairSide::Rendered));
    }

    #[test]
    fn confidence_is_matched_weight_over_enabled_weight() {
        let photos = vec![
            shot("/a/1.jpg", "2026:12:25 14:03:22", "X-T5"),
            shot("/b/2.jpg", "2026:12:25 14:03:22", "X-T5"),
        ];
        // Time 30 + model 30 of time 30, model 30, base name 5 (the names differ): 92 %.
        let balanced = request(
            &[(CaptureTime, Strong), (Model, Strong), (BaseName, Weak)],
            60,
        );
        assert_eq!(groups(&photos, &balanced), [(92, vec![0, 1])]);
        let strict = request(
            &[(CaptureTime, Strong), (Model, Strong), (BaseName, Weak)],
            95,
        );
        assert!(groups(&photos, &strict).is_empty());
    }

    #[test]
    fn a_required_criterion_must_match_and_an_anchor_must_match() {
        let photos = vec![
            shot("/a/1.jpg", "2026:12:25 14:03:22", "X-T5"),
            shot("/b/2.jpg", "2026:12:25 14:03:22", "X-T5"),
        ];
        let needs_name = request(&[(BaseName, Required), (CaptureTime, Strong)], 0);
        assert!(groups(&photos, &needs_name).is_empty());
        // The model alone is context: no anchor matched.
        let context = request(&[(Model, Strong), (BaseName, Weak)], 50);
        assert!(groups(&photos, &context).is_empty());
        let no_anchor = request(&[(Model, Strong)], 0);
        assert!(groups(&photos, &no_anchor).is_empty());
    }

    #[test]
    fn capture_times_match_within_the_tolerance_and_sub_seconds_count_when_both_have_them() {
        let mut photos = vec![
            shot("/a/1.jpg", "2026:12:25 14:03:22", "X-T5"),
            shot("/b/2.jpg", "2026:12:25 14:03:24", "X-T5"),
        ];
        let mut setup = request(&[(CaptureTime, Strong)], 50);
        assert!(groups(&photos, &setup).is_empty());
        setup.capture_time_seconds = 2.0;
        assert_eq!(groups(&photos, &setup).len(), 1);

        // Burst frames of one second differ in sub-seconds; a copy that lost them still matches.
        setup.capture_time_seconds = 0.0;
        photos[1] = shot("/b/2.jpg", "2026:12:25 14:03:22", "X-T5");
        photos[0].facts.capture_fraction = Some(0.1);
        photos[1].facts.capture_fraction = Some(0.5);
        assert!(groups(&photos, &setup).is_empty());
        photos[1].facts.capture_fraction = None;
        assert_eq!(groups(&photos, &setup).len(), 1);
    }

    #[test]
    fn a_raw_and_its_own_jpeg_never_match() {
        let photos = vec![
            shot("/a/DSCF1.RAF", "2026:12:25 14:03:22", "X-T5"),
            shot("/a/DSCF1.JPG", "2026:12:25 14:03:22", "X-T5"),
            shot("/b/DSCF1.JPG", "2026:12:25 14:03:22", "X-T5"),
        ];
        let setup = request(&[(CaptureTime, Strong)], 50);
        // The copy in /b matches either; the RAW and its JPEG cannot share a group.
        assert_eq!(groups(&photos, &setup), [(100, vec![0, 2])]);
    }

    #[test]
    fn a_chain_does_not_join_photos_that_never_matched() {
        // 1~2 and 2~3 within 2 s, 1 and 3 four seconds apart.
        let photos = vec![
            shot("/a/1.jpg", "2026:12:25 14:03:20", "X-T5"),
            shot("/a/2.jpg", "2026:12:25 14:03:22", "X-T5"),
            shot("/a/3.jpg", "2026:12:25 14:03:24", "X-T5"),
        ];
        let mut setup = request(&[(CaptureTime, Strong)], 50);
        setup.capture_time_seconds = 2.0;
        let found = groups(&photos, &setup);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.len(), 2);
    }

    #[test]
    fn a_group_shows_its_weakest_pair() {
        let links = vec![(0, 1, 90), (0, 2, 70), (1, 2, 80)];
        assert_eq!(complete_link(links), [(70, vec![0, 1, 2])]);
    }

    #[test]
    fn locations_match_within_the_tolerance_in_metres() {
        let mut photos = vec![shot("/a/1.jpg", "", "X-T5"), shot("/b/2.jpg", "", "X-T5")];
        photos[0].facts.gps = Some((41.403_389, 2.174_028));
        // About 3 m north.
        photos[1].facts.gps = Some((41.403_416, 2.174_028));
        let mut setup = request(&[(Gps, Strong)], 50);
        assert_eq!(groups(&photos, &setup).len(), 1);
        setup.gps_meters = 1.0;
        assert!(groups(&photos, &setup).is_empty());
    }

    #[test]
    fn only_sets_that_can_reach_the_threshold_find_candidates() {
        let setup = Setup::new(&request(
            &[
                (CaptureTime, Strong),
                (Model, Strong),
                (Dimensions, Medium),
                (FileSize, Weak),
            ],
            60,
        ));
        // 80 in all, 48 needed. Pixel size with the model (45) falls short, so photos that share
        // only those two are never compared.
        assert_eq!(
            setup.linking_sets(),
            [
                vec![CaptureTime, Model],
                vec![CaptureTime, Dimensions, FileSize],
                vec![Model, Dimensions, FileSize],
            ]
        );
    }
}
