// What the phone does in an invitation's room: asks to be let in, shows the
// six digits that Vortex shows too, and opens the pairing it is handed. It
// must agree with `vortex-remote`'s invite.rs; test/invite.test.js holds the
// vectors both read.

import { fromBase64Url, toBase64Url } from './channel.js';

const encoder = new TextEncoder();
export const NONCE_BYTES = 16;
const AEAD_NONCE_BYTES = 12;
const GRANT_INFO = 'vortex-remote v1 pair grant';
const CODE_INFO = 'vortex-remote v1 pair code';

/** A fresh value that binds what comes back to this request. */
export function newNonce() {
  return crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
}

/**
 * @param {Uint8Array<ArrayBuffer>} secret
 * @param {Uint8Array<ArrayBuffer>} nonce
 * @param {string} info
 */
async function base(secret, nonce, info) {
  const key = await crypto.subtle.importKey('raw', secret, 'HKDF', false, ['deriveBits', 'deriveKey']);
  return { key, params: { name: 'HKDF', hash: 'SHA-256', salt: nonce, info: encoder.encode(info) } };
}

/**
 * The six digits both screens show, "123 456".
 * @param {Uint8Array<ArrayBuffer>} secret  the invitation's key
 * @param {Uint8Array<ArrayBuffer>} nonce
 */
export async function pairCode(secret, nonce) {
  const { key, params } = await base(secret, nonce, CODE_INFO);
  const bits = new Uint8Array(await crypto.subtle.deriveBits(params, key, 32));
  const digits = new DataView(bits.buffer).getUint32(0) % 1_000_000;
  const text = String(digits).padStart(6, '0');
  return `${text.slice(0, 3)} ${text.slice(3)}`;
}

/**
 * The pairing in a grant. Only the phone whose claim carried `nonce` can
 * open it: someone who took its place in the room has the key, not the nonce.
 * @param {Uint8Array<ArrayBuffer>} secret  the invitation's key
 * @param {Uint8Array<ArrayBuffer>} nonce
 * @param {string} sealed
 * @returns {Promise<{ room: string, key: string }>}
 */
export async function openGrant(secret, nonce, sealed) {
  const bytes = fromBase64Url(sealed);
  if (bytes.length <= AEAD_NONCE_BYTES) throw new Error('the grant is too short');
  const { key, params } = await base(secret, nonce, GRANT_INFO);
  const aes = await crypto.subtle.deriveKey(params, key, { name: 'AES-GCM', length: 256 }, false, ['decrypt']);
  const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: bytes.slice(0, AEAD_NONCE_BYTES) }, aes, bytes.slice(AEAD_NONCE_BYTES));
  const handed = JSON.parse(new TextDecoder().decode(plain));
  if (typeof handed.room !== 'string' || typeof handed.key !== 'string') throw new Error('the grant is not a pairing');
  return { room: handed.room, key: handed.key };
}

/**
 * A name for this phone, as a hint to the person at the computer. It says
 * nothing a request could not say falsely, and carries nothing of the person.
 * @param {string} userAgent
 */
export function deviceName(userAgent) {
  if (/iPhone/i.test(userAgent)) return 'iPhone';
  if (/iPad/i.test(userAgent)) return 'iPad';
  if (/Android/i.test(userAgent)) return 'Android phone';
  return 'A phone';
}

/**
 * The frame's text for the request.
 * @param {string} name
 * @param {Uint8Array<ArrayBuffer>} nonce
 */
export function claimText(name, nonce) {
  return JSON.stringify({ type: 'pair_claim', name, nonce: toBase64Url(nonce) });
}
