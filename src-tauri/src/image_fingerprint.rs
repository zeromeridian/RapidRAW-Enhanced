//! Content fingerprints of image files for the duplicate finder (Plan item 151,
//! `docs/DUPLICATE_FINDER_PLAN.md`), after upstream's `catalog/fingerprint.rs` (`f555b4a1`). The
//! image data inside a file is found (the largest strip or tile set of a TIFF, DNG or TIFF-based
//! RAW, a JPEG's scan, a RAF's sensor data, a HEIF's largest `mdat` box) and every byte of
//! metadata is left out, so a copy whose keywords, rating or XMP differ still matches.
//!
//! `fingerprint` hashes the data's format, pixel size and length with its first and last 64 KB:
//! cheap, about 0.2 MB read per file, but only a sign that two files hold the same data.
//! `content_hash` hashes all of the data and settles it. Upstream's video parser is left out, as
//! ThisIsRAW lists no videos.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io;
use std::path::Path;

/// Bytes the quick fingerprint takes from each end of the image data.
const SAMPLE: u64 = 64 * 1024;
/// The most header bytes read while looking for the image data.
const HEADER_BUDGET: u64 = 1024 * 1024;
const MAX_IFDS: usize = 64;
const MAX_IFD_ENTRIES: u64 = 4096;
const MAX_BOXES: usize = 4096;
/// How much of the image data `content_hash` reads at a time.
const HASH_CHUNK: u64 = 1024 * 1024;

/// A file's quick fingerprint and the pixel size its image data records (0 when unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub quick: String,
    pub width: u32,
    pub height: u32,
}

struct Payload {
    format: &'static str,
    width: u32,
    height: u32,
    segments: Vec<(u64, u64)>,
}

/// The image data found in a file: its payload, its parts merged where they touch, their length.
struct Located {
    payload: Payload,
    segments: Vec<(u64, u64)>,
    len: u64,
}

struct Source {
    file: File,
    size: u64,
    cache: Vec<(u64, Vec<u8>)>,
    header_read: u64,
}

#[cfg(unix)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
}

#[cfg(windows)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_read(buf, offset) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

impl Source {
    fn open(path: &Path) -> Option<Source> {
        let file = File::open(path).ok()?;
        let size = file.metadata().ok()?.len();
        let mut source = Source {
            file,
            size,
            cache: Vec::new(),
            header_read: 0,
        };
        let head = source.header(0, size.min(SAMPLE))?;
        source.cache.push((0, head));
        Some(source)
    }

    fn head(&self) -> &[u8] {
        &self.cache[0].1
    }

    fn cached(&self, offset: u64, len: u64) -> Option<Vec<u8>> {
        self.cache.iter().find_map(|(start, bytes)| {
            let from = offset.checked_sub(*start)?;
            let to = from.checked_add(len)?;
            (to <= bytes.len() as u64).then(|| bytes[from as usize..to as usize].to_vec())
        })
    }

    fn fetch(&mut self, offset: u64, len: u64) -> Option<Vec<u8>> {
        if offset.checked_add(len)? > self.size {
            return None;
        }
        if let Some(bytes) = self.cached(offset, len) {
            return Some(bytes);
        }
        let mut buf = vec![0u8; usize::try_from(len).ok()?];
        read_exact_at(&self.file, &mut buf, offset).ok()?;
        Some(buf)
    }

    /// Reads header bytes, at most `HEADER_BUDGET` in all, so a damaged file cannot make the
    /// search read it whole.
    fn header(&mut self, offset: u64, len: u64) -> Option<Vec<u8>> {
        if self.cached(offset, len).is_none() {
            self.header_read = self
                .header_read
                .checked_add(len)
                .filter(|read| *read <= HEADER_BUDGET)?;
        }
        self.fetch(offset, len)
    }

    /// Up to `SAMPLE` bytes from the start of `segments`, or from their end.
    fn sample(&mut self, segments: &[(u64, u64)], from_end: bool) -> Option<Vec<u8>> {
        let mut pieces = Vec::new();
        let mut wanted = SAMPLE;
        for index in 0..segments.len() {
            if wanted == 0 {
                break;
            }
            let (offset, len) = segments[if from_end {
                segments.len() - 1 - index
            } else {
                index
            }];
            let take = len.min(wanted);
            let start = if from_end {
                offset + len - take
            } else {
                offset
            };
            pieces.push(self.fetch(start, take)?);
            wanted -= take;
        }
        if from_end {
            pieces.reverse();
        }
        Some(pieces.concat())
    }

    fn locate(&mut self) -> Option<Located> {
        let parser: fn(&mut Source) -> Option<Payload> = {
            let head = self.head();
            if head.starts_with(&[0xFF, 0xD8]) {
                jpeg
            } else if head.starts_with(b"FUJIFILMCCD-RAW ") {
                raf
            } else if head.len() >= 8
                && matches!(&head[4..8], b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free")
            {
                bmff
            } else {
                tiff
            }
        };
        let size = self.size;
        let payload = parser(self)?;
        let segments = coalesce(&payload.segments);
        let len: u64 = segments.iter().map(|&(_, len)| len).sum();
        let inside = segments
            .iter()
            .all(|&(offset, len)| offset.checked_add(len).is_some_and(|end| end <= size));
        (len > 0 && inside).then_some(Located {
            payload,
            segments,
            len,
        })
    }
}

/// Starts a hash with what describes the image data: its format, pixel size and length.
fn described(located: &Located) -> blake3::Hasher {
    let mut hasher = blake3::Hasher::new();
    hasher.update(located.payload.format.as_bytes());
    hasher.update(&[0]);
    hasher.update(&located.payload.width.to_le_bytes());
    hasher.update(&located.payload.height.to_le_bytes());
    hasher.update(&located.len.to_le_bytes());
    hasher
}

/// The quick fingerprint of the image data in `path`; `None` when no image data is found in it.
pub fn fingerprint(path: &Path) -> Option<Fingerprint> {
    let mut source = Source::open(path)?;
    let located = source.locate()?;
    let first = source.sample(&located.segments, false)?;
    let last = source.sample(&located.segments, true)?;
    let mut hasher = described(&located);
    hasher.update(&first);
    hasher.update(&last);
    Some(Fingerprint {
        quick: hasher.finalize().to_hex().to_string(),
        width: located.payload.width,
        height: located.payload.height,
    })
}

/// A hash of all of the image data in `path`, read in parts; `None` when no image data is found
/// or the file cannot be read to the end.
pub fn content_hash(path: &Path) -> Option<String> {
    let mut source = Source::open(path)?;
    let located = source.locate()?;
    let mut hasher = described(&located);
    let mut buffer = Vec::new();
    for &(offset, len) in &located.segments {
        let mut at = offset;
        let end = offset + len;
        while at < end {
            let take = (end - at).min(HASH_CHUNK);
            buffer.resize(usize::try_from(take).ok()?, 0);
            read_exact_at(&source.file, &mut buffer, at).ok()?;
            hasher.update(&buffer);
            at += take;
        }
    }
    Some(hasher.finalize().to_hex().to_string())
}

fn coalesce(segments: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(segments.len());
    for &(offset, len) in segments.iter().filter(|&&(_, len)| len > 0) {
        match merged.last_mut() {
            Some((start, total)) if start.checked_add(*total) == Some(offset) => *total += len,
            _ => merged.push((offset, len)),
        }
    }
    merged
}

fn u16_at(bytes: &[u8], at: usize, le: bool) -> Option<u16> {
    let raw: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
    Some(if le {
        u16::from_le_bytes(raw)
    } else {
        u16::from_be_bytes(raw)
    })
}

fn u32_at(bytes: &[u8], at: usize, le: bool) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(if le {
        u32::from_le_bytes(raw)
    } else {
        u32::from_be_bytes(raw)
    })
}

fn u64_at(bytes: &[u8], at: usize, le: bool) -> Option<u64> {
    let raw: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
    Some(if le {
        u64::from_le_bytes(raw)
    } else {
        u64::from_be_bytes(raw)
    })
}

/// The largest strip or tile set of a TIFF, BigTIFF, DNG or TIFF-based RAW (ORF, RW2 and the
/// others), following every IFD and SubIFD.
fn tiff(source: &mut Source) -> Option<Payload> {
    let head = source.head();
    let le = match head.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let magic = u16_at(head, 2, le)?;
    let big = match magic {
        42 | 0x4F52 | 0x5352 | 0x55 => false,
        43 => true,
        _ => return None,
    };
    let rw2 = magic == 0x55;
    let pointer = |bytes: &[u8], at: usize| {
        if big {
            u64_at(bytes, at, le)
        } else {
            u32_at(bytes, at, le).map(u64::from)
        }
    };
    let first = pointer(head, if big { 8 } else { 4 })?;
    let (entry_size, count_size, inline): (u64, u64, u64) =
        if big { (20, 8, 8) } else { (12, 2, 4) };

    let mut queue = VecDeque::from([first]);
    let mut seen = HashSet::new();
    let mut best: Option<Payload> = None;
    let mut best_total = 0u64;
    while let Some(offset) = queue.pop_front() {
        if offset == 0 || seen.len() >= MAX_IFDS || !seen.insert(offset) {
            continue;
        }
        let Some(count_bytes) = source.header(offset, count_size) else {
            continue;
        };
        let count = if big {
            u64_at(&count_bytes, 0, le)?
        } else {
            u64::from(u16_at(&count_bytes, 0, le)?)
        };
        if count == 0 || count > MAX_IFD_ENTRIES {
            continue;
        }
        let Some(table) = offset
            .checked_add(count_size)
            .and_then(|at| source.header(at, count * entry_size + inline))
        else {
            continue;
        };
        let mut tags: HashMap<u16, Vec<u64>> = HashMap::new();
        for entry in table[..(count * entry_size) as usize].chunks_exact(entry_size as usize) {
            let tag = u16_at(entry, 0, le)?;
            // Width, length, strip offsets and counts, tile offsets and counts, SubIFDs; RW2
            // keeps its sensor size and data offset in tags of its own.
            let wanted = matches!(tag, 256 | 257 | 273 | 279 | 324 | 325 | 330)
                || (rw2 && matches!(tag, 2 | 3 | 280));
            let width = match u16_at(entry, 2, le)? {
                3 => 2,
                4 | 13 => 4,
                16 | 18 => 8,
                _ => continue,
            };
            let values = pointer(entry, 4)?;
            let Some(len) = values.checked_mul(width).filter(|_| wanted) else {
                continue;
            };
            let field = &entry[(entry_size - inline) as usize..];
            let data = if len <= inline {
                field[..len as usize].to_vec()
            } else {
                match source.header(pointer(field, 0)?, len) {
                    Some(data) => data,
                    None => continue,
                }
            };
            let parsed = data
                .chunks_exact(width as usize)
                .map(|value| match width {
                    2 => u16_at(value, 0, le).map(u64::from),
                    4 => u32_at(value, 0, le).map(u64::from),
                    _ => u64_at(value, 0, le),
                })
                .collect::<Option<Vec<u64>>>()?;
            tags.insert(tag, parsed);
        }
        queue.push_back(pointer(&table, (count * entry_size) as usize)?);
        queue.extend(tags.get(&330).into_iter().flatten().copied());

        let tiled = tags.contains_key(&324);
        let offsets = match (rw2, tiled) {
            (true, _) if tags.contains_key(&280) => &tags[&280],
            (_, true) => &tags[&324],
            _ => match tags.get(&273) {
                Some(offsets) => offsets,
                None => continue,
            },
        };
        if offsets.contains(&0) {
            continue;
        }
        let counts = match tags.get(if tiled { &325 } else { &279 }) {
            Some(counts) if counts.len() == offsets.len() && counts.iter().any(|&n| n > 0) => {
                counts.clone()
            }
            _ if offsets.len() == 1 => vec![source.size.saturating_sub(offsets[0])],
            _ => continue,
        };
        let segments: Vec<(u64, u64)> = offsets.iter().copied().zip(counts).collect();
        if segments
            .iter()
            .any(|&(at, len)| at.checked_add(len).is_none_or(|end| end > source.size))
        {
            continue;
        }
        let total: u64 = segments.iter().map(|&(_, len)| len).sum();
        if total > best_total {
            let dimension = |tag: u16, fallback: u16| {
                tags.get(&tag)
                    .or(if rw2 { tags.get(&fallback) } else { None })
                    .and_then(|values| values.first())
                    .map_or(0, |&value| value as u32)
            };
            best_total = total;
            best = Some(Payload {
                format: "tiff",
                width: dimension(256, 2),
                height: dimension(257, 3),
                segments,
            });
        }
    }
    best
}

/// A JPEG's entropy-coded data: from the end of its first scan header to its end marker.
fn jpeg(source: &mut Source) -> Option<Payload> {
    let mut offset = 2u64;
    let (mut width, mut height) = (0u32, 0u32);
    let start = loop {
        let marker = source.header(offset, 4)?;
        if marker[0] != 0xFF {
            return None;
        }
        match marker[1] {
            0xFF => offset += 1,
            0x01 | 0xD0..=0xD8 => offset += 2,
            0xD9 => return None,
            kind => {
                let len = u64::from(u16_at(&marker, 2, false)?);
                if len < 2 {
                    return None;
                }
                if matches!(kind, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                    let frame = source.header(offset + 4, 5)?;
                    height = u32::from(u16_at(&frame, 1, false)?);
                    width = u32::from(u16_at(&frame, 3, false)?);
                }
                offset += 2 + len;
                if kind == 0xDA {
                    break offset;
                }
            }
        }
    };
    let tail_start = source.size.saturating_sub(SAMPLE).max(start);
    let tail = source.header(tail_start, source.size.checked_sub(tail_start)?)?;
    let end = tail
        .windows(2)
        .rposition(|pair| pair == [0xFF, 0xD9])
        .map_or(source.size, |at| tail_start + at as u64 + 2);
    source.cache.push((tail_start, tail));
    Some(Payload {
        format: "jpeg",
        width,
        height,
        segments: vec![(start, end - start)],
    })
}

/// A RAF's sensor data, whose offset and length its header records.
fn raf(source: &mut Source) -> Option<Payload> {
    let head = source.head();
    Some(Payload {
        format: "raf",
        width: 0,
        height: 0,
        segments: vec![(
            u64::from(u32_at(head, 0x64, false)?),
            u64::from(u32_at(head, 0x68, false)?),
        )],
    })
}

/// The largest `mdat` box of a HEIF (ISO base media file).
fn bmff(source: &mut Source) -> Option<Payload> {
    let mut offset = 0u64;
    let mut best: Option<(u64, u64)> = None;
    for _ in 0..MAX_BOXES {
        if offset + 8 > source.size {
            break;
        }
        let header = source.header(offset, (source.size - offset).min(16))?;
        let (len, header_len) = match u32_at(&header, 0, false)? {
            0 => (source.size - offset, 8),
            1 => (u64_at(&header, 8, false)?, 16),
            len => (u64::from(len), 8),
        };
        if len < header_len || offset.checked_add(len)? > source.size {
            break;
        }
        if &header[4..8] == b"mdat" && best.is_none_or(|(_, size)| len - header_len > size) {
            best = Some((offset + header_len, len - header_len));
        }
        offset += len;
    }
    Some(Payload {
        format: "bmff",
        width: 0,
        height: 0,
        segments: vec![best?],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A JPEG with an APP1 segment holding `metadata`, a 3000×2000 frame header and `scan`.
    fn jpeg_bytes(metadata: &[u8], scan: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        bytes.extend([0xFF, 0xE1]);
        bytes.extend(((metadata.len() + 2) as u16).to_be_bytes());
        bytes.extend(metadata);
        bytes.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        bytes.extend(2000u16.to_be_bytes());
        bytes.extend(3000u16.to_be_bytes());
        bytes.extend([0x01, 0x01, 0x11, 0x00]);
        bytes.extend([0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]);
        bytes.extend(scan);
        bytes.extend([0xFF, 0xD9]);
        bytes
    }

    /// A little-endian TIFF: a header, an `ImageDescription` of `description`, then one IFD with
    /// width, length and one strip holding `strip`.
    fn tiff_bytes(description: &[u8], strip: &[u8]) -> Vec<u8> {
        let mut bytes = b"II".to_vec();
        bytes.extend(42u16.to_le_bytes());
        let description_at = 8u32;
        let strip_at = description_at + description.len() as u32;
        let ifd_at = strip_at + strip.len() as u32;
        bytes.extend(ifd_at.to_le_bytes());
        bytes.extend(description);
        bytes.extend(strip);
        let entries: [(u16, u16, u32, u32); 5] = [
            (256, 4, 1, 640),
            (257, 4, 1, 480),
            (270, 2, description.len() as u32, description_at),
            (273, 4, 1, strip_at),
            (279, 4, 1, strip.len() as u32),
        ];
        bytes.extend((entries.len() as u16).to_le_bytes());
        for (tag, kind, count, value) in entries {
            bytes.extend(tag.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(count.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(0u32.to_le_bytes());
        bytes
    }

    fn written(directory: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn a_jpeg_matches_its_copy_with_other_metadata_but_not_other_pixels() {
        let directory = tempfile::tempdir().unwrap();
        let scan: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let original = written(
            directory.path(),
            "a.jpg",
            &jpeg_bytes(b"Exif rating 1", &scan),
        );
        let retagged = written(
            directory.path(),
            "b.jpg",
            &jpeg_bytes(b"Exif rating 5 with many more keywords", &scan),
        );
        let mut other_scan = scan.clone();
        other_scan[100_000] ^= 0xFF;
        let edited = written(
            directory.path(),
            "c.jpg",
            &jpeg_bytes(b"Exif rating 1", &other_scan),
        );

        let print = fingerprint(&original).unwrap();
        assert_eq!((print.width, print.height), (3000, 2000));
        assert_eq!(fingerprint(&retagged), Some(print.clone()));
        assert_eq!(content_hash(&original), content_hash(&retagged));
        // A change in the middle escapes the quick samples; the content hash sees it.
        assert_eq!(fingerprint(&edited), Some(print));
        assert_ne!(content_hash(&original), content_hash(&edited));
    }

    #[test]
    fn a_tiff_matches_its_copy_whose_metadata_moved_its_strip() {
        let directory = tempfile::tempdir().unwrap();
        let strip: Vec<u8> = (0..150_000u32).map(|i| (i % 241) as u8).collect();
        let short = written(directory.path(), "a.tif", &tiff_bytes(b"short\0", &strip));
        let long = written(
            directory.path(),
            "b.tif",
            &tiff_bytes(b"a much longer description\0", &strip),
        );

        let print = fingerprint(&short).unwrap();
        assert_eq!((print.width, print.height), (640, 480));
        assert_eq!(fingerprint(&long), Some(print));
        assert_eq!(content_hash(&short), content_hash(&long));
    }

    #[test]
    fn a_file_without_image_data_has_no_fingerprint() {
        let directory = tempfile::tempdir().unwrap();
        let text = written(directory.path(), "notes.jpg", b"not an image at all");
        assert_eq!(fingerprint(&text), None);
        assert_eq!(content_hash(&text), None);
        assert_eq!(fingerprint(&directory.path().join("missing.jpg")), None);
    }
}
