const DRAG_PAYLOAD_PREFIX = 'thisisraw-library-transfer:';
// Marks a drag of photos: during a drag only the data's types can be read, so an album can refuse folders.
const FILES_DRAG_TYPE = 'application/x-thisisraw-files';

export type LibraryDragPayload = { kind: 'files'; paths: string[] } | { kind: 'folders'; paths: string[] };

export function writeLibraryDragPayload(dataTransfer: DataTransfer, payload: LibraryDragPayload) {
  dataTransfer.effectAllowed = 'copyMove';
  dataTransfer.setData('text/plain', `${DRAG_PAYLOAD_PREFIX}${JSON.stringify(payload)}`);
  if (payload.kind === 'files') dataTransfer.setData(FILES_DRAG_TYPE, '');
}

export function readLibraryDragPayload(dataTransfer: DataTransfer): LibraryDragPayload | null {
  try {
    const text = dataTransfer.getData('text/plain');
    if (!text.startsWith(DRAG_PAYLOAD_PREFIX)) return null;

    const payload: unknown = JSON.parse(text.slice(DRAG_PAYLOAD_PREFIX.length));
    if (
      typeof payload === 'object' &&
      payload !== null &&
      'kind' in payload &&
      'paths' in payload &&
      (payload.kind === 'files' || payload.kind === 'folders') &&
      Array.isArray(payload.paths) &&
      payload.paths.every((path) => typeof path === 'string')
    ) {
      return payload;
    }
  } catch {
    // Invalid or unrelated text drops are not library transfers.
  }
  return null;
}

export function mayContainLibraryDragPayload(dataTransfer: DataTransfer) {
  return Array.from(dataTransfer.types).includes('text/plain');
}

/** Whether a drag carries library photos (not folders), readable while it is still over a target. */
export function isLibraryFilesDrag(dataTransfer: DataTransfer) {
  return Array.from(dataTransfer.types).includes(FILES_DRAG_TYPE);
}
