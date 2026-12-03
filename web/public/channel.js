// The phone's end of the encrypted channel. It must agree byte for byte with
// `vortex-remote`'s channel.rs; test/client.test.js holds a frame both read.

const PREFIX_BYTES = 4;
const COUNTER_BYTES = 8;
const RUNS_KEPT = 32;
const info = new TextEncoder();
const DESKTOP_TO_PHONE = 'vortex-remote v1 desktop->phone';
const PHONE_TO_DESKTOP = 'vortex-remote v1 phone->desktop';
// An invitation's room has labels of its own, so its key opens nothing of a pairing's.
const INVITE_DESKTOP_TO_PHONE = 'vortex-remote v1 pair desktop->phone';
const INVITE_PHONE_TO_DESKTOP = 'vortex-remote v1 pair phone->desktop';

/** @param {Uint8Array} bytes */
export function toBase64Url(bytes) {
  return btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
}

/** @param {string} text @returns {Uint8Array<ArrayBuffer>} */
export function fromBase64Url(text) {
  const base64 = text.replaceAll('-', '+').replaceAll('_', '/');
  const raw = atob(base64 + '='.repeat((4 - (base64.length % 4)) % 4));
  return Uint8Array.from(raw, (c) => c.charCodeAt(0));
}

/**
 * @param {Uint8Array<ArrayBuffer>} secret
 * @param {string} label
 */
async function derive(secret, label) {
  const base = await crypto.subtle.importKey('raw', secret, 'HKDF', false, ['deriveKey']);
  return crypto.subtle.deriveKey(
    { name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(32), info: info.encode(label) },
    base,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt'],
  );
}

/** @param {Uint8Array} prefix @param {bigint} counter */
function nonce(prefix, counter) {
  const bytes = new Uint8Array(12);
  bytes.set(prefix);
  new DataView(bytes.buffer).setBigUint64(PREFIX_BYTES, counter);
  return bytes;
}

export class Channel {
  /**
   * @param {CryptoKey} sending
   * @param {CryptoKey} receiving
   * @param {Uint8Array<ArrayBuffer>} prefix
   */
  constructor(sending, receiving, prefix) {
    this.sending = sending;
    this.receiving = receiving;
    this.prefix = prefix;
    this.next = 0n;
    /** For each run of the other end heard, its last counter; oldest first. @type {[string, bigint][]} */
    this.seen = [];
  }

  /**
   * @param {Uint8Array<ArrayBuffer>} secret  the pairing's 32 bytes
   * @param {'desktop' | 'phone'} side
   * @param {Uint8Array<ArrayBuffer>} [prefix]  random unless a test fixes it
   * @param {boolean} [invite]  the channel of an invitation's room, not of a pairing's
   */
  static async create(secret, side, prefix = crypto.getRandomValues(new Uint8Array(PREFIX_BYTES)), invite = false) {
    const [toPhone, toDesktop] = invite
      ? [INVITE_DESKTOP_TO_PHONE, INVITE_PHONE_TO_DESKTOP]
      : [DESKTOP_TO_PHONE, PHONE_TO_DESKTOP];
    const [mine, theirs] = side === 'desktop' ? [toPhone, toDesktop] : [toDesktop, toPhone];
    return new Channel(await derive(secret, mine), await derive(secret, theirs), prefix);
  }

  /** @param {Uint8Array<ArrayBuffer>} plain @returns {Promise<Uint8Array<ArrayBuffer>>} */
  async seal(plain) {
    const counter = this.next++;
    const sealed = await crypto.subtle.encrypt(
      { name: 'AES-GCM', iv: nonce(this.prefix, counter) },
      this.sending,
      plain,
    );
    const frame = new Uint8Array(PREFIX_BYTES + COUNTER_BYTES + sealed.byteLength);
    frame.set(this.prefix);
    new DataView(frame.buffer).setBigUint64(PREFIX_BYTES, counter);
    frame.set(new Uint8Array(sealed), PREFIX_BYTES + COUNTER_BYTES);
    return frame;
  }

  /** @param {Uint8Array<ArrayBuffer>} frame @returns {Promise<Uint8Array<ArrayBuffer>>} */
  async open(frame) {
    if (frame.length < PREFIX_BYTES + COUNTER_BYTES) throw new Error('the frame is too short');
    const prefix = frame.slice(0, PREFIX_BYTES);
    const counter = new DataView(frame.buffer, frame.byteOffset).getBigUint64(PREFIX_BYTES);
    const run = prefix.join(',');
    const known = this.seen.findIndex(([seen]) => seen === run);
    if (known >= 0 && counter <= this.seen[known][1]) throw new Error('the frame was seen before');
    const plain = await crypto.subtle.decrypt(
      { name: 'AES-GCM', iv: nonce(prefix, counter) },
      this.receiving,
      frame.slice(PREFIX_BYTES + COUNTER_BYTES),
    );
    if (known >= 0) {
      this.seen[known][1] = counter;
    } else {
      if (this.seen.length === RUNS_KEPT) this.seen.shift();
      this.seen.push([run, counter]);
    }
    return new Uint8Array(plain);
  }
}
