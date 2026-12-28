//! Show Focus Point (Plan item 112): the autofocus area the camera recorded, read from the
//! maker notes of OM System/Olympus, Fujifilm and Canon photos (ORF, RAF, CR2, CR3 and their
//! JPEGs). Only the start of the file is read, only for the photo on screen while the overlay
//! is on, and each result is kept for the session, so library scans stay as fast as before.
//! Every offset is checked, so a damaged file gives no area instead of a panic.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use rawler::decoders::Orientation;
use serde::Serialize;

use crate::file_management::parse_virtual_path;

/// Enough for the EXIF and every maker note read here: they sit in the first ~50 KB of the file.
pub const READ_LIMIT: u64 = 256 * 1024;
/// Session results by file, cleared when the map grows past this.
const CACHE_LIMIT: usize = 1024;
/// The most values one tag is read with (Canon's AF arrays stay far below).
const MAX_VALUES: usize = 4096;

const TAG_MAKE: u16 = 0x010f;
const TAG_MODEL: u16 = 0x0110;
const TAG_ORIENTATION: u16 = 0x0112;
const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_MAKER_NOTE: u16 = 0x927c;

const OLYMPUS_CAMERA_SETTINGS: u16 = 0x2020;
const OLYMPUS_AF_POINT_SELECTED: u16 = 0x0305;
const OLYMPUS_AF_TARGET_INFO: u16 = 0x030a;
const FUJIFILM_FOCUS_PIXEL: u16 = 0x1023;
const CANON_AF_INFO2: u16 = 0x0026;
const CANON_AF_INFO3: u16 = 0x003c;

/// The box holding a CR3's metadata (CMT1–CMT4).
const CANON_CR3_UUID: [u8; 16] = [
    0x85, 0xc0, 0xb6, 0x87, 0x82, 0x0f, 0x11, 0xe0, 0x81, 0x11, 0xf4, 0xce, 0x46, 0x2b, 0x6a, 0x48,
];

/// An AF area as fractions of the photo as it loads (camera orientation applied): left, top,
/// width and height. A size of 0 marks a point (Fujifilm records only the centre).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FocusArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What a maker note records, in the sensor's frame (before the camera orientation).
#[derive(Clone, Debug, PartialEq)]
enum Recorded {
    /// Areas as fractions of the frame.
    Areas(Vec<FocusArea>),
    /// Fujifilm's FocusPixel: a point in pixels of the full-size image.
    Pixel(f64, f64),
}

#[derive(Clone, Debug, PartialEq)]
struct FocusRecord {
    recorded: Recorded,
    /// The EXIF orientation the photo loads with.
    orientation: u16,
}

static RECORDS: LazyLock<Mutex<HashMap<String, Option<FocusRecord>>>> =
    LazyLock::new(Default::default);

/// The AF areas of the photo at `path` (a virtual copy reads its original), as fractions of
/// the photo as it loads at `width` × `height` pixels; empty when the camera recorded none
/// (manual focus) or its maker notes are not read.
#[tauri::command]
pub async fn get_focus_areas(path: String, width: u32, height: u32) -> Vec<FocusArea> {
    let (source, _) = parse_virtual_path(&path);
    let key = source.to_string_lossy().into_owned();
    let cached = RECORDS.lock().unwrap().get(&key).cloned();
    let record = match cached {
        Some(record) => record,
        None => {
            let record = tauri::async_runtime::spawn_blocking(move || read_file(&source))
                .await
                .ok()
                .flatten();
            let mut records = RECORDS.lock().unwrap();
            if records.len() >= CACHE_LIMIT {
                records.clear();
            }
            records.insert(key, record.clone());
            record
        }
    };
    record.map_or_else(Vec::new, |record| record.areas(width, height))
}

fn read_file(path: &Path) -> Option<FocusRecord> {
    let mut data = Vec::new();
    File::open(path)
        .ok()?
        .take(READ_LIMIT)
        .read_to_end(&mut data)
        .ok()?;
    read_record(&data)
}

impl FocusRecord {
    /// The areas as fractions of the photo as it loads at `width` × `height` pixels.
    fn areas(&self, width: u32, height: u32) -> Vec<FocusArea> {
        let orientation = Orientation::from_u16(self.orientation).unwrap_or(Orientation::Normal);
        let sensor_areas = match &self.recorded {
            Recorded::Areas(areas) => areas.clone(),
            Recorded::Pixel(x, y) => {
                // The sensor's frame: a quarter turn swaps the loaded photo's sides.
                let is_turned = matches!(
                    orientation,
                    Orientation::Transpose
                        | Orientation::Rotate90
                        | Orientation::Transverse
                        | Orientation::Rotate270
                );
                let (frame_width, frame_height) = if is_turned {
                    (height, width)
                } else {
                    (width, height)
                };
                if frame_width == 0 || frame_height == 0 {
                    return Vec::new();
                }
                vec![FocusArea {
                    x: x / f64::from(frame_width),
                    y: y / f64::from(frame_height),
                    width: 0.0,
                    height: 0.0,
                }]
            }
        };
        sensor_areas
            .into_iter()
            .filter_map(clamp_area)
            .map(|area| orient_area(area, orientation))
            .collect()
    }
}

/// The area kept inside the frame, or `None` when its centre lies outside it.
fn clamp_area(area: FocusArea) -> Option<FocusArea> {
    let centre = (area.x + area.width / 2.0, area.y + area.height / 2.0);
    let is_inside = |value: f64| value.is_finite() && (0.0..=1.0).contains(&value);
    if !is_inside(centre.0) || !is_inside(centre.1) || area.width < 0.0 || area.height < 0.0 {
        return None;
    }
    let (left, top) = (area.x.max(0.0), area.y.max(0.0));
    let (right, bottom) = (
        (area.x + area.width).min(1.0),
        (area.y + area.height).min(1.0),
    );
    Some(FocusArea {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// A point of the sensor's frame in the photo as it loads, as `apply_orientation` turns it.
fn orient_point((x, y): (f64, f64), orientation: Orientation) -> (f64, f64) {
    match orientation {
        Orientation::Normal => (x, y),
        Orientation::HorizontalFlip => (1.0 - x, y),
        Orientation::Rotate180 => (1.0 - x, 1.0 - y),
        Orientation::VerticalFlip => (x, 1.0 - y),
        Orientation::Transpose => (y, x),
        Orientation::Rotate90 => (1.0 - y, x),
        Orientation::Transverse => (1.0 - y, 1.0 - x),
        Orientation::Rotate270 => (y, 1.0 - x),
    }
}

fn orient_area(area: FocusArea, orientation: Orientation) -> FocusArea {
    let (x0, y0) = orient_point((area.x, area.y), orientation);
    let (x1, y1) = orient_point((area.x + area.width, area.y + area.height), orientation);
    FocusArea {
        x: x0.min(x1),
        y: y0.min(y1),
        width: (x1 - x0).abs(),
        height: (y1 - y0).abs(),
    }
}

/// Where a file's first bytes keep their EXIF.
enum ExifStart<'a> {
    /// A TIFF structure (IFD0 and its EXIF IFD).
    Tiff(&'a [u8]),
    /// A CR3's metadata box, holding CMT1 (IFD0) to CMT4.
    Cr3(&'a [u8]),
}

/// The EXIF in a file's first bytes: a RAF, a JPEG, a CR3 or a TIFF-based RAW.
fn exif_start(data: &[u8]) -> Option<ExifStart<'_>> {
    if data.starts_with(b"FUJIFILMCCD-RAW ") {
        // The embedded JPEG (offset and length at 84 and 88) holds the EXIF.
        let start = be_u32(data, 84)? as usize;
        let end = start
            .checked_add(be_u32(data, 88)? as usize)?
            .min(data.len());
        return jpeg_exif(data.get(start..end)?).map(ExifStart::Tiff);
    }
    if data.starts_with(&[0xff, 0xd8]) {
        return jpeg_exif(data).map(ExifStart::Tiff);
    }
    if data.get(4..8) == Some(b"ftyp") {
        let moov = find_box(data, b"moov")?;
        let metadata = boxes(moov)
            .find(|(kind, body)| kind == b"uuid" && body.starts_with(&CANON_CR3_UUID))?
            .1
            .get(16..)?;
        return Some(ExifStart::Cr3(metadata));
    }
    Some(ExifStart::Tiff(data))
}

/// The focus record of a file's first bytes.
fn read_record(data: &[u8]) -> Option<FocusRecord> {
    match exif_start(data)? {
        ExifStart::Tiff(tiff) => read_tiff(tiff),
        ExifStart::Cr3(metadata) => read_cr3(metadata),
    }
}

/// The EXIF orientation of a file's first `READ_LIMIT` bytes (a RAF, a JPEG, a CR3 or a
/// TIFF-based RAW); 1 (upright) when the EXIF has none. Also turns the previews of photos on a
/// camera upright (`camera_import`, macOS only so far).
#[cfg(any(target_os = "macos", test))]
pub fn read_orientation(data: &[u8]) -> Option<u16> {
    let ifd0 = match exif_start(data)? {
        ExifStart::Tiff(tiff) => tiff,
        ExifStart::Cr3(metadata) => find_box(metadata, b"CMT1")?,
    };
    let (tiff, ifd0) = Tiff::from_header(ifd0)?;
    Some(tiff.orientation(ifd0))
}

fn be_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// The TIFF structure in a JPEG's EXIF (APP1) segment.
fn jpeg_exif(data: &[u8]) -> Option<&[u8]> {
    let mut at = 2;
    while data.get(at) == Some(&0xff) {
        let marker = *data.get(at + 1)?;
        let length = u16::from_be_bytes(data.get(at + 2..at + 4)?.try_into().ok()?) as usize;
        let segment = data.get(at + 4..at + 2 + length)?;
        if marker == 0xe1 && segment.starts_with(b"Exif\0\0") {
            return Some(&segment[6..]);
        }
        if marker == 0xda {
            break;
        }
        at += 2 + length;
    }
    None
}

fn read_tiff(data: &[u8]) -> Option<FocusRecord> {
    let (tiff, ifd0) = Tiff::from_header(data)?;
    let make = tiff.text_tag(ifd0, TAG_MAKE).unwrap_or_default();
    let model = tiff.text_tag(ifd0, TAG_MODEL).unwrap_or_default();
    let exif = tiff.sub_ifd(tiff.find(ifd0, TAG_EXIF_IFD)?)?;
    let note = tiff.find(exif, TAG_MAKER_NOTE)?;
    // A maker note longer than the bytes read keeps what was read.
    let end = note.at.checked_add(note.count)?.min(data.len());
    let note_data = data.get(note.at..end)?;
    Some(FocusRecord {
        recorded: read_maker_note(tiff, note.at, note_data, &make, &model)?,
        orientation: tiff.orientation(ifd0),
    })
}

fn read_maker_note(
    main: Tiff,
    at: usize,
    note: &[u8],
    make: &str,
    model: &str,
) -> Option<Recorded> {
    let byte_order = |at: usize| match note.get(at..at + 2)? {
        b"II" => Some(true),
        b"MM" => Some(false),
        _ => None,
    };
    // Olympus's newer headers and Fujifilm's count offsets from the maker note's start.
    if note.starts_with(b"OLYMPUS\0") {
        let little = byte_order(8)?;
        return read_olympus(Tiff { data: note, little }, 12);
    }
    if note.starts_with(b"OM SYSTEM\0") {
        let little = byte_order(12)?;
        return read_olympus(Tiff { data: note, little }, 16);
    }
    if note.starts_with(b"OLYMP\0") {
        return read_olympus(main, at + 8);
    }
    if note.starts_with(b"FUJIFILM") {
        let note = Tiff {
            data: note,
            little: true,
        };
        return read_fujifilm(note, note.u32(8)? as usize);
    }
    if make.starts_with("Canon") {
        return read_canon(main, at, is_powershot(model));
    }
    None
}

/// CameraSettings: AFTargetInfo (OM series: the area that focused in a 640 × 480 frame), else
/// AFPointSelected (fractions of the frame, two corners). All zero in manual focus.
fn read_olympus(note: Tiff, ifd: usize) -> Option<Recorded> {
    let settings = note.sub_ifd(note.find(ifd, OLYMPUS_CAMERA_SETTINGS)?)?;
    if let Some(info) = note.find(settings, OLYMPUS_AF_TARGET_INFO) {
        // AFFrameSize (width, height), then AFFocusArea (left, top, width, height).
        let values = note.u16s(info)?;
        let [frame_width, frame_height, left, top, width, height] =
            [0, 1, 2, 3, 4, 5].map(|i| values.get(i).map_or(0.0, |&v| f64::from(v)));
        if frame_width == 0.0 || frame_height == 0.0 || width == 0.0 || height == 0.0 {
            return None;
        }
        return Some(Recorded::Areas(vec![FocusArea {
            x: left / frame_width,
            y: top / frame_height,
            width: width / frame_width,
            height: height / frame_height,
        }]));
    }
    let values = note.rationals(note.find(settings, OLYMPUS_AF_POINT_SELECTED)?)?;
    let [left, top, right, bottom] = [1, 2, 3, 4].map(|i| values.get(i).copied().unwrap_or(0.0));
    if [left, top, right, bottom].iter().all(|&v| v == 0.0) {
        return None;
    }
    Some(Recorded::Areas(vec![FocusArea {
        x: left.min(right),
        y: top.min(bottom),
        width: (right - left).abs(),
        height: (bottom - top).abs(),
    }]))
}

/// FocusPixel: the focus point in pixels of the full-size image.
fn read_fujifilm(note: Tiff, ifd: usize) -> Option<Recorded> {
    let values = note.u16s(note.find(ifd, FUJIFILM_FOCUS_PIXEL)?)?;
    let (x, y) = (*values.first()?, *values.get(1)?);
    (x > 0 || y > 0).then(|| Recorded::Pixel(f64::from(x), f64::from(y)))
}

fn is_powershot(model: &str) -> bool {
    model.contains("PowerShot")
}

/// AFInfo2 (or AFInfo3): every AF point's size and centre, measured from the AF image's
/// centre (Y up on EOS, down on PowerShot), and a bit mask of the points in focus.
fn read_canon(note: Tiff, ifd: usize, is_y_down: bool) -> Option<Recorded> {
    let entry = note
        .find(ifd, CANON_AF_INFO2)
        .or_else(|| note.find(ifd, CANON_AF_INFO3))?;
    let values = note.u16s(entry)?;
    let count = *values.get(2)? as usize;
    // AFImageWidth / Height, or CanonImageWidth / Height when those are 0.
    let (mut width, mut height) = (f64::from(*values.get(6)?), f64::from(*values.get(7)?));
    if width == 0.0 || height == 0.0 {
        (width, height) = (f64::from(*values.get(4)?), f64::from(*values.get(5)?));
    }
    if count == 0 || width == 0.0 || height == 0.0 {
        return None;
    }
    let signed = |i: usize| values.get(i).map(|&v| f64::from(v as i16));
    let mut areas = Vec::new();
    for point in 0..count {
        let mask = *values.get(8 + 4 * count + point / 16)?;
        if (mask >> (point % 16)) & 1 == 0 {
            continue;
        }
        let area_width = signed(8 + point)?;
        let area_height = signed(8 + count + point)?;
        let centre_x = width / 2.0 + signed(8 + 2 * count + point)?;
        let offset_y = signed(8 + 3 * count + point)?;
        let centre_y = height / 2.0 + if is_y_down { offset_y } else { -offset_y };
        areas.push(FocusArea {
            x: (centre_x - area_width / 2.0) / width,
            y: (centre_y - area_height / 2.0) / height,
            width: area_width / width,
            height: area_height / height,
        });
    }
    (!areas.is_empty()).then_some(Recorded::Areas(areas))
}

/// A CR3's metadata box: the orientation and model from CMT1 (IFD0) and the Canon maker note
/// in CMT3.
fn read_cr3(metadata: &[u8]) -> Option<FocusRecord> {
    let (ifd0_tiff, ifd0) = Tiff::from_header(find_box(metadata, b"CMT1")?)?;
    let (note, note_ifd) = Tiff::from_header(find_box(metadata, b"CMT3")?)?;
    let model = ifd0_tiff.text_tag(ifd0, TAG_MODEL).unwrap_or_default();
    Some(FocusRecord {
        recorded: read_canon(note, note_ifd, is_powershot(&model))?,
        orientation: ifd0_tiff.orientation(ifd0),
    })
}

fn find_box<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data)
        .find(|(found, _)| found == kind)
        .map(|(_, body)| body)
}

/// The boxes of an ISO base media file in `data` as (type, body); the last one may be cut
/// off where the read stopped.
fn boxes(data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let size = u64::from(be_u32(data, at)?);
        let kind: [u8; 4] = data.get(at + 4..at + 8)?.try_into().ok()?;
        let (header, size) = match size {
            1 => (
                16,
                u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?),
            ),
            0 => (8, (data.len() - at) as u64),
            size => (8, size),
        };
        if size < header as u64 {
            return None;
        }
        let end = at
            .saturating_add(usize::try_from(size).unwrap_or(usize::MAX))
            .min(data.len());
        let body = data.get(at + header..end)?;
        at = end;
        Some((kind, body))
    })
}

/// A TIFF structure inside `data`, whose offsets count from `data`'s start.
#[derive(Clone, Copy)]
struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}

/// An IFD entry; `at` is where its value starts in the TIFF's data.
#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    kind: u16,
    count: usize,
    at: usize,
}

fn type_size(kind: u16) -> usize {
    match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => 0,
    }
}

impl<'a> Tiff<'a> {
    /// A TIFF header at `data`'s start and its first IFD; ORF's own magic numbers count too.
    fn from_header(data: &'a [u8]) -> Option<(Self, usize)> {
        let little = match data.get(0..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let tiff = Self { data, little };
        matches!(tiff.u16(2)?, 42 | 0x4f52 | 0x5352).then_some(())?;
        Some((tiff, tiff.u32(4)? as usize))
    }

    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.data.get(at..at.checked_add(N)?)?.try_into().ok()
    }

    fn u16(&self, at: usize) -> Option<u16> {
        let bytes = self.bytes(at)?;
        Some(if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let bytes = self.bytes(at)?;
        Some(if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }

    fn entries(&self, ifd: usize) -> Vec<Entry> {
        let Some(count) = self.u16(ifd) else {
            return Vec::new();
        };
        (0..usize::from(count))
            .map_while(|i| {
                let at = ifd.checked_add(2 + i * 12)?;
                let (tag, kind) = (self.u16(at)?, self.u16(at + 2)?);
                let count = self.u32(at + 4)? as usize;
                let size = type_size(kind).checked_mul(count)?;
                let value_at = if size <= 4 {
                    at + 8
                } else {
                    self.u32(at + 8)? as usize
                };
                Some(Entry {
                    tag,
                    kind,
                    count,
                    at: value_at,
                })
            })
            .collect()
    }

    fn find(&self, ifd: usize, tag: u16) -> Option<Entry> {
        self.entries(ifd).into_iter().find(|entry| entry.tag == tag)
    }

    /// 16-bit values, also from undefined bytes (as Olympus stores some arrays).
    fn u16s(&self, entry: Entry) -> Option<Vec<u16>> {
        let count = match entry.kind {
            3 | 8 => entry.count,
            7 => entry.count / 2,
            _ => return None,
        };
        (0..count.min(MAX_VALUES))
            .map(|i| self.u16(entry.at + i * 2))
            .collect()
    }

    fn rationals(&self, entry: Entry) -> Option<Vec<f64>> {
        matches!(entry.kind, 5 | 10).then_some(())?;
        (0..entry.count.min(MAX_VALUES))
            .map(|i| {
                let (numerator, denominator) =
                    (self.u32(entry.at + i * 8)?, self.u32(entry.at + i * 8 + 4)?);
                let (numerator, denominator) = if entry.kind == 10 {
                    (f64::from(numerator as i32), f64::from(denominator as i32))
                } else {
                    (f64::from(numerator), f64::from(denominator))
                };
                Some(if denominator == 0.0 {
                    0.0
                } else {
                    numerator / denominator
                })
            })
            .collect()
    }

    fn text_tag(&self, ifd: usize, tag: u16) -> Option<String> {
        let entry = self.find(ifd, tag)?;
        let bytes = self
            .data
            .get(entry.at..entry.at.checked_add(entry.count)?)?;
        Some(
            String::from_utf8_lossy(bytes)
                .trim_end_matches('\0')
                .trim()
                .to_string(),
        )
    }

    fn orientation(&self, ifd: usize) -> u16 {
        self.find(ifd, TAG_ORIENTATION)
            .and_then(|entry| self.u16(entry.at))
            .unwrap_or(1)
    }

    /// A sub-IFD: pointed to (LONG or IFD type) or, in older Olympus files, stored in place.
    fn sub_ifd(&self, entry: Entry) -> Option<usize> {
        match entry.kind {
            4 | 13 => Some(self.u32(entry.at)? as usize),
            7 => Some(entry.at),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IFD entry for the test writer: tag, type, count and the value's bytes.
    type TestEntry = (u16, u16, u32, Vec<u8>);

    /// Writes TIFF structures for the tests; offsets count from `base` in `out`.
    struct Writer {
        little: bool,
        out: Vec<u8>,
    }

    impl Writer {
        fn new(little: bool, prefix: &[u8]) -> Self {
            Self {
                little,
                out: prefix.to_vec(),
            }
        }

        fn u16b(&self, value: u16) -> [u8; 2] {
            if self.little {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            }
        }

        fn u32b(&self, value: u32) -> [u8; 4] {
            if self.little {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            }
        }

        fn shorts(&self, values: &[u16]) -> Vec<u8> {
            values.iter().flat_map(|&v| self.u16b(v)).collect()
        }

        /// A TIFF header at the end whose first-IFD offset is patched later; returns where.
        fn header(&mut self) -> usize {
            let order: &[u8] = if self.little { b"II" } else { b"MM" };
            self.out.extend_from_slice(order);
            let magic = self.u16b(42);
            self.out.extend_from_slice(&magic);
            self.out.extend_from_slice(&[0; 4]);
            self.out.len() - 4
        }

        /// Appends an IFD and its values; returns its offset and where each value field is.
        fn ifd(&mut self, base: usize, entries: &[TestEntry]) -> (u32, Vec<usize>) {
            let start = self.out.len();
            let data_start = start + 2 + entries.len() * 12 + 4;
            let mut table = self.u16b(entries.len() as u16).to_vec();
            let mut data: Vec<u8> = Vec::new();
            let mut fields = Vec::new();
            for (tag, kind, count, payload) in entries {
                table.extend(self.u16b(*tag));
                table.extend(self.u16b(*kind));
                table.extend(self.u32b(*count));
                fields.push(start + table.len());
                if payload.len() <= 4 {
                    let mut inline = payload.clone();
                    inline.resize(4, 0);
                    table.extend(inline);
                } else {
                    table.extend(self.u32b((data_start + data.len() - base) as u32));
                    data.extend(payload);
                }
            }
            table.extend([0; 4]);
            self.out.extend(table);
            self.out.extend(data);
            ((start - base) as u32, fields)
        }

        fn patch(&mut self, at: usize, value: u32) {
            let bytes = self.u32b(value);
            self.out[at..at + 4].copy_from_slice(&bytes);
        }
    }

    /// A TIFF with Make, Orientation and an EXIF IFD holding `note` as the maker note.
    fn tiff_with_note(little: bool, make: &str, orientation: u16, note: &[u8]) -> Vec<u8> {
        let mut writer = Writer::new(little, &[]);
        let first_ifd = writer.header();
        let (exif, _) = writer.ifd(0, &[(TAG_MAKER_NOTE, 7, note.len() as u32, note.to_vec())]);
        let make_bytes = format!("{make}\0").into_bytes();
        let entries = [
            (TAG_MAKE, 2, make_bytes.len() as u32, make_bytes),
            (TAG_ORIENTATION, 3, 1, writer.shorts(&[orientation])),
            (TAG_EXIF_IFD, 4, 1, writer.u32b(exif).to_vec()),
        ];
        let (ifd0, _) = writer.ifd(0, &entries);
        writer.patch(first_ifd, ifd0);
        writer.out
    }

    /// An OM System maker note whose CameraSettings hold AFTargetInfo.
    fn om_system_note(target_info: &[u16]) -> Vec<u8> {
        let mut writer = Writer::new(true, b"OM SYSTEM\0\0\0II\x04\0");
        let (_, fields) = writer.ifd(0, &[(OLYMPUS_CAMERA_SETTINGS, 13, 1, vec![0; 4])]);
        let info = writer.shorts(target_info);
        let (settings, _) = writer.ifd(
            0,
            &[(OLYMPUS_AF_TARGET_INFO, 3, target_info.len() as u32, info)],
        );
        writer.patch(fields[0], settings);
        writer.out
    }

    fn areas_of(data: &[u8], width: u32, height: u32) -> Vec<FocusArea> {
        read_record(data).map_or_else(Vec::new, |record| record.areas(width, height))
    }

    fn assert_area(actual: FocusArea, expected: (f64, f64, f64, f64)) {
        let (x, y, width, height) = expected;
        for (a, e) in [
            (actual.x, x),
            (actual.y, y),
            (actual.width, width),
            (actual.height, height),
        ] {
            assert!((a - e).abs() < 1e-9, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn om_system_af_target_info_gives_the_focused_area() {
        let note = om_system_note(&[640, 480, 160, 120, 64, 48, 0, 0, 0, 0]);
        let orf = tiff_with_note(true, "OM Digital Solutions", 1, &note);
        let areas = areas_of(&orf, 5184, 3888);
        assert_eq!(areas.len(), 1);
        assert_area(areas[0], (0.25, 0.25, 0.1, 0.1));
    }

    #[test]
    fn manual_focus_gives_no_area() {
        let note = om_system_note(&[640, 480, 0, 0, 0, 0, 0, 0, 0, 0]);
        let orf = tiff_with_note(true, "OM Digital Solutions", 1, &note);
        assert!(areas_of(&orf, 5184, 3888).is_empty());
    }

    #[test]
    fn olympus_af_point_selected_gives_its_corners() {
        let mut writer = Writer::new(false, b"OLYMPUS\0MM\0\x03");
        let (_, fields) = writer.ifd(0, &[(OLYMPUS_CAMERA_SETTINGS, 13, 1, vec![0; 4])]);
        let rationals: Vec<u8> = [0, 300, 400, 500, 600]
            .iter()
            .flat_map(|&n: &i32| [writer.u32b(n as u32), writer.u32b(1000)].concat())
            .collect();
        let (settings, _) = writer.ifd(0, &[(OLYMPUS_AF_POINT_SELECTED, 10, 5, rationals)]);
        writer.patch(fields[0], settings);
        let orf = tiff_with_note(false, "OLYMPUS CORPORATION", 1, &writer.out);
        let areas = areas_of(&orf, 4608, 3456);
        assert_eq!(areas.len(), 1);
        assert_area(areas[0], (0.3, 0.4, 0.2, 0.2));
    }

    #[test]
    fn portrait_orientation_turns_the_area() {
        let note = om_system_note(&[640, 480, 0, 0, 64, 48, 0, 0, 0, 0]);
        // Orientation 6: the photo loads turned a quarter clockwise.
        let orf = tiff_with_note(true, "OM Digital Solutions", 6, &note);
        let areas = areas_of(&orf, 3888, 5184);
        assert_eq!(areas.len(), 1);
        assert_area(areas[0], (0.9, 0.0, 0.1, 0.1));
    }

    /// A RAF whose embedded JPEG carries a Fujifilm maker note with FocusPixel.
    fn raf(focus_pixel: [u16; 2], orientation: u16) -> Vec<u8> {
        let mut note = Writer::new(true, b"FUJIFILM\x0c\0\0\0");
        let pixel = note.shorts(&focus_pixel);
        note.ifd(0, &[(FUJIFILM_FOCUS_PIXEL, 3, 2, pixel)]);
        let exif = tiff_with_note(false, "FUJIFILM", orientation, &note.out);
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe1];
        jpeg.extend(((exif.len() + 8) as u16).to_be_bytes());
        jpeg.extend(b"Exif\0\0");
        jpeg.extend(exif);
        jpeg.extend([0xff, 0xda, 0, 2]);
        let mut raf = b"FUJIFILMCCD-RAW ".to_vec();
        raf.resize(100, 0);
        raf[84..88].copy_from_slice(&100u32.to_be_bytes());
        raf[88..92].copy_from_slice(&(jpeg.len() as u32).to_be_bytes());
        raf.extend(jpeg);
        raf
    }

    #[test]
    fn fujifilm_focus_pixel_is_a_point_of_the_full_image() {
        let areas = areas_of(&raf([1500, 1000], 1), 6000, 4000);
        assert_eq!(areas.len(), 1);
        assert_area(areas[0], (0.25, 0.25, 0.0, 0.0));
    }

    #[test]
    fn fujifilm_portrait_reads_the_sensor_frame() {
        // Orientation 8: the photo loads turned a quarter anticlockwise, 4000 × 6000.
        let areas = areas_of(&raf([1500, 1000], 8), 4000, 6000);
        assert_eq!(areas.len(), 1);
        assert_area(areas[0], (0.25, 0.75, 0.0, 0.0));
    }

    #[test]
    fn orientation_is_read_from_raf_and_tiff() {
        assert_eq!(read_orientation(&raf([1500, 1000], 6)), Some(6));
        let orf = tiff_with_note(true, "OM Digital Solutions", 8, &om_system_note(&[0; 10]));
        assert_eq!(read_orientation(&orf), Some(8));
        assert_eq!(read_orientation(b"not a photo"), None);
    }

    /// AFInfo2 with three points, the second in focus: centred coordinates, Y up.
    fn canon_af_info(writer: &Writer) -> Vec<u8> {
        writer.shorts(&[
            0,
            0,
            3,
            3,
            6000,
            4000,
            6000,
            4000, // size, mode, count, valid, image and AF sizes
            100,
            200,
            100, // widths
            100,
            200,
            100, // heights
            (-1000i16) as u16,
            600,
            1000, // x
            0,
            400,
            0,     // y (up)
            0b010, // in focus
        ])
    }

    #[test]
    fn canon_af_info2_gives_the_points_in_focus() {
        let mut writer = Writer::new(true, &[]);
        let first_ifd = writer.header();
        let info = canon_af_info(&writer);
        let count = info.len() as u32 / 2;
        // The maker note's IFD comes first, its offsets from the TIFF's start (as in a CR2).
        let note_start = writer.out.len();
        writer.ifd(0, &[(CANON_AF_INFO2, 3, count, info)]);
        let note_len = (writer.out.len() - note_start) as u32;
        let (exif, fields) = writer.ifd(0, &[(TAG_MAKER_NOTE, 7, note_len, vec![0; 8])]);
        writer.patch(fields[0], note_start as u32);
        let make = b"Canon\0".to_vec();
        let entries = [
            (TAG_MAKE, 2, 6, make),
            (TAG_EXIF_IFD, 4, 1, writer.u32b(exif).to_vec()),
        ];
        let (ifd0, _) = writer.ifd(0, &entries);
        writer.patch(first_ifd, ifd0);

        let areas = areas_of(&writer.out, 6000, 4000);
        assert_eq!(areas.len(), 1);
        // Centre (3600, 1600): 400 up from the middle.
        assert_area(
            areas[0],
            (3500.0 / 6000.0, 1500.0 / 4000.0, 200.0 / 6000.0, 0.05),
        );
    }

    fn bmff_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    }

    #[test]
    fn cr3_reads_cmt3() {
        let mut cmt1 = Writer::new(true, &[]);
        let first_ifd = cmt1.header();
        let model = b"Canon EOS R6\0".to_vec();
        let entries = [
            (TAG_MODEL, 2, model.len() as u32, model),
            (TAG_ORIENTATION, 3, 1, cmt1.shorts(&[1])),
        ];
        let (ifd0, _) = cmt1.ifd(0, &entries);
        cmt1.patch(first_ifd, ifd0);

        let mut cmt3 = Writer::new(true, &[]);
        let first_note_ifd = cmt3.header();
        let info = canon_af_info(&cmt3);
        let (note_ifd, _) = cmt3.ifd(0, &[(CANON_AF_INFO2, 3, info.len() as u32 / 2, info)]);
        cmt3.patch(first_note_ifd, note_ifd);

        let mut uuid = CANON_CR3_UUID.to_vec();
        uuid.extend(bmff_box(b"CMT1", &cmt1.out));
        uuid.extend(bmff_box(b"CMT3", &cmt3.out));
        let mut cr3 = bmff_box(b"ftyp", b"crx \0\0\0\x01");
        cr3.extend(bmff_box(b"moov", &bmff_box(b"uuid", &uuid)));

        let areas = areas_of(&cr3, 6000, 4000);
        assert_eq!(areas.len(), 1);
        assert_area(
            areas[0],
            (3500.0 / 6000.0, 1500.0 / 4000.0, 200.0 / 6000.0, 0.05),
        );
    }

    #[test]
    fn cut_off_files_never_panic() {
        let note = om_system_note(&[640, 480, 160, 120, 64, 48, 0, 0, 0, 0]);
        let files = [
            tiff_with_note(true, "OM Digital Solutions", 1, &note),
            raf([1500, 1000], 1),
        ];
        for file in files {
            for length in 0..file.len() {
                let _ = read_record(&file[..length]);
            }
        }
    }

    #[test]
    fn other_files_give_nothing() {
        assert!(read_record(b"").is_none());
        assert!(read_record(b"not an image at all").is_none());
        let plain = tiff_with_note(true, "NIKON CORPORATION", 1, b"Nikon\0\x02\0\0\0");
        assert!(read_record(&plain).is_none());
    }
}
