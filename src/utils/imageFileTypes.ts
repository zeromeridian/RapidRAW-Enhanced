import { ImageFile, ImageFileType } from '../components/ui/AppProperties';
import { getFileExtension } from './imageGrouping';

const JPEG_EXTENSIONS = new Set(['jpg', 'jpeg']);
const HEIF_EXTENSIONS = new Set(['heic', 'heif', 'hif']);
const TIFF_EXTENSIONS = new Set(['tif', 'tiff']);

/**
 * The file type the Library's filters sort an image under; null for a format without one. A DNG is DNG, not RAW, as
 * in Lightroom Classic.
 */
export function getImageFileType(image: ImageFile): ImageFileType | null {
  const extension = getFileExtension(image.path);
  if (image.is_raw) return extension === 'dng' ? ImageFileType.Dng : ImageFileType.Raw;
  if (JPEG_EXTENSIONS.has(extension)) return ImageFileType.Jpeg;
  if (HEIF_EXTENSIONS.has(extension)) return ImageFileType.Heif;
  if (TIFF_EXTENSIONS.has(extension)) return ImageFileType.Tiff;
  return null;
}
