/** Reading the EXIF strings the backend lists per photo (`ImageFile.exif`) as values. */

export type ExifMap = { [key: string]: string } | null | undefined;

/** The EXIF reader keeps quotes around strings; empty when the tag is missing. */
export function exifText(value: unknown) {
  if (value === undefined || value === null) return '';
  return String(value).replace(/"/g, '').trim();
}

/**
 * Make and model as one name, without repeating a make the model already starts with
 * ("Canon" + "Canon EOS R5", "NIKON CORPORATION" + "NIKON Z 6").
 */
export function formatCameraName(make: string, model: string) {
  const makeWord = make.split(/\s+/)[0].toLowerCase();
  const modelLower = model.toLowerCase();
  const repeatsMake = makeWord !== '' && (modelLower === makeWord || modelLower.startsWith(`${makeWord} `));
  return [repeatsMake ? '' : make, model].filter(Boolean).join(' ');
}

/** An exposure time such as "1/250" or "2.5 s" in seconds; 0 when there is none. */
export const parseShutter = (val: string | undefined): number => {
  if (!val) return 0;
  const cleanVal = val.replace(/s/i, '').trim();
  const parts = cleanVal.split('/');
  if (parts.length === 2) {
    const num = parseFloat(parts[0]);
    const den = parseFloat(parts[1]);
    return den !== 0 ? num / den : 0;
  }
  const numVal = parseFloat(cleanVal);
  return isNaN(numVal) ? 0 : numVal;
};

/** An exposure time in seconds as photographers write it: `1/250` below a second, else `2.5`. */
export const formatShutter = (seconds: number) => (seconds >= 1 ? `${seconds}` : `1/${Math.round(1 / seconds)}`);

/** The first number in an EXIF text such as "f/2.8" or "50.0 mm"; 0 when there is none. */
const parseExifNumber = (val: string | undefined): number => {
  const match = val?.match(/(\d+(\.\d+)?)/);
  const numVal = match ? parseFloat(match[0]) : 0;
  return isNaN(numVal) ? 0 : numVal;
};

export const parseAperture = parseExifNumber;
export const parseFocalLength = parseExifNumber;

/** The ISO speed as listed, from whichever tag the file has; empty when there is none. */
export const exifIsoSpeed = (exif: ExifMap): string =>
  exif?.PhotographicSensitivity || exif?.ISOSpeedRatings || exif?.ISO || '';

/**
 * The focal length as listed: the 35 mm equivalent, else the lens's own (many JPEGs from phones
 * and other programs carry only that); empty when there is none.
 */
export const exifFocalLength = (exif: ExifMap): string => exif?.FocalLengthIn35mmFilm || exif?.FocalLength || '';

/** The ISO speed; 0 when there is none. */
export const getIso = (exif: ExifMap): number => parseInt(exifIsoSpeed(exif) || '0', 10) || 0;

/** The shot details shown beside a photo, ready to display; each empty when the file lacks it. */
export interface ShotDetails {
  shutter: string;
  /** With its "f/". */
  fNumber: string;
  iso: string;
  /** With its "mm". */
  focal: string;
  /** YYYY-MM-DD. */
  captureDate: string;
  /** HH:MM. */
  captureTime: string;
}

/** The shot details of a photo (Develop's info bar, Library cells and list, Culling). */
export function getShotDetails(exif: ExifMap): ShotDetails {
  const fNumber = exif?.FNumber ? String(exif.FNumber) : '';
  const focal = String(exifFocalLength(exif));
  const [date, time] = (exif?.DateTimeOriginal || '').split(' ');
  const [hours, minutes] = time ? time.split(':') : [];
  return {
    shutter: exif?.ExposureTime || '',
    fNumber: fNumber && !fNumber.toLowerCase().startsWith('f') ? `f/${fNumber}` : fNumber,
    iso: String(exifIsoSpeed(exif)),
    focal: focal && !focal.endsWith('mm') ? `${focal}mm` : focal,
    captureDate: date ? date.replace(/:/g, '-') : '',
    captureTime: time ? `${hours}:${minutes}` : '',
  };
}

/** Whether a photo has any shot detail worth a row (the time alone is not). */
export const hasShotDetails = (details: ShotDetails): boolean =>
  Boolean(details.iso || details.fNumber || details.shutter || details.focal || details.captureDate);
