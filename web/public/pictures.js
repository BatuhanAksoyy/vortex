// Pictures of a chat's rows. The phone is told of them with the row, asks for
// the bytes when a row is on screen, and gets them in pieces; they are kept
// as blobs so a picture is not asked for twice, and let go of when the chat
// is left.

/** The most the desktop sends of one picture; a bigger one stays there. */
export const MAX_PICTURE = 3 * 1024 * 1024;
/** Asked for at once, so a screenful of pictures does not make a queue in the relay. */
const AT_ONCE = 2;

/**
 * @typedef {{ state: 'idle' | 'loading' | 'ready' | 'missing', url?: string, blob?: Blob, parts: (Uint8Array | undefined)[] }} Held
 * @typedef {{ type: 'picture', session: string, entry: number, index: number, media_type: string, part: number, parts: number, data: string }} Piece
 */

/** @param {string} session @param {number} entry @param {number} index */
export const keyOf = (session, entry, index) => `${session}/${entry}/${index}`;

/** @param {string} text base64 */
function bytesOf(text) {
  return Uint8Array.from(atob(text), (char) => char.charCodeAt(0));
}

/**
 * The picture a set of pieces makes, once all are there.
 * @param {(Uint8Array | undefined)[]} parts
 * @param {string} mediaType
 * @returns {Blob | null}
 */
export function assemble(parts, mediaType) {
  // A plain loop: `some` does not visit the holes of an array that is still filling.
  if (parts.length === 0) return null;
  for (let at = 0; at < parts.length; at++) if (parts[at] === undefined) return null;
  return new Blob(/** @type {BlobPart[]} */ (/** @type {unknown} */ (parts)), { type: mediaType });
}

export class Pictures {
  /**
   * @param {(message: object) => void} send
   * @param {(key: string) => void} changed  a picture's state changed
   */
  constructor(send, changed) {
    this.send = send;
    this.changed = changed;
    /** @type {Map<string, Held>} */
    this.held = new Map();
    /** @type {string[][]} */
    this.queue = [];
    this.loading = 0;
  }

  /** @param {string} key */
  get(key) {
    return this.held.get(key);
  }

  /**
   * Asks for a picture unless it is there or on its way.
   * @param {string} session @param {number} entry @param {number} index
   * @param {number} bytes
   */
  want(session, entry, index, bytes) {
    const key = keyOf(session, entry, index);
    const have = this.held.get(key);
    if (have && have.state !== 'idle') return;
    if (bytes > MAX_PICTURE) {
      this.held.set(key, { state: 'missing', parts: [] });
      this.changed(key);
      return;
    }
    this.held.set(key, { state: 'loading', parts: [] });
    this.queue.push([session, String(entry), String(index)]);
    this.changed(key);
    this.pump();
  }

  /** Lets a missing picture be asked for again. */
  /** @param {string} key */
  retry(key) {
    if (this.held.get(key)?.state === 'missing') this.held.delete(key);
  }

  pump() {
    while (this.loading < AT_ONCE && this.queue.length > 0) {
      const next = this.queue.shift();
      if (!next) break;
      this.loading += 1;
      this.send({ type: 'picture', session: next[0], entry: Number(next[1]), index: Number(next[2]) });
    }
  }

  /** @param {Piece} piece */
  receive(piece) {
    const key = keyOf(piece.session, piece.entry, piece.index);
    const have = this.held.get(key);
    if (!have || have.state !== 'loading' || !Number.isInteger(piece.parts) || piece.parts < 1 || piece.parts > 64) return;
    if (!Number.isInteger(piece.part) || piece.part < 0 || piece.part >= piece.parts) return;
    try {
      have.parts.length = piece.parts;
      have.parts[piece.part] = bytesOf(piece.data);
    } catch {
      this.fail(piece.session, piece.entry, piece.index);
      return;
    }
    const blob = assemble(have.parts, piece.media_type);
    if (!blob) return;
    have.state = 'ready';
    have.url = URL.createObjectURL(blob);
    have.blob = blob;
    have.parts = [];
    this.loading = Math.max(0, this.loading - 1);
    this.changed(key);
    this.pump();
  }

  /** @param {string} session @param {number} entry @param {number} index */
  fail(session, entry, index) {
    const key = keyOf(session, entry, index);
    const have = this.held.get(key);
    if (have?.state === 'loading') this.loading = Math.max(0, this.loading - 1);
    this.held.set(key, { state: 'missing', parts: [] });
    this.changed(key);
    this.pump();
  }

  /** Lets go of every picture, as when a chat is left or the phone unpaired. */
  clear() {
    for (const held of this.held.values()) if (held.url) URL.revokeObjectURL(held.url);
    this.held.clear();
    this.queue = [];
    this.loading = 0;
  }
}
