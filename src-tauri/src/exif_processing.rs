use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::formats::is_raw_file;
use crate::image_processing::ImageMetadata;
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use exif::{Exif, In, Value};
use little_exif::exif_tag::ExifTag;
use little_exif::filetype::FileExtension;
use little_exif::ifd::ExifTagGroup;
use little_exif::metadata::Metadata;
use little_exif::rational::{iR64, uR64};
use rawler::decoders::RawMetadata;

pub fn truncate_large_exif(value: &str) -> String {
    if value.len() <= 500 {
        return value.to_string();
    }

    let mut start_idx = 200;
    while !value.is_char_boundary(start_idx) {
        start_idx -= 1;
    }

    let mut end_idx = value.len() - 200;
    while !value.is_char_boundary(end_idx) {
        end_idx += 1;
    }

    if start_idx < end_idx {
        let start_str = &value[..start_idx];
        let end_str = &value[end_idx..];
        return format!("{}...{}", start_str, end_str);
    }

    value.to_string()
}

/// What reading a `.tirdata` sidecar found (`read_sidecar`).
pub(crate) enum SidecarRead {
    /// The photo has no sidecar.
    Missing,
    /// The sidecar, read whole.
    Whole(ImageMetadata),
    /// The sidecar without the fields named, which this build cannot read (a value of another
    /// type, e.g. written by a newer build); rewriting it would lose them.
    Partial(ImageMetadata, Vec<String>),
    /// A file this build cannot read as a sidecar at all (empty, cut off, not JSON).
    Unparseable,
}

/// Reads a `.tirdata` sidecar without writing it; an error only when the file exists but
/// cannot be read (no permission, a cloud file that is not available). Oversized EXIF values
/// are trimmed here, and the trim reaches the file with the photo's next change
/// (`sidecar_store::update`).
pub(crate) fn read_sidecar(sidecar_path: &Path) -> std::io::Result<SidecarRead> {
    let content = match fs::read_to_string(sidecar_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SidecarRead::Missing);
        }
        Err(error) => return Err(error),
    };
    Ok(match parse_sidecar(&content) {
        Some((meta, unreadable)) if unreadable.is_empty() => SidecarRead::Whole(tidy(meta)),
        Some((meta, unreadable)) => SidecarRead::Partial(tidy(meta), unreadable),
        None => SidecarRead::Unparseable,
    })
}

/// The sidecar in `content` and the names of the fields left out because they cannot be read
/// (missing fields take their defaults); `None` when `content` is not a JSON object.
fn parse_sidecar(content: &str) -> Option<(ImageMetadata, Vec<String>)> {
    if let Ok(meta) = serde_json::from_str::<ImageMetadata>(content) {
        return Some((meta, Vec::new()));
    }
    let serde_json::Value::Object(mut fields) = serde_json::from_str(content).ok()? else {
        return None;
    };
    let serde_json::Value::Object(defaults) =
        serde_json::to_value(ImageMetadata::default()).expect("default metadata serializes")
    else {
        unreachable!("metadata serializes as an object");
    };
    let mut unreadable = Vec::new();
    fields.retain(|key, value| {
        let mut probe = defaults.clone();
        probe.insert(key.clone(), value.clone());
        let readable = serde_json::from_value::<ImageMetadata>(probe.into()).is_ok();
        if !readable {
            unreadable.push(key.clone());
        }
        readable
    });
    for (key, value) in defaults {
        fields.entry(key).or_insert(value);
    }
    let meta = serde_json::from_value(fields.into()).ok()?;
    Some((meta, unreadable))
}

/// A sidecar's metadata, or defaults when it has none or cannot be read (logged), and whether
/// the photo is seen for the first time: it has no sidecar this build can read, so its XMP is
/// read in as on first sight (a file that cannot be read at all gets its edit back from the
/// XMP). Writes nothing.
pub(crate) fn load_sidecar_on_sight(sidecar_path: &Path) -> (ImageMetadata, bool) {
    match read_sidecar(sidecar_path) {
        Ok(SidecarRead::Whole(meta) | SidecarRead::Partial(meta, _)) => (meta, false),
        Ok(SidecarRead::Missing) => (ImageMetadata::default(), true),
        Ok(SidecarRead::Unparseable) => {
            log::warn!("Unreadable sidecar {}", sidecar_path.display());
            (ImageMetadata::default(), true)
        }
        Err(error) => {
            log::warn!("Could not read {}: {error}", sidecar_path.display());
            (ImageMetadata::default(), false)
        }
    }
}

/// A sidecar's metadata, or defaults when it has none or cannot be read (logged); writes
/// nothing. A change goes through `sidecar_store::update`, which never writes over a sidecar it
/// could not read whole without keeping a copy.
pub fn load_sidecar(sidecar_path: &Path) -> ImageMetadata {
    load_sidecar_on_sight(sidecar_path).0
}

/// Trims oversized cached EXIF and drops what a fresh read would not give.
fn tidy(mut meta: ImageMetadata) -> ImageMetadata {
    if let Some(ref mut exif_map) = meta.exif {
        for val in exif_map.values_mut() {
            if val.len() > 500 {
                *val = truncate_large_exif(val);
            }
        }
        drop_copied_35mm_focal_length(exif_map);
    }

    if meta
        .exif
        .as_ref()
        .is_some_and(|exif| !has_descriptive_exif(exif))
    {
        meta.exif = None;
    }

    meta
}

/// Up to Plan item 144 the lens's own focal length was cached as the 35 mm equivalent too, and
/// exports wrote it as such. The file's own tag reads "50 mm", so a value equal to
/// `FocalLength` ("50") is that copy, and the file has no 35 mm tag: drop it as a new read would.
fn drop_copied_35mm_focal_length(exif: &mut HashMap<String, String>) {
    if exif.get("FocalLengthIn35mmFilm").is_some()
        && exif.get("FocalLengthIn35mmFilm") == exif.get("FocalLength")
    {
        exif.remove("FocalLengthIn35mmFilm");
    }
}

fn to_ur64(val: &exif::Rational) -> uR64 {
    uR64 {
        nominator: val.num,
        denominator: val.denom,
    }
}

fn to_ir64(val: &exif::SRational) -> iR64 {
    iR64 {
        nominator: val.num,
        denominator: val.denom,
    }
}

fn clean_creation_datetime_str(s: &str) -> &str {
    s.trim().trim_matches('"').trim_matches('\'').trim()
}

fn fmt_date_str(s: String) -> String {
    if let Some(dt) = parse_creation_datetime(&s) {
        return dt.format("%Y-%m-%d %H:%M:%S").to_string();
    }
    clean_creation_datetime_str(&s).to_string()
}

fn normalize_creation_datetime(s: &str) -> Option<String> {
    let normalized = s.replace('T', " ");
    let (date, time) = normalized.split_once(' ')?;
    Some(format!("{} {}", date.replace(':', "-"), time))
}

pub(crate) fn parse_creation_datetime(s: &str) -> Option<NaiveDateTime> {
    let clean = clean_creation_datetime_str(s);
    if clean.is_empty() {
        return None;
    }

    let normalized = normalize_creation_datetime(clean);
    for candidate in std::iter::once(clean).chain(normalized.as_deref()) {
        for format in [
            "%Y:%m:%d %H:%M:%S",
            "%Y:%m:%d %H:%M:%S%.f",
            "%Y-%m-%d %H:%M:%S",
            "%Y-%m-%d %H:%M:%S%.f",
        ] {
            if let Ok(dt) = NaiveDateTime::parse_from_str(candidate, format) {
                return Some(dt);
            }
        }
    }

    None
}

fn parse_creation_field(field: &exif::Field) -> Option<NaiveDateTime> {
    parse_creation_datetime(&field.display_value().to_string())
}

fn parse_raw_creation_date(date_str: Option<&str>) -> Option<NaiveDateTime> {
    parse_creation_datetime(date_str?)
}

fn clean_ascii_value(value: &exif::Value) -> Option<String> {
    let exif::Value::Ascii(ref components) = *value else {
        return None;
    };

    let cleaned: Vec<String> = components
        .iter()
        .map(|c| {
            String::from_utf8_lossy(c)
                .trim_matches(char::from(0))
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect();

    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.join(" "))
    }
}

fn rational_to_f32_checked(r: &exif::Rational) -> Option<f32> {
    if r.denom == 0 {
        None
    } else {
        Some(r.num as f32 / r.denom as f32)
    }
}

fn rawler_rational_to_f32_checked(r: &rawler::formats::tiff::Rational) -> Option<f32> {
    if r.d == 0 {
        None
    } else {
        Some(r.n as f32 / r.d as f32)
    }
}

fn format_min_max(min: f32, max: f32, tolerance: f32) -> String {
    if (min - max).abs() < tolerance {
        format!("{min}")
    } else {
        format!("{min}-{max}")
    }
}

fn format_lens_specification(components: &[exif::Rational]) -> Option<String> {
    if components.len() < 4 {
        return None;
    }

    let focal_min = rational_to_f32_checked(&components[0]);
    let focal_max = rational_to_f32_checked(&components[1]);
    let (focal_min, focal_max) = match (focal_min, focal_max) {
        (Some(min), Some(max)) => (min, max),
        _ => return None,
    };

    let mut spec = format!("{} mm", format_min_max(focal_min, focal_max, 0.01));

    let aperture_min = rational_to_f32_checked(&components[2]);
    let aperture_max = rational_to_f32_checked(&components[3]);
    if let (Some(amin), Some(amax)) = (aperture_min, aperture_max) {
        spec.push_str(&format!(", f/{}", format_min_max(amin, amax, 0.01)));
    }

    Some(spec)
}

pub fn is_tiff(file_bytes: &[u8]) -> bool {
    file_bytes.starts_with(b"II*\0") || file_bytes.starts_with(b"MM\0*")
}

/// The capture time a TIFF-based file records (the Exif IFD's DateTimeOriginal,
/// else IFD0's DateTime), read by following its IFD offsets in place. A large
/// TIFF often keeps its IFDs after the image data, past every prefix
/// `read_exif` tries, so that copies the whole file (≈ 850 MB per scan TIFF,
/// owner 2026-11-19); this touches only the few pages the IFDs sit on.
/// Classic TIFF only (not BigTIFF). `read(at, len)` gives the file's bytes
/// `at..at + len` (`bytes_in`, or a `PagedFile`).
fn tiff_capture_date(read: impl Fn(usize, usize) -> Option<Vec<u8>>) -> Option<NaiveDateTime> {
    let header = read(0, 4)?;
    if !is_tiff(&header) {
        return None;
    }
    let is_little_endian = header.starts_with(b"II");
    let u16_at = |at: usize| {
        let raw: [u8; 2] = read(at, 2)?.try_into().ok()?;
        Some(if is_little_endian {
            u16::from_le_bytes(raw)
        } else {
            u16::from_be_bytes(raw)
        })
    };
    let u32_at = |at: usize| {
        let raw: [u8; 4] = read(at, 4)?.try_into().ok()?;
        Some(if is_little_endian {
            u32::from_le_bytes(raw)
        } else {
            u32::from_be_bytes(raw)
        })
    };
    // The type, count and value field of `tag` in the IFD at `ifd`.
    let entry = |ifd: usize, tag: u16| -> Option<(u16, usize, usize)> {
        let count = u16_at(ifd)? as usize;
        (0..count).find_map(|index| {
            let at = ifd + 2 + index * 12;
            (u16_at(at)? == tag).then_some(())?;
            Some((u16_at(at + 2)?, u32_at(at + 4)? as usize, at + 8))
        })
    };
    let ascii = |ifd: usize, tag: u16| -> Option<NaiveDateTime> {
        let (kind, count, field) = entry(ifd, tag)?;
        if kind != 2 {
            return None;
        }
        let start = if count <= 4 {
            field
        } else {
            u32_at(field)? as usize
        };
        let value = read(start, count)?;
        parse_creation_datetime(
            String::from_utf8_lossy(&value)
                .trim_end_matches('\0')
                .trim(),
        )
    };

    let ifd0 = u32_at(4)? as usize;
    let exif_ifd = entry(ifd0, 0x8769).and_then(|(_, _, field)| u32_at(field));
    exif_ifd
        .and_then(|ifd| ascii(ifd as usize, 0x9003))
        .or_else(|| ascii(ifd0, 0x0132))
}

/// `bytes` as a reader for `tiff_capture_date`.
fn bytes_in(bytes: &[u8]) -> impl Fn(usize, usize) -> Option<Vec<u8>> + '_ {
    |at, len| bytes.get(at..at.checked_add(len)?).map(<[u8]>::to_vec)
}

/// Size of the pieces a `PagedFile` reads.
const FILE_PAGE_BYTES: usize = 64 * 1024;

/// A file read in pages as they are asked for, so its offsets can be
/// followed without mapping it (`without_file_mapping`) or reading it whole.
struct PagedFile {
    file: RefCell<fs::File>,
    len: usize,
    pages: RefCell<HashMap<usize, Vec<u8>>>,
}

impl PagedFile {
    fn open(path: &Path) -> Option<Self> {
        let file = fs::File::open(path).ok()?;
        let len = file.metadata().ok()?.len() as usize;
        Some(Self {
            file: RefCell::new(file),
            len,
            pages: RefCell::new(HashMap::new()),
        })
    }

    /// The bytes `at..at + len`; `None` past the end or when reading fails.
    fn bytes_at(&self, at: usize, len: usize) -> Option<Vec<u8>> {
        let end = at.checked_add(len).filter(|&end| end <= self.len)?;
        let mut pages = self.pages.borrow_mut();
        let mut bytes = Vec::with_capacity(len);
        for page in at / FILE_PAGE_BYTES..end.div_ceil(FILE_PAGE_BYTES) {
            let page_start = page * FILE_PAGE_BYTES;
            let data = match pages.entry(page) {
                Entry::Occupied(cached) => cached.into_mut(),
                Entry::Vacant(missing) => missing.insert(self.read_page(page_start)?),
            };
            bytes.extend_from_slice(
                &data[at.max(page_start) - page_start
                    ..end.min(page_start + data.len()) - page_start],
            );
        }
        Some(bytes)
    }

    fn read_page(&self, page_start: usize) -> Option<Vec<u8>> {
        let mut data = vec![0; FILE_PAGE_BYTES.min(self.len - page_start)];
        let mut file = self.file.borrow_mut();
        file.seek(SeekFrom::Start(page_start as u64)).ok()?;
        file.read_exact(&mut data).ok()?;
        Some(data)
    }
}

/// File prefixes tried for a capture time without mapping the file, as `read_from_prefix` tries them.
const UNMAPPED_DATE_PREFIXES: [usize; 4] = [256 << 10, 1 << 20, 4 << 20, 16 << 20];

/// The capture time a photo records, read without mapping it: TIFF tags
/// straight from the file, then EXIF and (RAW) rawler's metadata from growing
/// prefixes. A file that keeps them past the last prefix gives `None`.
fn unmapped_capture_date(path: &Path) -> Option<NaiveDateTime> {
    let file = PagedFile::open(path)?;
    if let Some(date) = tiff_capture_date(|at, len| file.bytes_at(at, len)) {
        return Some(date);
    }
    for limit in UNMAPPED_DATE_PREFIXES {
        let is_whole = limit >= file.len;
        let prefix = file.bytes_at(0, limit.min(file.len))?;
        let date = if is_whole {
            exif_or_raw_capture_date(path, &prefix, read_raw_metadata)
        } else {
            crate::raw_processing::try_prefix(&prefix, |bytes| {
                exif_or_raw_capture_date(path, bytes, decode_raw_metadata)
            })
        };
        if date.is_some() || is_whole {
            return date;
        }
    }
    None
}

/// The capture time in a photo's EXIF, else (RAW) in `raw_metadata` of its bytes.
fn exif_or_raw_capture_date(
    path: &Path,
    bytes: &[u8],
    raw_metadata: impl Fn(&[u8]) -> Option<RawMetadata>,
) -> Option<NaiveDateTime> {
    if let Some(exif_obj) = read_exif(bytes) {
        for tag in [exif::Tag::DateTimeOriginal, exif::Tag::DateTime] {
            if let Some(field) = exif_obj.get_field(tag, exif::In::PRIMARY)
                && let Some(dt) = parse_creation_field(field)
            {
                return Some(dt);
            }
        }
    }
    let metadata = is_raw_file(path).then(|| raw_metadata(bytes)).flatten()?;
    parse_raw_creation_date(metadata.exif.date_time_original.as_deref())
        .or_else(|| parse_raw_creation_date(metadata.exif.create_date.as_deref()))
}

/// Smallest and largest TIFF prefix `read_exif` parses before the whole file.
const EXIF_PREFIX_MIN: usize = 64 * 1024;
const EXIF_PREFIX_MAX: usize = 16 * 1024 * 1024;

/// Reads the EXIF of an image. kamadak-exif copies the whole file for
/// TIFF-based RAWs (ARW, CR2, NEF, DNG, PEF, ...), which reads every RAW in
/// full from a network share. Their EXIF is near the start, and a prefix that
/// cuts it off fails to parse instead of returning partial fields, so growing
/// prefixes are tried first. The returned buffer may therefore be a prefix:
/// slice embedded data by its offsets from the file, not from `Exif::buf`.
pub fn read_exif(file_bytes: &[u8]) -> Option<Exif> {
    let exifreader = exif::Reader::new();
    if is_tiff(file_bytes) {
        let mut len = EXIF_PREFIX_MIN;
        while len < file_bytes.len() && len <= EXIF_PREFIX_MAX {
            if let Ok(exif) = exifreader.read_raw(file_bytes[..len].to_vec()) {
                return Some(exif);
            }
            len *= 4;
        }
    }
    exifreader
        .read_from_container(&mut Cursor::new(file_bytes))
        .ok()
}

/// The 35 mm equivalent focal length a photo records, for Photo Merge's panorama lens
/// estimate (upstream `read_focal_length_35mm`).
pub fn read_focal_length_35mm(file_bytes: &[u8]) -> Option<f32> {
    let exif = read_exif(file_bytes)?;
    let field = exif.get_field(exif::Tag::FocalLengthIn35mmFilm, exif::In::PRIMARY)?;
    let value = field.value.get_uint(0)? as f32;
    (value > 0.0).then_some(value)
}

pub fn read_exif_from_path(path: &Path) -> Option<Exif> {
    match crate::file_management::read_file_mapped(path) {
        Ok(mmap) => read_exif(&mmap),
        Err(_) => read_exif(&fs::read(path).ok()?),
    }
}

pub fn read_raw_metadata(file_bytes: &[u8]) -> Option<RawMetadata> {
    crate::raw_processing::read_from_prefix(file_bytes, |bytes, _| decode_raw_metadata(bytes))
}

fn decode_raw_metadata(bytes: &[u8]) -> Option<RawMetadata> {
    let raw_source = rawler::rawsource::RawSource::new_from_slice(bytes);
    let decoder = rawler::get_decoder(&raw_source).ok()?;
    decoder.raw_metadata(&raw_source, &Default::default()).ok()
}

fn read_raw_metadata_from_path(path: &Path) -> Option<RawMetadata> {
    match crate::file_management::read_file_mapped(path) {
        Ok(mmap) => read_raw_metadata(&mmap),
        Err(_) => read_raw_metadata(&fs::read(path).ok()?),
    }
}

const EXIF_WIDTH_KEYS: [&str; 3] = ["PixelXDimension", "ExifImageWidth", "ImageWidth"];
const EXIF_HEIGHT_KEYS: [&str; 3] = ["PixelYDimension", "ExifImageHeight", "ImageLength"];

/// Whether an EXIF map carries anything beyond image dimensions. A map with
/// only dimensions is not a usable metadata cache: it is what a RAW file whose
/// descriptive fields could not be read produces.
pub fn has_descriptive_exif(exif: &HashMap<String, String>) -> bool {
    exif.keys().any(|key| {
        !EXIF_WIDTH_KEYS.contains(&key.as_str()) && !EXIF_HEIGHT_KEYS.contains(&key.as_str())
    })
}

/// The positive pixel width and height `exif` records, if it records both.
pub fn pixel_dimensions(exif: &HashMap<String, String>) -> Option<(u32, u32)> {
    let dimension = |keys: &[&str]| {
        keys.iter().find_map(|key| {
            exif.get(*key)?
                .parse::<u32>()
                .ok()
                .filter(|dimension| *dimension > 0)
        })
    };
    Some((dimension(&EXIF_WIDTH_KEYS)?, dimension(&EXIF_HEIGHT_KEYS)?))
}

/// Whether `exif` records a positive pixel width and height.
pub fn has_pixel_dimensions(exif: &HashMap<String, String>) -> bool {
    pixel_dimensions(exif).is_some()
}

fn add_raw_dimensions(exif: &mut HashMap<String, String>, file_bytes: &[u8]) {
    if has_pixel_dimensions(exif) {
        return;
    }

    let raw_source = rawler::rawsource::RawSource::new_from_slice(file_bytes);
    let Ok(decoder) = rawler::get_decoder(&raw_source) else {
        return;
    };
    let Ok(raw_image) = decoder.raw_image(&raw_source, &Default::default(), true) else {
        return;
    };
    if raw_image.width == 0 || raw_image.height == 0 {
        return;
    }

    exif.entry("PixelXDimension".to_string())
        .or_insert_with(|| raw_image.width.to_string());
    exif.entry("PixelYDimension".to_string())
        .or_insert_with(|| raw_image.height.to_string());
}

pub fn read_exposure_time_secs(path: &str, file_bytes: &[u8]) -> Option<f32> {
    if let Some(map) = read_sidecar_exif(Path::new(path))
        && let Some(val_str) = map.get("ExposureTime").or(map.get("ShutterSpeedValue"))
    {
        let cleaned = val_str.replace(" s", "");
        if cleaned.contains('/') {
            let parts: Vec<&str> = cleaned.split('/').collect();
            if parts.len() == 2
                && let (Ok(num), Ok(den)) = (parts[0].parse::<f32>(), parts[1].parse::<f32>())
                && den != 0.0
            {
                return Some(num / den);
            }
        } else if let Ok(val) = cleaned.parse::<f32>() {
            return Some(val);
        }
    }

    if is_raw_file(path)
        && let Some(meta) = read_raw_metadata(file_bytes)
    {
        if let Some(r) = meta.exif.exposure_time {
            return if r.d == 0 {
                None
            } else {
                Some(r.n as f32 / r.d as f32)
            };
        } else if let Some(r) = meta.exif.shutter_speed_value {
            return if r.d == 0 {
                None
            } else {
                Some(r.n as f32 / r.d as f32)
            };
        }
    }

    if let Some(exif) = read_exif(file_bytes) {
        if let Some(exposure) = exif.get_field(exif::Tag::ExposureTime, In::PRIMARY) {
            if let Value::Rational(ref r) = exposure.value {
                if r.is_empty() {
                    return None;
                }

                let val = r.first()?;

                return if val.denom == 0 {
                    None
                } else {
                    Some(val.num as f32 / val.denom as f32)
                };
            }
        } else if let Some(shutter_speed) =
            exif.get_field(exif::Tag::ShutterSpeedValue, In::PRIMARY)
            && let Value::Rational(ref r) = shutter_speed.value
        {
            if r.is_empty() {
                return None;
            }

            let val = r.first()?;

            return if val.denom == 0 {
                None
            } else {
                Some(val.num as f32 / val.denom as f32)
            };
        }
    }
    None
}

pub fn read_iso(path: &str, file_bytes: &[u8]) -> Option<u32> {
    if let Some(map) = read_sidecar_exif(Path::new(path))
        && let Some(val_str) = map
            .get("ISOSpeed")
            .or(map.get("PhotographicSensitivity"))
            .or(map.get("ISOSpeedRatings"))
        && let Ok(val) = val_str.parse::<u32>()
    {
        return Some(val);
    }

    if is_raw_file(path)
        && let Some(meta) = read_raw_metadata(file_bytes)
    {
        if let Some(r) = meta.exif.iso_speed {
            return Some(r);
        } else if let Some(r) = meta.exif.iso_speed_ratings {
            return Some(r as u32);
        }
    }

    if let Some(exif) = read_exif(file_bytes) {
        if let Some(r) = exif.get_field(exif::Tag::ISOSpeed, In::PRIMARY) {
            return r.value.get_uint(0);
        } else if let Some(r) = exif.get_field(exif::Tag::PhotographicSensitivity, In::PRIMARY) {
            return r.value.get_uint(0);
        }
    }
    None
}

pub fn extract_metadata(file_bytes: &[u8]) -> Option<HashMap<String, String>> {
    let mut map = extract_metadata_fields(file_bytes).unwrap_or_default();
    add_raw_dimensions(&mut map, file_bytes);
    (!map.is_empty()).then_some(map)
}

fn extract_metadata_fields(file_bytes: &[u8]) -> Option<HashMap<String, String>> {
    let mut map = HashMap::new();

    if let Some(exif_obj) = read_exif(file_bytes) {
        for field in exif_obj.fields() {
            match field.tag {
                exif::Tag::ExposureTime => {
                    if let exif::Value::Rational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let r = &v[0];
                        if r.num == 1 && r.denom > 1 {
                            map.insert("ExposureTime".to_string(), format!("1/{} s", r.denom));
                        } else {
                            let val = r.num as f32 / r.denom as f32;
                            if val < 1.0 && val > 0.0 {
                                map.insert(
                                    "ExposureTime".to_string(),
                                    format!("1/{} s", (1.0 / val).round()),
                                );
                            } else {
                                map.insert("ExposureTime".to_string(), format!("{} s", val));
                            }
                        }
                    }
                }
                exif::Tag::ShutterSpeedValue => {
                    if let exif::Value::SRational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let val = v[0].num as f32 / v[0].denom as f32;
                        map.insert("ShutterSpeedValue".to_string(), val.to_string());
                    }
                }
                exif::Tag::FNumber => {
                    if let exif::Value::Rational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let val = v[0].num as f32 / v[0].denom as f32;
                        map.insert("FNumber".to_string(), format!("f/{}", val));
                    }
                }
                exif::Tag::ApertureValue => {
                    if let exif::Value::Rational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let val = v[0].num as f32 / v[0].denom as f32;
                        map.insert("ApertureValue".to_string(), format!("f/{}", val));
                    }
                }
                exif::Tag::FocalLength => {
                    if let exif::Value::Rational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let val = v[0].num as f32 / v[0].denom as f32;
                        map.insert("FocalLength".to_string(), val.to_string());
                    }
                }
                exif::Tag::PhotographicSensitivity | exif::Tag::ISOSpeed => {
                    map.insert(
                        "PhotographicSensitivity".to_string(),
                        field.display_value().to_string(),
                    );
                    map.insert("ISOSpeed".to_string(), field.display_value().to_string());
                }
                exif::Tag::DateTimeOriginal => {
                    map.insert(
                        "DateTimeOriginal".to_string(),
                        fmt_date_str(field.display_value().to_string()),
                    );
                }
                exif::Tag::DateTime => {
                    map.insert(
                        "ModifyDate".to_string(),
                        fmt_date_str(field.display_value().to_string()),
                    );
                }
                exif::Tag::DateTimeDigitized => {
                    map.insert(
                        "CreateDate".to_string(),
                        fmt_date_str(field.display_value().to_string()),
                    );
                }
                exif::Tag::LensSpecification => {
                    if let exif::Value::Rational(ref v) = field.value
                        && v.len() >= 4
                        && let (Some(focal_min), Some(focal_max)) = (
                            rational_to_f32_checked(&v[0]),
                            rational_to_f32_checked(&v[1]),
                        )
                    {
                        let mut spec = format!("{} mm", format_min_max(focal_min, focal_max, 0.01));

                        let aperture = match (
                            rational_to_f32_checked(&v[2]),
                            rational_to_f32_checked(&v[3]),
                        ) {
                            (Some(amin), Some(amax)) => Some((amin, amax)),
                            _ => read_raw_metadata(file_bytes).and_then(|meta| {
                                let lens_desc = meta.lens?;
                                let amin =
                                    rawler_rational_to_f32_checked(&lens_desc.aperture_range[0])?;
                                let amax =
                                    rawler_rational_to_f32_checked(&lens_desc.aperture_range[1])?;
                                Some((amin, amax))
                            }),
                        };

                        if let Some((amin, amax)) = aperture
                            && (amin > 0.0 || amax > 0.0)
                        {
                            spec.push_str(&format!(", f/{}", format_min_max(amin, amax, 0.01)));
                        }

                        map.insert("LensSpecification".to_string(), spec);
                    }
                }
                _ => match &field.value {
                    exif::Value::Ascii(_) => {
                        if let Some(val) = clean_ascii_value(&field.value) {
                            map.insert(field.tag.to_string(), val);
                        }
                    }
                    _ => {
                        let val = field.display_value().with_unit(&exif_obj).to_string();
                        if !val.trim().is_empty() {
                            map.insert(field.tag.to_string(), val);
                        }
                    }
                },
            }
        }
    }

    if !map.is_empty() {
        return Some(map);
    }

    let metadata = read_raw_metadata(file_bytes)?;

    let exif = metadata.exif;

    let fmt_rat = |r: &rawler::formats::tiff::Rational| -> f32 {
        if r.d == 0 {
            0.0
        } else {
            r.n as f32 / r.d as f32
        }
    };

    let fmt_srat = |r: &rawler::formats::tiff::SRational| -> f32 {
        if r.d == 0 {
            0.0
        } else {
            r.n as f32 / r.d as f32
        }
    };

    let mut insert_if_present = |key: &str, val: String| {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            map.insert(key.to_string(), truncate_large_exif(trimmed));
        }
    };

    insert_if_present("Make", metadata.make);
    insert_if_present("Model", metadata.model);

    if let Some(v) = exif.artist {
        insert_if_present("Artist", v);
    }
    if let Some(v) = exif.copyright {
        insert_if_present("Copyright", v);
    }
    if let Some(v) = exif.owner_name {
        insert_if_present("OwnerName", v);
    }
    if let Some(v) = exif.serial_number {
        insert_if_present("SerialNumber", v);
    }
    if let Some(v) = exif.image_number {
        insert_if_present("ImageNumber", v.to_string());
    }
    if let Some(v) = exif.user_comment {
        insert_if_present("UserComment", v);
    }

    if let Some(v) = exif.date_time_original {
        insert_if_present("DateTimeOriginal", fmt_date_str(v));
    }
    if let Some(v) = exif.create_date {
        insert_if_present("CreateDate", fmt_date_str(v));
    }
    if let Some(v) = exif.modify_date {
        insert_if_present("ModifyDate", fmt_date_str(v));
    }

    if let Some(v) = exif.offset_time {
        insert_if_present("OffsetTime", v);
    }
    if let Some(v) = exif.offset_time_original {
        insert_if_present("OffsetTimeOriginal", v);
    }
    if let Some(v) = exif.offset_time_digitized {
        insert_if_present("OffsetTimeDigitized", v);
    }
    if let Some(v) = exif.sub_sec_time {
        insert_if_present("SubSecTime", v);
    }
    if let Some(v) = exif.sub_sec_time_original {
        insert_if_present("SubSecTimeOriginal", v);
    }
    if let Some(v) = exif.sub_sec_time_digitized {
        insert_if_present("SubSecTimeDigitized", v);
    }

    if let Some(v) = exif.lens_model {
        insert_if_present("LensModel", v);
    } else if let Some(lens_desc) = &metadata.lens {
        insert_if_present("LensModel", lens_desc.lens_model.clone());
    }

    if let Some(v) = exif.lens_make {
        insert_if_present("LensMake", v);
    } else if let Some(lens_desc) = &metadata.lens {
        insert_if_present("LensMake", lens_desc.lens_make.clone());
    }

    if let Some(v) = exif.lens_serial_number {
        insert_if_present("LensSerialNumber", v);
    }

    if let Some(lens_desc) = &metadata.lens {
        let focal_min = fmt_rat(&lens_desc.focal_range[0]);
        let focal_max = fmt_rat(&lens_desc.focal_range[1]);
        let mut spec = format!("{} mm", format_min_max(focal_min, focal_max, 0.01));

        let aperture_min = fmt_rat(&lens_desc.aperture_range[0]);
        let aperture_max = fmt_rat(&lens_desc.aperture_range[1]);
        if aperture_min > 0.0 || aperture_max > 0.0 {
            spec.push_str(&format!(
                ", f/{}",
                format_min_max(aperture_min, aperture_max, 0.01)
            ));
        }

        insert_if_present("LensSpecification", spec);
    }

    if let Some(v) = exif.orientation {
        insert_if_present("Orientation", v.to_string());
    }

    if let Some(r) = exif.fnumber {
        let val = fmt_rat(&r);
        insert_if_present("FNumber", format!("f/{}", val));
    }

    if let Some(r) = exif.aperture_value {
        let val = fmt_rat(&r);
        insert_if_present("ApertureValue", format!("f/{}", val));
    }

    if let Some(r) = exif.max_aperture_value {
        insert_if_present("MaxApertureValue", fmt_rat(&r).to_string());
    }

    if let Some(r) = exif.exposure_time {
        if r.n == 1 && r.d > 1 {
            insert_if_present("ExposureTime", format!("1/{} s", r.d));
        } else {
            let val = fmt_rat(&r);
            if val < 1.0 && val > 0.0 {
                insert_if_present("ExposureTime", format!("1/{} s", (1.0 / val).round()));
            } else {
                insert_if_present("ExposureTime", format!("{} s", val));
            }
        }
    }

    if let Some(r) = exif.shutter_speed_value {
        insert_if_present("ShutterSpeedValue", fmt_srat(&r).to_string());
    }

    if let Some(v) = exif.iso_speed {
        insert_if_present("PhotographicSensitivity", v.to_string());
        insert_if_present("ISOSpeed", v.to_string());
    } else if let Some(v) = exif.iso_speed_ratings {
        insert_if_present("PhotographicSensitivity", v.to_string());
        insert_if_present("ISOSpeedRatings", v.to_string());
    }

    if let Some(v) = exif.recommended_exposure_index {
        insert_if_present("RecommendedExposureIndex", v.to_string());
    }
    if let Some(v) = exif.sensitivity_type {
        insert_if_present("SensitivityType", v.to_string());
    }

    if let Some(r) = exif.focal_length {
        let val = fmt_rat(&r);
        insert_if_present("FocalLength", val.to_string());
    }

    if let Some(r) = exif.exposure_bias {
        insert_if_present("ExposureBiasValue", fmt_srat(&r).to_string());
    }

    if let Some(v) = exif.metering_mode {
        insert_if_present("MeteringMode", v.to_string());
    }
    if let Some(v) = exif.light_source {
        insert_if_present("LightSource", v.to_string());
    }
    if let Some(v) = exif.flash {
        insert_if_present("Flash", v.to_string());
    }
    if let Some(v) = exif.white_balance {
        insert_if_present("WhiteBalance", v.to_string());
    }
    if let Some(v) = exif.exposure_program {
        insert_if_present("ExposureProgram", v.to_string());
    }
    if let Some(v) = exif.exposure_mode {
        insert_if_present("ExposureMode", v.to_string());
    }
    if let Some(v) = exif.scene_capture_type {
        insert_if_present("SceneCaptureType", v.to_string());
    }
    if let Some(v) = exif.color_space {
        insert_if_present("ColorSpace", v.to_string());
    }
    if let Some(r) = exif.flash_energy {
        insert_if_present("FlashEnergy", fmt_rat(&r).to_string());
    }
    if let Some(r) = exif.brightness_value {
        insert_if_present("BrightnessValue", fmt_srat(&r).to_string());
    }

    if let Some(r) = exif.subject_distance {
        insert_if_present("SubjectDistance", fmt_rat(&r).to_string());
    }
    if let Some(v) = exif.subject_distance_range {
        insert_if_present("SubjectDistanceRange", v.to_string());
    }

    if let Some(gps) = exif.gps {
        let fmt_gps_coord = |coords: &[rawler::formats::tiff::Rational; 3]| -> String {
            format!(
                "{} deg {} min {} sec",
                fmt_rat(&coords[0]),
                fmt_rat(&coords[1]),
                fmt_rat(&coords[2])
            )
        };

        if let Some(lat) = gps.gps_latitude {
            insert_if_present("GPSLatitude", fmt_gps_coord(&lat));
        }
        if let Some(lat_ref) = gps.gps_latitude_ref {
            insert_if_present("GPSLatitudeRef", lat_ref);
        }
        if let Some(lon) = gps.gps_longitude {
            insert_if_present("GPSLongitude", fmt_gps_coord(&lon));
        }
        if let Some(lon_ref) = gps.gps_longitude_ref {
            insert_if_present("GPSLongitudeRef", lon_ref);
        }
        if let Some(alt) = gps.gps_altitude {
            insert_if_present("GPSAltitude", fmt_rat(&alt).to_string());
        }
        if let Some(alt_ref) = gps.gps_altitude_ref {
            insert_if_present("GPSAltitudeRef", alt_ref.to_string());
        }
        if let Some(v) = gps.gps_img_direction {
            insert_if_present("GPSImgDirection", fmt_rat(&v).to_string());
        }
        if let Some(v) = gps.gps_img_direction_ref {
            insert_if_present("GPSImgDirectionRef", v);
        }
        if let Some(v) = gps.gps_speed {
            insert_if_present("GPSSpeed", fmt_rat(&v).to_string());
        }
        if let Some(v) = gps.gps_speed_ref {
            insert_if_present("GPSSpeedRef", v);
        }
        if let Some(v) = gps.gps_status {
            insert_if_present("GPSStatus", v);
        }
        if let Some(v) = gps.gps_measure_mode {
            insert_if_present("GPSMeasureMode", v);
        }
        if let Some(v) = gps.gps_dop {
            insert_if_present("GPSDOP", fmt_rat(&v).to_string());
        }
        if let Some(v) = gps.gps_map_datum {
            insert_if_present("GPSMapDatum", v);
        }
    }

    Some(map)
}

/// When the photo was taken, as the camera's clock showed it: EXIF capture
/// times carry no time zone, so they are used as they are and never
/// converted. A file without one uses its creation (else modification) time
/// in the computer's time zone, else the current time.
pub fn get_creation_date_from_path(path: &Path) -> NaiveDateTime {
    try_get_exif_creation_date(path)
        .or_else(|| {
            let metadata = fs::metadata(path).ok()?;
            let time = metadata.created().or_else(|_| metadata.modified()).ok()?;
            Some(DateTime::<Local>::from(time).naive_local())
        })
        .unwrap_or_else(|| Local::now().naive_local())
}

/// A file's modification time in the computer's time zone.
pub fn file_date(path: &Path) -> Option<NaiveDateTime> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(DateTime::<Local>::from(modified).naive_local())
}

/// The moment a capture time names, read in the computer's time zone (for
/// file timestamps). A time skipped by a daylight-saving change counts as
/// the hour after it.
pub fn local_instant(date: NaiveDateTime) -> DateTime<Local> {
    Local
        .from_local_datetime(&date)
        .earliest()
        .or_else(|| {
            Local
                .from_local_datetime(&(date + chrono::TimeDelta::hours(1)))
                .earliest()
        })
        .unwrap_or_else(|| Local.from_utc_datetime(&date))
}

/// The capture time recorded in the photo's EXIF, as the camera's clock
/// showed it (see `get_creation_date_from_path`).
pub fn try_get_exif_creation_date(path: &Path) -> Option<NaiveDateTime> {
    if let Some(map) = read_sidecar_exif(path)
        && let Some(dt_str) = map.get("DateTimeOriginal").or(map.get("CreateDate"))
        && let Some(dt) = parse_creation_datetime(dt_str)
    {
        return Some(dt);
    }

    if crate::file_management::is_file_mapping_off() {
        return unmapped_capture_date(path);
    }
    match crate::file_management::read_file_mapped(path) {
        Ok(mmap) => tiff_capture_date(bytes_in(&mmap))
            .or_else(|| exif_or_raw_capture_date(path, &mmap, read_raw_metadata)),
        Err(_) => exif_or_raw_capture_date(path, &fs::read(path).ok()?, read_raw_metadata),
    }
}

#[cfg(target_os = "android")]
pub fn get_creation_date_from_bytes(path_hint: &str, file_bytes: &[u8]) -> NaiveDateTime {
    if let Some(exif_obj) = read_exif(file_bytes) {
        for tag in [exif::Tag::DateTimeOriginal, exif::Tag::DateTime] {
            if let Some(field) = exif_obj.get_field(tag, exif::In::PRIMARY)
                && let Some(dt) = parse_creation_field(field)
            {
                return dt;
            }
        }
    }

    if is_raw_file(path_hint)
        && let Some(metadata) = read_raw_metadata(file_bytes)
    {
        if let Some(dt) = parse_raw_creation_date(metadata.exif.date_time_original.as_deref()) {
            return dt;
        }
        if let Some(dt) = parse_raw_creation_date(metadata.exif.create_date.as_deref()) {
            return dt;
        }
    }

    Local::now().naive_local()
}

/// A date and time tag an export keeps.
struct ExportTimeTag {
    /// Keys of the cached EXIF holding it: RAW EXIF is cached under ExifTool's
    /// CreateDate/ModifyDate names, other files' EXIF under the EXIF tag names.
    cache_keys: &'static [&'static str],
    file_tag: exif::Tag,
    write: fn(String) -> ExifTag,
}

/// The date and time tags every export keeps: the capture, digitized and modified times with
/// their time-zone offsets and fractions of a second.
const EXPORT_TIME_TAGS: [ExportTimeTag; 9] = [
    ExportTimeTag {
        cache_keys: &["DateTimeOriginal"],
        file_tag: exif::Tag::DateTimeOriginal,
        write: ExifTag::DateTimeOriginal,
    },
    ExportTimeTag {
        cache_keys: &["CreateDate", "DateTimeDigitized"],
        file_tag: exif::Tag::DateTimeDigitized,
        write: ExifTag::CreateDate,
    },
    ExportTimeTag {
        cache_keys: &["ModifyDate", "DateTime"],
        file_tag: exif::Tag::DateTime,
        write: ExifTag::ModifyDate,
    },
    ExportTimeTag {
        cache_keys: &["OffsetTime"],
        file_tag: exif::Tag::OffsetTime,
        write: ExifTag::OffsetTime,
    },
    ExportTimeTag {
        cache_keys: &["OffsetTimeOriginal"],
        file_tag: exif::Tag::OffsetTimeOriginal,
        write: ExifTag::OffsetTimeOriginal,
    },
    ExportTimeTag {
        cache_keys: &["OffsetTimeDigitized"],
        file_tag: exif::Tag::OffsetTimeDigitized,
        write: ExifTag::OffsetTimeDigitized,
    },
    ExportTimeTag {
        cache_keys: &["SubSecTime"],
        file_tag: exif::Tag::SubSecTime,
        write: ExifTag::SubSecTime,
    },
    ExportTimeTag {
        cache_keys: &["SubSecTimeOriginal"],
        file_tag: exif::Tag::SubSecTimeOriginal,
        write: ExifTag::SubSecTimeOriginal,
    },
    ExportTimeTag {
        cache_keys: &["SubSecTimeDigitized"],
        file_tag: exif::Tag::SubSecTimeDigitized,
        write: ExifTag::SubSecTimeDigitized,
    },
];

/// Sets each of [`EXPORT_TIME_TAGS`] that `value_of` finds. Dates are written in EXIF's own
/// `YYYY:MM:DD HH:MM:SS` form, whatever form they were cached in.
fn set_export_time_tags(
    metadata: &mut Metadata,
    value_of: impl Fn(&ExportTimeTag) -> Option<String>,
) {
    for tag in &EXPORT_TIME_TAGS {
        let Some(value) = value_of(tag) else {
            continue;
        };
        let value = clean_creation_datetime_str(&value);
        if value.is_empty() {
            continue;
        }
        let value = parse_creation_datetime(value)
            .map(|date| date.format("%Y:%m:%d %H:%M:%S").to_string())
            .unwrap_or_else(|| value.to_string());
        metadata.set_tag((tag.write)(value));
    }
}

/// The EXIF UserComment bytes for a cached comment. Non-text EXIF values are cached as hex
/// (`0x…`), so such a comment is the source's own bytes, character code header included; any
/// other text gets the 8-byte header the tag requires: ASCII, or UTF-16 in the little-endian
/// byte order of the EXIF block written here (`Metadata::new`). `None` for an empty comment.
fn user_comment_bytes(cached: &str) -> Option<Vec<u8>> {
    let text = cached.replace('"', "");
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(hex) = text.strip_prefix("0x")
        && hex.len() % 2 == 0
        && let Some(bytes) = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
            .collect::<Option<Vec<u8>>>()
    {
        return Some(bytes);
    }
    let mut bytes;
    if text.is_ascii() {
        bytes = b"ASCII\0\0\0".to_vec();
        bytes.extend_from_slice(text.as_bytes());
    } else {
        bytes = b"UNICODE\0".to_vec();
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    }
    Some(bytes)
}

/// Writes a photo's ISO the way EXIF 2.3 holds values past 65535 (upstream `0064226e`): the
/// 16-bit `PhotographicSensitivity` capped at 65535, then the full value as `ISOSpeed` and
/// `RecommendedExposureIndex`; the sensitivity type and a recommended index are kept when known.
fn set_iso(
    metadata: &mut Metadata,
    iso: u32,
    sensitivity_type: Option<u16>,
    recommended_exposure_index: Option<u32>,
) {
    let beyond_16_bits = iso > u32::from(u16::MAX);
    metadata.set_tag(ExifTag::ISO(vec![iso.min(u32::from(u16::MAX)) as u16]));
    if let Some(sensitivity_type) = sensitivity_type {
        metadata.set_tag(ExifTag::SensitivityType(vec![sensitivity_type]));
    }
    if beyond_16_bits || recommended_exposure_index.is_some() {
        metadata.set_tag(ExifTag::RecommendedExposureIndex(vec![
            recommended_exposure_index.unwrap_or(iso),
        ]));
    }
    if beyond_16_bits {
        metadata.set_tag(ExifTag::ISOSpeed(vec![iso]));
    }
}

/// The most source EXIF an export inherits, so a JPEG's EXIF segment (64 KB) still holds it
/// with the tags the export adds (upstream `8b43c52f`).
const MAX_INHERITED_EXIF_BYTES: usize = 48 * 1024;

/// The part of a source's EXIF an export inherits: the main image's writable tags (IFD0,
/// Exif, GPS, Interop), never what describes the source file (`is_structural_tag`: strips,
/// ICC, Photoshop and layer data of a TIFF, maker notes), in tag order until
/// `MAX_INHERITED_EXIF_BYTES` are taken. `None` when no tag is left.
fn inheritable_exif(source: &Metadata) -> Option<Metadata> {
    let mut metadata = Metadata::new();
    let mut copied_any = false;
    let mut remaining_bytes = MAX_INHERITED_EXIF_BYTES;
    let tags = source
        .get_ifds()
        .iter()
        .filter(|ifd| ifd.get_generic_ifd_nr() == 0)
        .flat_map(|ifd| ifd.get_tags());
    for tag in tags {
        let tag_bytes = tag.value_as_u8_vec(&source.get_endian()).len();
        if !tag.is_writable()
            || crate::tiff_metadata::is_structural_tag(tag.as_u16())
            || tag_bytes > remaining_bytes
        {
            continue;
        }
        remaining_bytes -= tag_bytes;
        metadata.set_tag(tag.clone());
        copied_any = true;
    }
    copied_any.then_some(metadata)
}

/// The EXIF an exported or converted image carries: with `inherit_all_exif` the source's
/// EXIF as `inheritable_exif` keeps it (for a TIFF output only from a non-RAW source, so no
/// RAW- or DNG-only tags reach it), otherwise the supported fields from the sidecar, the RAW
/// decoder or the file.
/// GPS is left out with `strip_gps`. `None` when the source file is gone.
pub fn collect_export_metadata(
    original_path_str: &str,
    strip_gps: bool,
    inherit_all_exif: bool,
    is_tiff_output: bool,
) -> Option<Metadata> {
    let original_path = Path::new(original_path_str);
    if !original_path.exists() {
        return None;
    }

    let copy_all = inherit_all_exif && !(is_tiff_output && is_raw_file(original_path_str));
    let (mut metadata, mut source_read_success) = if copy_all {
        match Metadata::new_from_path(original_path) {
            Ok(source) => match inheritable_exif(&source) {
                Some(metadata) => (metadata, true),
                None => (Metadata::new(), false),
            },
            Err(error) => {
                log::warn!(
                    "Could not inherit complete EXIF from '{}': {}. Falling back to supported metadata fields.",
                    original_path.display(),
                    error
                );
                (Metadata::new(), false)
            }
        }
    } else {
        (Metadata::new(), false)
    };

    if !source_read_success && let Some(map) = read_sidecar_exif(original_path) {
        source_read_success = true;

        let clean_s = |s: &String| s.replace('"', "").trim().to_string();

        let parse_ur64 = |s: &str| -> Option<uR64> {
            let cleaned_string = s
                .replace("f/", "")
                .replace(" s", "")
                .replace(" mm", "")
                .replace("\"", "");

            let val = cleaned_string.trim();

            if val.contains('/') {
                let parts: Vec<&str> = val.split('/').collect();
                if parts.len() == 2
                    && let (Ok(n), Ok(d)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>())
                {
                    return Some(uR64 {
                        nominator: n,
                        denominator: d,
                    });
                }
            } else if let Ok(f) = val.parse::<f32>() {
                return Some(uR64 {
                    nominator: (f * 1000.0) as u32,
                    denominator: 1000,
                });
            }
            None
        };
        if let Some(val) = map.get("Make") {
            metadata.set_tag(ExifTag::Make(clean_s(val)));
        }
        if let Some(val) = map.get("Model") {
            metadata.set_tag(ExifTag::Model(clean_s(val)));
        }
        if let Some(val) = map.get("LensMake") {
            metadata.set_tag(ExifTag::LensMake(clean_s(val)));
        }
        if let Some(val) = map.get("LensModel") {
            metadata.set_tag(ExifTag::LensModel(clean_s(val)));
        }
        if let Some(val) = map.get("Artist") {
            metadata.set_tag(ExifTag::Artist(clean_s(val)));
        }
        if let Some(val) = map.get("Copyright") {
            metadata.set_tag(ExifTag::Copyright(clean_s(val)));
        }
        if let Some(bytes) = map
            .get("UserComment")
            .and_then(|val| user_comment_bytes(val))
        {
            metadata.set_tag(ExifTag::UserComment(bytes));
        }
        if let Some(val) = map.get("ImageDescription") {
            metadata.set_tag(ExifTag::ImageDescription(clean_s(val)));
        }
        set_export_time_tags(&mut metadata, |tag| {
            tag.cache_keys.iter().find_map(|key| map.get(*key).cloned())
        });
        if let Some(val) = map.get("FNumber")
            && let Some(ur) = parse_ur64(val)
        {
            metadata.set_tag(ExifTag::FNumber(vec![ur]));
        }
        if let Some(val) = map.get("ExposureTime")
            && let Some(ur) = parse_ur64(val)
        {
            metadata.set_tag(ExifTag::ExposureTime(vec![ur]));
        }
        if let Some(val) = map.get("FocalLength")
            && let Some(ur) = parse_ur64(val)
        {
            metadata.set_tag(ExifTag::FocalLength(vec![ur]));
        }
        if let Some(val) = map.get("FocalLengthIn35mmFilm") {
            let cleaned = val.replace(" mm", "").replace("\"", "");
            let trimmed = cleaned.trim();
            if let Ok(f_val) = trimmed.parse::<f32>() {
                metadata.set_tag(ExifTag::FocalLengthIn35mmFormat(vec![f_val.round() as u16]));
            }
        }
        let number = |key: &str| {
            map.get(key)
                .map(|value| value.replace('"', "").trim().to_string())
        };
        if let Some(iso) = number("ISOSpeed")
            .or_else(|| number("PhotographicSensitivity"))
            .and_then(|value| value.parse::<u32>().ok())
        {
            set_iso(
                &mut metadata,
                iso,
                number("SensitivityType").and_then(|value| value.parse().ok()),
                number("RecommendedExposureIndex").and_then(|value| value.parse().ok()),
            );
        }
    }

    if !source_read_success && let Some(exif_obj) = read_exif_from_path(original_path) {
        source_read_success = true;

        let get_string_val = |field: &exif::Field| -> String {
            match &field.value {
                exif::Value::Ascii(vec) => vec
                    .iter()
                    .map(|v| {
                        String::from_utf8_lossy(v)
                            .trim_matches(char::from(0))
                            .to_string()
                    })
                    .collect::<Vec<String>>()
                    .join(" "),
                _ => field
                    .display_value()
                    .to_string()
                    .replace("\"", "")
                    .trim()
                    .to_string(),
            }
        };

        if let Some(f) = exif_obj.get_field(exif::Tag::Make, exif::In::PRIMARY) {
            metadata.set_tag(ExifTag::Make(get_string_val(f)));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::Model, exif::In::PRIMARY) {
            metadata.set_tag(ExifTag::Model(get_string_val(f)));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::LensMake, exif::In::PRIMARY) {
            metadata.set_tag(ExifTag::LensMake(get_string_val(f)));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::LensModel, exif::In::PRIMARY) {
            metadata.set_tag(ExifTag::LensModel(get_string_val(f)));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::Artist, exif::In::PRIMARY) {
            metadata.set_tag(ExifTag::Artist(get_string_val(f)));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::Copyright, exif::In::PRIMARY) {
            metadata.set_tag(ExifTag::Copyright(get_string_val(f)));
        }
        set_export_time_tags(&mut metadata, |tag| {
            exif_obj
                .get_field(tag.file_tag, exif::In::PRIMARY)
                .map(get_string_val)
        });
        if let Some(f) = exif_obj.get_field(exif::Tag::FNumber, exif::In::PRIMARY)
            && let exif::Value::Rational(v) = &f.value
            && !v.is_empty()
        {
            metadata.set_tag(ExifTag::FNumber(vec![to_ur64(&v[0])]));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::ExposureTime, exif::In::PRIMARY)
            && let exif::Value::Rational(v) = &f.value
            && !v.is_empty()
        {
            metadata.set_tag(ExifTag::ExposureTime(vec![to_ur64(&v[0])]));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::FocalLength, exif::In::PRIMARY)
            && let exif::Value::Rational(v) = &f.value
            && !v.is_empty()
        {
            metadata.set_tag(ExifTag::FocalLength(vec![to_ur64(&v[0])]));
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::ExposureBiasValue, exif::In::PRIMARY) {
            match &f.value {
                exif::Value::SRational(v) if !v.is_empty() => {
                    metadata.set_tag(ExifTag::ExposureCompensation(vec![to_ir64(&v[0])]));
                }
                exif::Value::Rational(v) if !v.is_empty() => {
                    metadata.set_tag(ExifTag::ExposureCompensation(vec![iR64 {
                        nominator: v[0].num as i32,
                        denominator: v[0].denom as i32,
                    }]));
                }
                _ => {}
            }
        }
        let iso_value = |tag| {
            exif_obj
                .get_field(tag, exif::In::PRIMARY)
                .and_then(|field| field.value.get_uint(0))
        };
        let recommended = iso_value(exif::Tag::RecommendedExposureIndex);
        // A 16-bit PhotographicSensitivity of 65535 means "65535 or more": ISOSpeed holds it.
        let iso_speed = iso_value(exif::Tag::ISOSpeed);
        if let Some(iso) = match iso_value(exif::Tag::PhotographicSensitivity) {
            Some(capped) if capped >= u32::from(u16::MAX) => iso_speed.or(Some(capped)),
            Some(iso) => Some(iso),
            None => iso_speed,
        }
        .or(recommended)
        {
            set_iso(
                &mut metadata,
                iso,
                iso_value(exif::Tag::SensitivityType).and_then(|value| u16::try_from(value).ok()),
                recommended,
            );
        }
        if let Some(f) = exif_obj.get_field(exif::Tag::FocalLengthIn35mmFilm, exif::In::PRIMARY)
            && let Some(val) = f.value.get_uint(0)
        {
            metadata.set_tag(ExifTag::FocalLengthIn35mmFormat(vec![val as u16]));
        }
        if !strip_gps {
            if let Some(f) = exif_obj.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)
                && let exif::Value::Rational(v) = &f.value
                && v.len() >= 3
            {
                metadata.set_tag(ExifTag::GPSLatitude(vec![
                    to_ur64(&v[0]),
                    to_ur64(&v[1]),
                    to_ur64(&v[2]),
                ]));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::GPSLatitudeRef, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::GPSLatitudeRef(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::GPSLongitude, exif::In::PRIMARY)
                && let exif::Value::Rational(v) = &f.value
                && v.len() >= 3
            {
                metadata.set_tag(ExifTag::GPSLongitude(vec![
                    to_ur64(&v[0]),
                    to_ur64(&v[1]),
                    to_ur64(&v[2]),
                ]));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::GPSLongitudeRef, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::GPSLongitudeRef(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::GPSAltitude, exif::In::PRIMARY)
                && let exif::Value::Rational(v) = &f.value
                && !v.is_empty()
            {
                metadata.set_tag(ExifTag::GPSAltitude(vec![to_ur64(&v[0])]));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::GPSAltitudeRef, exif::In::PRIMARY) {
                let alt_ref = f.value.get_uint(0).unwrap_or(0) as u8;
                metadata.set_tag(ExifTag::GPSAltitudeRef(vec![alt_ref]));
            }
        }
    }

    if !source_read_success
        && is_raw_file(original_path_str)
        && let Some(meta) = read_raw_metadata_from_path(Path::new(original_path_str))
    {
        if !meta.make.is_empty() {
            metadata.set_tag(ExifTag::Make(meta.make.clone()));
        }
        if !meta.model.is_empty() {
            metadata.set_tag(ExifTag::Model(meta.model.clone()));
        }
        let exif = meta.exif;
        if let Some(artist) = exif.artist {
            metadata.set_tag(ExifTag::Artist(artist));
        }
        if let Some(copyright) = exif.copyright {
            metadata.set_tag(ExifTag::Copyright(copyright));
        }
        set_export_time_tags(&mut metadata, |tag| {
            match tag.file_tag {
                exif::Tag::DateTimeOriginal => &exif.date_time_original,
                exif::Tag::DateTimeDigitized => &exif.create_date,
                exif::Tag::DateTime => &exif.modify_date,
                exif::Tag::OffsetTime => &exif.offset_time,
                exif::Tag::OffsetTimeOriginal => &exif.offset_time_original,
                exif::Tag::OffsetTimeDigitized => &exif.offset_time_digitized,
                exif::Tag::SubSecTime => &exif.sub_sec_time,
                exif::Tag::SubSecTimeOriginal => &exif.sub_sec_time_original,
                exif::Tag::SubSecTimeDigitized => &exif.sub_sec_time_digitized,
                _ => &None,
            }
            .clone()
        });
        if let Some(lens_make) = exif.lens_make {
            metadata.set_tag(ExifTag::LensMake(lens_make));
        }
        if let Some(lens_model) = exif.lens_model {
            metadata.set_tag(ExifTag::LensModel(lens_model));
        }
        if let Some(f) = exif.fnumber {
            metadata.set_tag(ExifTag::FNumber(vec![uR64 {
                nominator: f.n,
                denominator: f.d,
            }]));
        }
        if let Some(t) = exif.exposure_time {
            metadata.set_tag(ExifTag::ExposureTime(vec![uR64 {
                nominator: t.n,
                denominator: t.d,
            }]));
        }
        if let Some(fl) = exif.focal_length {
            metadata.set_tag(ExifTag::FocalLength(vec![uR64 {
                nominator: fl.n,
                denominator: fl.d,
            }]));
        }
        if let Some(iso) = exif
            .iso_speed
            .or(exif.iso_speed_ratings.map(u32::from))
            .or(exif.recommended_exposure_index)
        {
            set_iso(
                &mut metadata,
                iso,
                exif.sensitivity_type,
                exif.recommended_exposure_index,
            );
        }
        if let Some(ev) = exif.exposure_bias {
            metadata.set_tag(ExifTag::ExposureCompensation(vec![iR64 {
                nominator: ev.n,
                denominator: ev.d,
            }]));
        }
        if let Some(flash) = exif.flash {
            metadata.set_tag(ExifTag::Flash(vec![flash]));
        }
        if let Some(metering) = exif.metering_mode {
            metadata.set_tag(ExifTag::MeteringMode(vec![metering]));
        }
        if let Some(wb) = exif.white_balance {
            metadata.set_tag(ExifTag::WhiteBalance(vec![wb]));
        }
        if let Some(prog) = exif.exposure_program {
            metadata.set_tag(ExifTag::ExposureProgram(vec![prog]));
        }
        if !strip_gps && let Some(gps) = exif.gps {
            if let Some(lat) = gps.gps_latitude {
                metadata.set_tag(ExifTag::GPSLatitude(vec![
                    uR64 {
                        nominator: lat[0].n,
                        denominator: lat[0].d,
                    },
                    uR64 {
                        nominator: lat[1].n,
                        denominator: lat[1].d,
                    },
                    uR64 {
                        nominator: lat[2].n,
                        denominator: lat[2].d,
                    },
                ]));
            }
            if let Some(lat_ref) = gps.gps_latitude_ref {
                metadata.set_tag(ExifTag::GPSLatitudeRef(lat_ref));
            }
            if let Some(lon) = gps.gps_longitude {
                metadata.set_tag(ExifTag::GPSLongitude(vec![
                    uR64 {
                        nominator: lon[0].n,
                        denominator: lon[0].d,
                    },
                    uR64 {
                        nominator: lon[1].n,
                        denominator: lon[1].d,
                    },
                    uR64 {
                        nominator: lon[2].n,
                        denominator: lon[2].d,
                    },
                ]));
            }
            if let Some(lon_ref) = gps.gps_longitude_ref {
                metadata.set_tag(ExifTag::GPSLongitudeRef(lon_ref));
            }
            if let Some(alt) = gps.gps_altitude {
                metadata.set_tag(ExifTag::GPSAltitude(vec![uR64 {
                    nominator: alt.n,
                    denominator: alt.d,
                }]));
            }
            if let Some(alt_ref) = gps.gps_altitude_ref {
                metadata.set_tag(ExifTag::GPSAltitudeRef(vec![alt_ref]));
            }
        }
    }

    if strip_gps {
        for tag in 0x0000..=0x001f {
            metadata.remove_tag_by_hex_group(tag, ExifTagGroup::GPS);
        }
    }

    metadata.set_tag(ExifTag::Software("ThisIsRAW".to_string()));
    metadata.set_tag(ExifTag::Orientation(vec![1u16]));
    metadata.set_tag(ExifTag::ColorSpace(vec![1u16]));
    if is_tiff_output {
        // Required in a TIFF's Exif IFD; JPEG exports keep what they wrote before.
        metadata.set_tag(ExifTag::ExifVersion(b"0232".to_vec()));
        metadata.set_tag(ExifTag::FlashpixVersion(b"0100".to_vec()));
    }

    Some(metadata)
}

/// Adds the export EXIF to an encoded JPEG, PNG, JPEG XL or WebP. TIFF exports carry theirs
/// from the encoder (`tiff_metadata::encode_tiff_with_metadata`), so other formats are left as
/// they are.
pub fn write_image_with_metadata(
    image_bytes: &mut Vec<u8>,
    original_path_str: &str,
    output_format: &str,
    keep_metadata: bool,
    strip_gps: bool,
    inherit_all_exif: bool,
    dpi: Option<u16>,
) -> Result<(), String> {
    if !keep_metadata {
        return Ok(());
    }

    let file_type = match output_format.to_lowercase().as_str() {
        "jpg" | "jpeg" => FileExtension::JPEG,
        "png" => FileExtension::PNG {
            as_zTXt_chunk: true,
        },
        // `little_exif` wraps a bare JPEG XL codestream in the container that holds EXIF.
        "jxl" => FileExtension::JXL,
        "webp" => FileExtension::WEBP,
        _ => return Ok(()),
    };

    let Some(mut metadata) =
        collect_export_metadata(original_path_str, strip_gps, inherit_all_exif, false)
    else {
        return Ok(());
    };

    if file_type == FileExtension::WEBP {
        convert_webp_to_extended(image_bytes);
    }

    if let Some(dpi) = dpi {
        let resolution = vec![uR64 {
            nominator: dpi.into(),
            denominator: 1,
        }];
        metadata.set_tag(ExifTag::XResolution(resolution.clone()));
        metadata.set_tag(ExifTag::YResolution(resolution));
        metadata.set_tag(ExifTag::ResolutionUnit(vec![2u16]));
    }

    if let Err(e) = metadata.write_to_vec(image_bytes, file_type) {
        log::warn!("Failed to write metadata: {}", e);
    }

    Ok(())
}

/// A lossy WebP in the simple format has no room for EXIF and `little_exif` cannot convert it
/// in memory, so this adds the extended format's `VP8X` header in front of its `VP8 ` frame.
/// Anything else is left as it is.
fn convert_webp_to_extended(image_bytes: &mut Vec<u8>) {
    const VP8_FRAME: usize = 20;

    if image_bytes.len() < VP8_FRAME + 10
        || &image_bytes[0..4] != b"RIFF"
        || &image_bytes[12..16] != b"VP8 "
        || image_bytes[VP8_FRAME + 3..VP8_FRAME + 6] != [0x9D, 0x01, 0x2A]
    {
        return;
    }

    // VP8X stores width and height minus one, in 24 bits each.
    let dimension = |offset: usize| {
        u32::from(u16::from_le_bytes([image_bytes[offset], image_bytes[offset + 1]]) & 0x3FFF)
            .saturating_sub(1)
    };
    let width = dimension(VP8_FRAME + 6);
    let height = dimension(VP8_FRAME + 8);

    let mut vp8x = Vec::with_capacity(18);
    vp8x.extend_from_slice(b"VP8X");
    vp8x.extend_from_slice(&10u32.to_le_bytes());
    vp8x.extend_from_slice(&[0; 4]);
    vp8x.extend_from_slice(&width.to_le_bytes()[..3]);
    vp8x.extend_from_slice(&height.to_le_bytes()[..3]);
    image_bytes.splice(12..12, vp8x);
    let riff_size = (image_bytes.len() - 8) as u32;
    image_bytes[4..8].copy_from_slice(&riff_size.to_le_bytes());
}

pub fn get_primary_sidecar_path(image_path: &Path) -> PathBuf {
    let mut filename = image_path.file_name().unwrap_or_default().to_os_string();
    filename.push(".tirdata");
    image_path.with_file_name(filename)
}

fn load_primary_metadata(image_path: &Path) -> ImageMetadata {
    let primary = get_primary_sidecar_path(image_path);
    load_sidecar(&primary)
}

/// Caches `exif` in the image's `.tirdata`; with `only_if_missing`, only when it holds none yet.
/// An image deleted or moved since its EXIF was read gets no new `.tirdata`.
fn cache_exif(
    image_path: &Path,
    exif: HashMap<String, String>,
    only_if_missing: bool,
) -> Result<(), String> {
    crate::sidecar_store::update(&image_path.to_string_lossy(), None, |metadata| {
        let cache = image_path.exists() && (!only_if_missing || metadata.exif.is_none());
        if cache {
            metadata.exif = Some(exif);
        }
        Ok(cache)
    })
    .map(|_| ())
}

pub fn read_sidecar_exif(image_path: &Path) -> Option<HashMap<String, String>> {
    let metadata = load_primary_metadata(image_path);
    metadata.exif
}

/// EXIF for lens-profile lookup: the sidecar's own, then the physical image's
/// cached EXIF (virtual-copy sidecars store none), then the image file.
pub fn exif_for_lens_lookup(
    sidecar_exif: &Option<HashMap<String, String>>,
    image_path: &Path,
) -> Option<HashMap<String, String>> {
    if let Some(exif) = sidecar_exif {
        return Some(exif.clone());
    }
    read_exif_without_caching(image_path)
}

/// The image's cached EXIF, else its file's; nothing is written.
pub fn read_exif_without_caching(image_path: &Path) -> Option<HashMap<String, String>> {
    if let Some(exif) = read_sidecar_exif(image_path) {
        return Some(exif);
    }
    let file_bytes = crate::file_management::read_file_mapped(image_path).ok()?;
    let exif = read_exif_data_from_bytes(&image_path.to_string_lossy(), &file_bytes);
    has_descriptive_exif(&exif).then_some(exif)
}

pub fn read_exif_data_from_bytes(path: &str, file_bytes: &[u8]) -> HashMap<String, String> {
    if is_raw_file(path)
        && let Some(map) = extract_metadata(file_bytes)
    {
        return map;
    }

    let mut exif_data = HashMap::new();
    if let Some(exif) = read_exif(file_bytes) {
        for field in exif.fields() {
            let raw_val = match &field.value {
                exif::Value::Ascii(_) => match clean_ascii_value(&field.value) {
                    Some(v) => v,
                    None => continue,
                },
                exif::Value::Rational(v) if field.tag == exif::Tag::LensSpecification => {
                    match format_lens_specification(v) {
                        Some(s) => s,
                        None => continue,
                    }
                }
                _ => field.display_value().with_unit(&exif).to_string(),
            };
            exif_data.insert(field.tag.to_string(), truncate_large_exif(&raw_val));
        }
    }
    exif_data
}

pub fn read_exif_data(path: &str, file_bytes: &[u8]) -> HashMap<String, String> {
    let source_path = Path::new(path);
    let sidecar_exif = read_sidecar_exif(source_path);
    let has_sidecar_exif = sidecar_exif.is_some();
    let mut exif_map = sidecar_exif.unwrap_or_else(|| read_exif_data_from_bytes(path, file_bytes));

    let mut added_dimensions = false;
    if is_raw_file(path) && !has_pixel_dimensions(&exif_map) {
        add_raw_dimensions(&mut exif_map, file_bytes);
        added_dimensions = has_pixel_dimensions(&exif_map);
    }

    // Cache new EXIF, and RAW dimensions found by the decoder, so the file need not
    // be parsed again on the next listing.
    if (!has_sidecar_exif || added_dimensions)
        && has_descriptive_exif(&exif_map)
        && may_cache_exif(source_path)
    {
        let _ = cache_exif(source_path, exif_map.clone(), false);
    }
    exif_map
}

/// Whether EXIF may be cached in the image's `.tirdata`. A RAW's EXIF is slow to
/// read, so it always is; any other image is cached only into a sidecar it
/// already has, so listing or opening a JPEG or an export creates none.
fn may_cache_exif(image_path: &Path) -> bool {
    is_raw_file(image_path) || get_primary_sidecar_path(image_path).exists()
}

pub fn persist_exif_if_missing(source_path: &Path, source_path_str: &str, file_bytes: &[u8]) {
    if !may_cache_exif(source_path) {
        return;
    }
    {
        let metadata = load_primary_metadata(source_path);
        if metadata.exif.is_some() {
            return;
        }
    }

    let exif_map = read_exif_data_from_bytes(source_path_str, file_bytes);
    if !has_descriptive_exif(&exif_map) {
        return;
    }

    let _ = cache_exif(source_path, exif_map, true);
}

/// Saves an image a conversion made from `source_path_str` (denoising, negative conversion,
/// panorama, HDR) as TIFF or PNG with the source's EXIF embedded, so other applications see
/// what the `.tirdata` sidecar written beside it records. No colour profile is added (the
/// float TIFFs of panoramas and HDR merges are not sRGB-encoded).
pub fn save_converted_image(
    image: &image::DynamicImage,
    output_path: &Path,
    source_path_str: &str,
) -> Result<(), String> {
    let extension = output_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let is_tiff = matches!(extension.as_str(), "tif" | "tiff");
    let metadata = collect_export_metadata(source_path_str, false, true, is_tiff);

    let bytes = if is_tiff {
        let samples = match image {
            image::DynamicImage::ImageRgb32F(_) | image::DynamicImage::ImageRgba32F(_) => {
                crate::tiff_metadata::TiffSamples::ThirtyTwoFloat
            }
            image::DynamicImage::ImageRgb16(_)
            | image::DynamicImage::ImageRgba16(_)
            | image::DynamicImage::ImageLuma16(_)
            | image::DynamicImage::ImageLumaA16(_) => crate::tiff_metadata::TiffSamples::Sixteen,
            _ => crate::tiff_metadata::TiffSamples::Eight,
        };
        crate::tiff_metadata::encode_tiff_with_metadata(
            image,
            samples,
            metadata.as_ref(),
            None,
            None,
        )?
    } else if extension == "png" {
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .map_err(|e| format!("Failed to encode image: {}", e))?;
        if let Some(metadata) = metadata
            && let Err(e) = metadata.write_to_vec(
                &mut bytes,
                FileExtension::PNG {
                    as_zTXt_chunk: true,
                },
            )
        {
            log::warn!("Failed to write metadata: {}", e);
        }
        bytes
    } else {
        return Err(format!(
            "Unsupported format for a converted image: '{}'",
            extension
        ));
    };

    fs::write(output_path, bytes)
        .map_err(|e| format!("Failed to write file to '{}': {}", output_path.display(), e))
}

pub fn write_exif_sidecar(source_path_str: &str, target_image_path: &Path) -> Result<(), String> {
    write_exif_map_sidecar(target_image_path, source_exif(source_path_str))
}

/// The EXIF of the photo at `source_path_str`: its sidecar's copy, else read from the file
/// (empty when neither has any).
pub fn source_exif(source_path_str: &str) -> HashMap<String, String> {
    let source_path = Path::new(source_path_str);
    read_sidecar_exif(source_path)
        .or_else(|| {
            fs::read(source_path)
                .ok()
                .map(|bytes| read_exif_data_from_bytes(source_path_str, &bytes))
        })
        .unwrap_or_default()
}

/// Records `exif` in the `.tirdata` of the image at `target_image_path` (nothing when empty).
pub fn write_exif_map_sidecar(
    target_image_path: &Path,
    exif: HashMap<String, String>,
) -> Result<(), String> {
    if exif.is_empty() {
        return Ok(());
    }
    cache_exif(target_image_path, exif, false)
        .map_err(|e| format!("Failed to write sidecar: {}", e))
}

/// Hand-built TIFF files for tests of prefix reads.
#[cfg(test)]
pub(crate) mod test_tiff {
    /// A little-endian TIFF of `len` zero bytes with one IFD at `ifd_offset`
    /// holding `entries` as (tag, type, count, value-or-offset).
    pub(crate) fn little_endian(
        len: usize,
        ifd_offset: usize,
        entries: &[(u16, u16, u32, u32)],
    ) -> Vec<u8> {
        let mut bytes = vec![0u8; len];
        bytes[..4].copy_from_slice(b"II*\0");
        bytes[4..8].copy_from_slice(&(ifd_offset as u32).to_le_bytes());
        bytes[ifd_offset..ifd_offset + 2].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        for (index, (tag, kind, count, value)) in entries.iter().enumerate() {
            let at = ifd_offset + 2 + index * 12;
            bytes[at..at + 2].copy_from_slice(&tag.to_le_bytes());
            bytes[at + 2..at + 4].copy_from_slice(&kind.to_le_bytes());
            bytes[at + 4..at + 8].copy_from_slice(&count.to_le_bytes());
            bytes[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    /// A TIFF whose IFD at `ifd_offset` holds only an ASCII Make tag.
    pub(crate) fn with_make(len: usize, ifd_offset: usize, make: &str) -> Vec<u8> {
        let value = format!("{make}\0");
        let value_offset = ifd_offset + 2 + 12 + 4;
        let mut bytes = little_endian(
            len,
            ifd_offset,
            &[(0x010f, 2, value.len() as u32, value_offset as u32)],
        );
        bytes[value_offset..value_offset + value.len()].copy_from_slice(value.as_bytes());
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, Rgb};
    use std::io::Cursor;

    fn exif_make(exif: &Exif) -> Option<String> {
        clean_ascii_value(&exif.get_field(exif::Tag::Make, In::PRIMARY)?.value)
    }

    #[test]
    fn exports_keep_every_time_tag_in_exif_form() {
        let cached: HashMap<&str, &str> = HashMap::from([
            ("DateTimeOriginal", "2026-12-01 10:20:30"),
            ("DateTimeDigitized", "2026:12:01 10:20:31"),
            ("ModifyDate", "2026-12-02 08:00:00"),
            ("OffsetTimeOriginal", "+01:00"),
            ("SubSecTimeOriginal", "123"),
        ]);
        let mut metadata = Metadata::new();
        set_export_time_tags(&mut metadata, |tag| {
            tag.cache_keys
                .iter()
                .find_map(|key| cached.get(key).map(|value| value.to_string()))
        });
        let written = |tag: ExifTag| match metadata.get_tag(&tag).next() {
            Some(
                ExifTag::DateTimeOriginal(value)
                | ExifTag::CreateDate(value)
                | ExifTag::ModifyDate(value)
                | ExifTag::OffsetTimeOriginal(value)
                | ExifTag::SubSecTimeOriginal(value),
            ) => Some(value.clone()),
            _ => None,
        };
        let none = String::new;
        assert_eq!(
            written(ExifTag::DateTimeOriginal(none())).as_deref(),
            Some("2026:12:01 10:20:30")
        );
        assert_eq!(
            written(ExifTag::CreateDate(none())).as_deref(),
            Some("2026:12:01 10:20:31")
        );
        assert_eq!(
            written(ExifTag::ModifyDate(none())).as_deref(),
            Some("2026:12:02 08:00:00")
        );
        assert_eq!(
            written(ExifTag::OffsetTimeOriginal(none())).as_deref(),
            Some("+01:00")
        );
        assert_eq!(
            written(ExifTag::SubSecTimeOriginal(none())).as_deref(),
            Some("123")
        );
        assert_eq!(written(ExifTag::SubSecTime(none())), None);
    }

    #[test]
    fn a_user_comment_carries_its_character_code_header() {
        assert_eq!(
            user_comment_bytes(" \"Hello\" ").unwrap(),
            b"ASCII\0\0\0Hello".to_vec()
        );
        let mut unicode = b"UNICODE\0".to_vec();
        unicode.extend([0xE9, 0x00, 0x74, 0x00, 0xE9, 0x00]);
        assert_eq!(user_comment_bytes("été").unwrap(), unicode);
        // A comment cached as hex is the source's own bytes, header included.
        assert_eq!(
            user_comment_bytes("0x41534349490000004869").unwrap(),
            b"ASCII\0\0\0Hi".to_vec()
        );
        assert_eq!(
            user_comment_bytes("0xZZ").unwrap(),
            [b"ASCII\0\0\0".as_slice(), b"0xZZ"].concat()
        );
        assert_eq!(user_comment_bytes("  "), None);
    }

    #[test]
    fn tiff_exif_is_read_from_the_first_prefix_when_it_holds_the_metadata() {
        let bytes = test_tiff::with_make(1024 * 1024, 8, "Prefix Cam");
        let exif = read_exif(&bytes).unwrap();
        assert_eq!(exif_make(&exif).as_deref(), Some("Prefix Cam"));
        assert_eq!(exif.buf().len(), EXIF_PREFIX_MIN);
    }

    #[test]
    fn tiff_exif_beyond_a_prefix_is_read_from_a_longer_one_or_the_whole_file() {
        let longer = test_tiff::with_make(300_000, 200_000, "Far Cam");
        let exif = read_exif(&longer).unwrap();
        assert_eq!(exif_make(&exif).as_deref(), Some("Far Cam"));
        assert_eq!(exif.buf().len(), EXIF_PREFIX_MIN * 4);

        let whole = test_tiff::with_make(200_000, 150_000, "Whole Cam");
        let exif = read_exif(&whole).unwrap();
        assert_eq!(exif_make(&exif).as_deref(), Some("Whole Cam"));
        assert_eq!(exif.buf().len(), whole.len());
    }

    #[test]
    fn a_tiff_capture_date_is_read_in_place_even_after_the_image_data() {
        // IFD0 near the end of a 2 MB file (past the first prefixes) points to an Exif IFD.
        let (ifd0, exif_ifd) = (2_000_000, 2_000_100);
        let mut bytes = test_tiff::little_endian(
            2_100_000,
            ifd0,
            &[(0x0132, 2, 20, 2_000_200), (0x8769, 4, 1, exif_ifd as u32)],
        );
        let place = |bytes: &mut Vec<u8>, at: usize, text: &str| {
            bytes[at..at + text.len()].copy_from_slice(text.as_bytes());
        };
        place(&mut bytes, 2_000_200, "2026:03:07 10:00:00\0");
        bytes[exif_ifd..exif_ifd + 2].copy_from_slice(&1u16.to_le_bytes());
        let original = [
            0x9003u16.to_le_bytes().as_slice(),
            &2u16.to_le_bytes(),
            &20u32.to_le_bytes(),
            &2_000_300u32.to_le_bytes(),
        ]
        .concat();
        bytes[exif_ifd + 2..exif_ifd + 14].copy_from_slice(&original);
        place(&mut bytes, 2_000_300, "2026:03:07 09:30:15\0");
        assert_eq!(
            tiff_capture_date(bytes_in(&bytes)),
            parse_creation_datetime("2026:03:07 09:30:15")
        );

        // Read from the file without mapping it (an import source), the tags past
        // the image data are still found, through the file's pages.
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("scan.tif");
        fs::write(&file, &bytes).unwrap();
        let unmapped = crate::file_management::without_file_mapping(|| {
            assert!(crate::file_management::is_file_mapping_off());
            let copy = crate::file_management::read_file_mapped(&file).unwrap();
            assert_eq!(&copy[..], &bytes[..]);
            try_get_exif_creation_date(&file)
        });
        assert!(!crate::file_management::is_file_mapping_off());
        assert_eq!(unmapped, parse_creation_datetime("2026:03:07 09:30:15"));
        assert_eq!(try_get_exif_creation_date(&file), unmapped);

        // Without an Exif IFD, IFD0's DateTime; without either, none.
        let mut plain = test_tiff::little_endian(4096, 8, &[(0x0132, 2, 20, 100)]);
        place(&mut plain, 100, "2025:12:31 23:59:59\0");
        assert_eq!(
            tiff_capture_date(bytes_in(&plain)),
            parse_creation_datetime("2025:12:31 23:59:59")
        );
        assert_eq!(
            tiff_capture_date(bytes_in(&test_tiff::with_make(4096, 8, "Cam"))),
            None
        );
        assert_eq!(
            tiff_capture_date(bytes_in(b"\xff\xd8\xff\xe0 not a tiff")),
            None
        );
    }

    #[test]
    fn paged_file_reads_across_pages_and_stops_at_the_end() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("data.bin");
        let bytes: Vec<u8> = (0..FILE_PAGE_BYTES * 2 + 100).map(|i| i as u8).collect();
        fs::write(&path, &bytes).unwrap();
        let file = PagedFile::open(&path).unwrap();
        let across = FILE_PAGE_BYTES - 3..FILE_PAGE_BYTES * 2 + 7;
        assert_eq!(
            file.bytes_at(across.start, across.len()).unwrap(),
            bytes[across]
        );
        assert_eq!(
            file.bytes_at(bytes.len() - 4, 4).unwrap(),
            bytes[bytes.len() - 4..]
        );
        assert_eq!(file.bytes_at(bytes.len() - 4, 5), None);
        assert_eq!(file.bytes_at(usize::MAX, 2), None);
    }

    #[test]
    fn iso_past_65535_is_written_in_full() {
        let iso_tags = |iso, sensitivity_type, recommended| {
            let mut metadata = Metadata::new();
            set_iso(&mut metadata, iso, sensitivity_type, recommended);
            let read = |tag: ExifTag| match metadata.get_tag(&tag).next() {
                Some(ExifTag::ISO(v) | ExifTag::SensitivityType(v)) => Some(u32::from(v[0])),
                Some(ExifTag::ISOSpeed(v) | ExifTag::RecommendedExposureIndex(v)) => Some(v[0]),
                _ => None,
            };
            [
                read(ExifTag::ISO(vec![])),
                read(ExifTag::SensitivityType(vec![])),
                read(ExifTag::RecommendedExposureIndex(vec![])),
                read(ExifTag::ISOSpeed(vec![])),
            ]
        };
        assert_eq!(
            iso_tags(102_400, None, None),
            [Some(65_535), None, Some(102_400), Some(102_400)]
        );
        assert_eq!(iso_tags(400, None, None), [Some(400), None, None, None]);
        assert_eq!(
            iso_tags(800, Some(2), Some(800)),
            [Some(800), Some(2), Some(800), None]
        );
    }

    #[test]
    fn exports_inherit_no_source_file_data_and_at_most_the_exif_limit() {
        let undef = |len: usize, tag: u16, group: ExifTagGroup| {
            ExifTag::UnknownUNDEF(vec![1; len], tag, group)
        };
        let mut source = Metadata::new();
        source.set_tag(ExifTag::Make("Test Camera Co.".to_string()));
        source.set_tag(undef(300_000, 0x935C, ExifTagGroup::GENERIC));
        source.set_tag(undef(20_000, 0x8649, ExifTagGroup::GENERIC));
        source.set_tag(undef(3_000, 0x8773, ExifTagGroup::GENERIC));
        source.set_tag(undef(40_000, 0x9286, ExifTagGroup::EXIF));
        source.set_tag(undef(10_000, 0xA420, ExifTagGroup::EXIF));
        source.set_tag(ExifTag::Software("Editor".to_string()));

        let inherited = inheritable_exif(&source).unwrap();
        let tags: Vec<u16> = inherited
            .get_ifds()
            .iter()
            .flat_map(|ifd| ifd.get_tags())
            .map(|tag| tag.as_u16())
            .collect();
        for kept in [0x010F, 0x0131, 0x9286] {
            assert!(tags.contains(&kept), "{kept:#06x} missing from {tags:x?}");
        }
        // TIFF file data never follows; a tag past the limit is left out.
        for dropped in [0x935C, 0x8649, 0x8773, 0xA420] {
            assert!(!tags.contains(&dropped), "{dropped:#06x} in {tags:x?}");
        }
        assert!(inheritable_exif(&Metadata::new()).is_none());
    }

    fn encoded_test_tiff() -> Vec<u8> {
        let image = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(3, 2, Rgb([20, 40, 60])));
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Tiff)
            .unwrap();
        bytes
    }

    #[test]
    fn converted_images_embed_the_source_exif() {
        let folder = tempfile::tempdir().unwrap();
        let source_path = folder.path().join("source.tiff");
        let mut source_bytes = encoded_test_tiff();
        let mut source_metadata =
            Metadata::new_from_vec(&source_bytes, FileExtension::TIFF).unwrap();
        source_metadata.set_tag(ExifTag::Make("Test Camera Co.".to_string()));
        source_metadata
            .write_to_vec(&mut source_bytes, FileExtension::TIFF)
            .unwrap();
        fs::write(&source_path, source_bytes).unwrap();

        let outputs = [
            (
                "pano.tiff",
                DynamicImage::ImageRgb32F(image::ImageBuffer::from_pixel(
                    3,
                    2,
                    Rgb([0.25f32, 0.5, 1.5]),
                )),
                FileExtension::TIFF,
            ),
            (
                "denoised.tiff",
                DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
                    3,
                    2,
                    Rgb([1000u16, 2000, 3000]),
                )),
                FileExtension::TIFF,
            ),
            (
                "denoised.png",
                DynamicImage::ImageRgb8(ImageBuffer::from_pixel(3, 2, Rgb([20, 40, 60]))),
                FileExtension::PNG {
                    as_zTXt_chunk: true,
                },
            ),
        ];
        for (name, image, file_type) in outputs {
            let output_path = folder.path().join(name);
            save_converted_image(&image, &output_path, source_path.to_str().unwrap()).unwrap();
            let bytes = fs::read(&output_path).unwrap();
            let decoded = image::load_from_memory(&bytes).unwrap();
            assert_eq!(decoded.color(), image.color(), "{name}");
            let written = Metadata::new_from_vec(&bytes, file_type).unwrap();
            assert!(
                written
                    .into_iter()
                    .any(|tag| matches!(tag, ExifTag::Make(v) if v == "Test Camera Co.")),
                "{name}"
            );
        }
    }

    #[test]
    fn jxl_and_webp_exports_carry_the_source_exif_and_strip_gps_on_request() {
        jxl_oxide::integration::register_image_decoding_hook();
        let folder = tempfile::tempdir().unwrap();
        let source_path = folder.path().join("source.tiff");
        let mut source_bytes = encoded_test_tiff();
        let mut source_metadata =
            Metadata::new_from_vec(&source_bytes, FileExtension::TIFF).unwrap();
        source_metadata.set_tag(ExifTag::Make("Test Camera Co.".to_string()));
        source_metadata.set_tag(ExifTag::GPSLatitude(vec![
            uR64 {
                nominator: 40,
                denominator: 1,
            };
            3
        ]));
        source_metadata.set_tag(ExifTag::GPSLatitudeRef("N".to_string()));
        source_metadata
            .write_to_vec(&mut source_bytes, FileExtension::TIFF)
            .unwrap();
        fs::write(&source_path, source_bytes).unwrap();

        let image = DynamicImage::ImageRgb8(ImageBuffer::from_fn(17, 9, |x, y| {
            Rgb([(x * 15) as u8, (y * 28) as u8, 90])
        }));
        let rgb = image.to_rgb8();
        let (width, height) = (image.width(), image.height());
        let lossless_jxl = jxl_encoder::LosslessConfig::new()
            .with_tree_learning(false)
            .encode(rgb.as_raw(), width, height, jxl_encoder::PixelLayout::Rgb8)
            .unwrap();
        let lossy_jxl = jxl_encoder::LossyConfig::new(1.0)
            .encode(rgb.as_raw(), width, height, jxl_encoder::PixelLayout::Rgb8)
            .unwrap();
        let webp = webp::Encoder::from_image(&image)
            .unwrap()
            .encode(90.0)
            .to_vec();
        assert_eq!(
            &webp[12..16],
            b"VP8 ",
            "the export writes simple lossy WebP"
        );

        let outputs = [
            ("jxl", lossless_jxl, FileExtension::JXL),
            ("jxl", lossy_jxl, FileExtension::JXL),
            ("webp", webp, FileExtension::WEBP),
        ];
        for (format, encoded, file_type) in outputs {
            for strip_gps in [false, true] {
                let mut bytes = encoded.clone();
                write_image_with_metadata(
                    &mut bytes,
                    source_path.to_str().unwrap(),
                    format,
                    true,
                    strip_gps,
                    true,
                    None,
                )
                .unwrap();

                let decoded = image::load_from_memory(&bytes).unwrap();
                assert_eq!(
                    (decoded.width(), decoded.height()),
                    (width, height),
                    "{format}"
                );
                let written = Metadata::new_from_vec(&bytes, file_type).unwrap();
                let has = |wanted: &dyn Fn(&ExifTag) -> bool| written.into_iter().any(wanted);
                assert!(
                    has(&|tag| matches!(tag, ExifTag::Make(v) if v == "Test Camera Co.")),
                    "{format}"
                );
                assert_eq!(
                    has(&|tag| matches!(tag, ExifTag::GPSLatitudeRef(_))),
                    !strip_gps,
                    "{format}"
                );
            }
        }
    }

    #[test]
    fn tiff_exports_carry_the_full_source_exif_and_strip_gps_on_request() {
        let folder = tempfile::tempdir().unwrap();
        let source_path = folder.path().join("source.tiff");
        let mut source_bytes = encoded_test_tiff();
        let mut source_metadata =
            Metadata::new_from_vec(&source_bytes, FileExtension::TIFF).unwrap();
        source_metadata.set_tag(ExifTag::Make("Test Camera Co.".to_string()));
        source_metadata.set_tag(ExifTag::ImageDescription("Café ☕".to_string()));
        source_metadata.set_tag(ExifTag::WhiteBalance(vec![1]));
        source_metadata.set_tag(ExifTag::GPSLatitude(vec![
            uR64 {
                nominator: 40,
                denominator: 1,
            };
            3
        ]));
        source_metadata.set_tag(ExifTag::GPSLatitudeRef("N".to_string()));
        source_metadata.set_tag(ExifTag::Software("Source Software".to_string()));
        source_metadata
            .write_to_vec(&mut source_bytes, FileExtension::TIFF)
            .unwrap();
        fs::write(&source_path, source_bytes).unwrap();
        let image = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(3, 2, Rgb([20, 40, 60])));

        for strip_gps in [false, true] {
            let metadata =
                collect_export_metadata(source_path.to_str().unwrap(), strip_gps, true, true)
                    .unwrap();
            let bytes = crate::tiff_metadata::encode_tiff_with_metadata(
                &image,
                crate::tiff_metadata::TiffSamples::Eight,
                Some(&metadata),
                None,
                None,
            )
            .unwrap();

            image::load_from_memory_with_format(&bytes, image::ImageFormat::Tiff).unwrap();
            let output = Metadata::new_from_vec(&bytes, FileExtension::TIFF).unwrap();
            let has = |wanted: &dyn Fn(&ExifTag) -> bool| output.into_iter().any(wanted);
            assert!(has(
                &|tag| matches!(tag, ExifTag::Make(v) if v == "Test Camera Co.")
            ));
            assert!(has(
                &|tag| matches!(tag, ExifTag::ImageDescription(v) if v == "Café ☕")
            ));
            assert!(has(
                &|tag| matches!(tag, ExifTag::WhiteBalance(v) if v == &vec![1])
            ));
            assert!(has(
                &|tag| matches!(tag, ExifTag::Software(v) if v == "ThisIsRAW")
            ));
            assert_eq!(
                has(&|tag| matches!(tag, ExifTag::GPSLatitude(_))),
                !strip_gps
            );
        }
    }

    #[test]
    fn dimension_only_exif_is_not_descriptive() {
        let dimensions = HashMap::from([
            ("PixelXDimension".to_string(), "6384".to_string()),
            ("PixelYDimension".to_string(), "4182".to_string()),
        ]);
        assert!(!has_descriptive_exif(&dimensions));

        let mut descriptive = dimensions.clone();
        descriptive.insert("Model".to_string(), "X-T3".to_string());
        assert!(has_descriptive_exif(&descriptive));
        assert!(!has_descriptive_exif(&HashMap::new()));
    }

    #[test]
    fn dimension_only_sidecar_exif_is_ignored_so_it_is_read_again() {
        let folder = tempfile::tempdir().unwrap();
        let sidecar = folder.path().join("image.raf.tirdata");
        let dimension_only = ImageMetadata {
            exif: Some(HashMap::from([
                ("PixelXDimension".to_string(), "6384".to_string()),
                ("PixelYDimension".to_string(), "4182".to_string()),
            ])),
            rating: 3,
            ..ImageMetadata::default()
        };
        fs::write(&sidecar, serde_json::to_string(&dimension_only).unwrap()).unwrap();

        let loaded = load_sidecar(&sidecar);
        assert!(loaded.exif.is_none());
        assert_eq!(loaded.rating, 3);

        let complete = ImageMetadata {
            exif: Some(HashMap::from([("Model".to_string(), "X-T3".to_string())])),
            ..ImageMetadata::default()
        };
        fs::write(&sidecar, serde_json::to_string(&complete).unwrap()).unwrap();
        assert_eq!(load_sidecar(&sidecar).exif, complete.exif);
    }

    /// The lens's focal length copied as the 35 mm value by older builds is dropped on read;
    /// a real 35 mm tag ("75 mm", or "50 mm" on a full-frame camera) is kept.
    #[test]
    fn a_copied_35mm_focal_length_is_dropped_on_read() {
        let folder = tempfile::tempdir().unwrap();
        let sidecar = folder.path().join("image.cr3.tirdata");
        let cached = |focal_35mm: &str| ImageMetadata {
            exif: Some(HashMap::from([
                ("Model".to_string(), "EOS R5".to_string()),
                ("Artist".to_string(), "Edited by hand".to_string()),
                ("FocalLength".to_string(), "50".to_string()),
                ("FocalLengthIn35mmFilm".to_string(), focal_35mm.to_string()),
            ])),
            ..ImageMetadata::default()
        };

        fs::write(&sidecar, serde_json::to_string(&cached("50")).unwrap()).unwrap();
        let exif = load_sidecar(&sidecar).exif.unwrap();
        assert!(!exif.contains_key("FocalLengthIn35mmFilm"));
        assert_eq!(exif["Artist"], "Edited by hand");

        for real in ["75 mm", "50 mm"] {
            fs::write(&sidecar, serde_json::to_string(&cached(real)).unwrap()).unwrap();
            assert_eq!(
                load_sidecar(&sidecar).exif.unwrap()["FocalLengthIn35mmFilm"],
                real
            );
        }
    }

    #[test]
    fn reading_a_bloated_sidecar_trims_it_without_writing() {
        let folder = tempfile::tempdir().unwrap();
        let sidecar = folder.path().join("image.raf.tirdata");
        let bloated = ImageMetadata {
            exif: Some(HashMap::from([
                ("Model".to_string(), "X-T3".to_string()),
                ("MakerNote".to_string(), "x".repeat(2_000)),
            ])),
            ..ImageMetadata::default()
        };
        let written = serde_json::to_string(&bloated).unwrap();
        fs::write(&sidecar, &written).unwrap();

        let loaded = load_sidecar(&sidecar);
        assert!(loaded.exif.unwrap()["MakerNote"].len() < 500);
        assert_eq!(fs::read_to_string(&sidecar).unwrap(), written);
    }

    #[test]
    fn only_raws_get_a_sidecar_just_for_cached_exif() {
        let folder = tempfile::tempdir().unwrap();
        let raw = folder.path().join("IMG_1.CR3");
        let jpeg = folder.path().join("IMG_1_edited.jpg");
        assert!(may_cache_exif(&raw));
        assert!(!may_cache_exif(&jpeg));
        fs::write(get_primary_sidecar_path(&jpeg), "{}").unwrap();
        assert!(may_cache_exif(&jpeg));
    }
}
