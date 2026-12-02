// Files the person attaches to a message on the phone: a picture made small
// enough to send, the limits Vortex holds them to, and the pieces they go in.
// Vortex checks every limit again; these only spare a wait for a refusal.

/** The most a file may be; Vortex refuses more. */
export const MAX_FILE = 10 * 1024 * 1024;
/** The most of all the files of one message. */
export const MAX_HELD = 25 * 1024 * 1024;
/** The most files a message takes. */
export const MAX_FILES = 10;
/** A piece's bytes before base64, as Vortex takes them: a frame stays under the relay's 256 KiB. */
export const PIECE = 96 * 1024;
/** A picture's longest side once made smaller; the agent sees no more than this anyway. */
const LONGEST_SIDE = 2048;
/** A picture of a kind Vortex shows the agent, and no bigger, is sent as it is. */
const SENT_AS_IS = 1.5 * 1024 * 1024;
const PICTURE_TYPES = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp']);

/** @typedef {{ name: string, type: string, bytes: Uint8Array }} Attached */

/**
 * Why `adding` cannot join `attached`, or null when it can.
 * @param {Attached[]} attached
 * @param {Attached} adding
 */
export function refusal(attached, adding) {
  if (attached.length >= MAX_FILES) return `At most ${MAX_FILES} files go with a message.`;
  if (adding.bytes.length > MAX_FILE) return `${adding.name} is over ${MAX_FILE / 1024 / 1024} MB, the most a file can be.`;
  const held = attached.reduce((sum, one) => sum + one.bytes.length, adding.bytes.length);
  if (held > MAX_HELD) return `The files of one message can be at most ${MAX_HELD / 1024 / 1024} MB together.`;
  return null;
}

/**
 * The base64 of each piece of `bytes`, in order.
 * @param {Uint8Array} bytes
 */
export function piecesOf(bytes) {
  /** @type {string[]} */
  const pieces = [];
  for (let at = 0; at < bytes.length || pieces.length === 0; at += PIECE) {
    pieces.push(toBase64(bytes.subarray(at, at + PIECE)));
  }
  return pieces;
}

/** @param {Uint8Array} bytes */
function toBase64(bytes) {
  let text = '';
  // In runs, as one call with every byte overflows the stack.
  for (let at = 0; at < bytes.length; at += 0x8000) {
    text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  }
  return btoa(text);
}

/** An id for an upload, which Vortex also names its folder with. */
export function uploadId() {
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  return toBase64(bytes).replace(/\+/g, '-').replace(/\//g, '_');
}

/**
 * Whether a file goes as it is: anything that is not a picture, and a
 * picture of a kind the agent is shown that is small already.
 * @param {{ type: string, size: number }} file
 */
export function goesAsIs(file) {
  if (!file.type.startsWith('image/')) return true;
  return PICTURE_TYPES.has(file.type) && file.size <= SENT_AS_IS;
}

/**
 * The file as it is sent. A big photo, or one of a kind the agent is not
 * shown (HEIC), is drawn again as a JPEG no bigger than the agent sees; one
 * the browser cannot draw goes as it is, as a file.
 * @param {File} file
 * @returns {Promise<Attached>}
 */
export async function prepare(file) {
  const asIs = async () => ({ name: file.name || 'file', type: file.type || 'application/octet-stream', bytes: new Uint8Array(await file.arrayBuffer()) });
  if (goesAsIs(file)) return asIs();
  try {
    const bitmap = await createImageBitmap(file);
    const scale = Math.min(1, LONGEST_SIDE / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(bitmap.width * scale);
    canvas.height = Math.round(bitmap.height * scale);
    canvas.getContext('2d')?.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    bitmap.close();
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.85));
    if (!(blob instanceof Blob)) return asIs();
    const name = `${(file.name || 'picture').replace(/\.[^.]*$/, '')}.jpg`;
    return { name, type: 'image/jpeg', bytes: new Uint8Array(await blob.arrayBuffer()) };
  } catch {
    return asIs();
  }
}
