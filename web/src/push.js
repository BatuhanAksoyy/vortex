// Web Push for the relay: what it takes to wake a phone that has closed the
// app. A message says only what kind of thing happened ("ask" or "done"),
// encrypted for the phone as RFC 8291 asks, so the push service learns
// nothing of it. No session, command or text of Vortex ever comes here.

const encoder = new TextEncoder();

/** The push services' hosts: the relay posts to an address a phone gave it, so it is checked. */
const HOSTS = ['fcm.googleapis.com', 'android.googleapis.com', 'updates.push.services.mozilla.com'];
const SUFFIXES = ['.push.apple.com', '.notify.windows.com'];

/** @param {string} text @returns {Uint8Array} */
export function fromBase64Url(text) {
  const padded = text.replace(/-/g, '+').replace(/_/g, '/').padEnd(Math.ceil(text.length / 4) * 4, '=');
  return Uint8Array.from(atob(padded), (char) => char.charCodeAt(0));
}

/** @param {Uint8Array} bytes */
export function toBase64Url(bytes) {
  let text = '';
  for (const byte of bytes) text += String.fromCharCode(byte);
  return btoa(text).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** @param {...Uint8Array} parts */
function join(...parts) {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

/**
 * Whether `value` is an address a push service gives: https, on one of the
 * known hosts, with no credentials or port.
 * @param {unknown} value
 */
export function isPushEndpoint(value) {
  if (typeof value !== 'string' || value.length > 2048) return false;
  let url;
  try {
    url = new URL(value);
  } catch {
    return false;
  }
  if (url.protocol !== 'https:' || url.username || url.password || url.port) return false;
  return HOSTS.includes(url.hostname) || SUFFIXES.some((suffix) => url.hostname.endsWith(suffix));
}

/**
 * HKDF (RFC 5869) with SHA-256, extract and expand in one.
 * @param {Uint8Array} salt @param {Uint8Array} secret @param {Uint8Array} info @param {number} bytes
 */
async function hkdf(salt, secret, info, bytes) {
  const key = await crypto.subtle.importKey('raw', secret, 'HKDF', false, ['deriveBits']);
  const bits = await crypto.subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt, info }, key, bytes * 8);
  return new Uint8Array(bits);
}

/**
 * The body of a push message, encrypted for one subscription (RFC 8291,
 * aes128gcm, one record).
 * @param {Uint8Array} plaintext
 * @param {{ p256dh: string, auth: string }} subscription  the phone's key and secret, base64url
 * @param {{ salt?: Uint8Array, sender?: CryptoKeyPair }} [fixed]  fixed only to test against the RFC's example
 */
export async function encrypt(plaintext, subscription, fixed = {}) {
  const receiver = fromBase64Url(subscription.p256dh);
  const auth = fromBase64Url(subscription.auth);
  const sender = fixed.sender ?? /** @type {CryptoKeyPair} */ (await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits']));
  const senderPublic = new Uint8Array(/** @type {ArrayBuffer} */ (await crypto.subtle.exportKey('raw', sender.publicKey)));
  const salt = fixed.salt ?? crypto.getRandomValues(new Uint8Array(16));
  const peer = await crypto.subtle.importKey('raw', receiver, { name: 'ECDH', namedCurve: 'P-256' }, false, []);
  // The standard's `public`; the Workers typings spell it `$public`, the runtime takes it as the standard does.
  const algorithm = /** @type {any} */ ({ name: 'ECDH', public: peer });
  const shared = new Uint8Array(await crypto.subtle.deriveBits(algorithm, sender.privateKey, 256));
  const keyInfo = join(encoder.encode('WebPush: info\0'), receiver, senderPublic);
  const secret = await hkdf(auth, shared, keyInfo, 32);
  const contentKey = await hkdf(salt, secret, encoder.encode('Content-Encoding: aes128gcm\0'), 16);
  const nonce = await hkdf(salt, secret, encoder.encode('Content-Encoding: nonce\0'), 12);
  const key = await crypto.subtle.importKey('raw', contentKey, 'AES-GCM', false, ['encrypt']);
  // The last (here the only) record ends in the delimiter 0x02.
  const record = join(plaintext, Uint8Array.of(2));
  const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce }, key, record));
  const size = new Uint8Array(4);
  new DataView(size.buffer).setUint32(0, 4096);
  return join(salt, size, Uint8Array.of(senderPublic.length), senderPublic, sealed);
}

/**
 * The relay's own key for signing (VAPID, RFC 8292): made once, kept by the
 * room, and told to the phone, which subscribes to what this key signs.
 * @returns {Promise<{ privateKey: JsonWebKey, publicKey: string }>}
 */
export async function newVapid() {
  const pair = /** @type {CryptoKeyPair} */ (await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign']));
  const publicKey = toBase64Url(new Uint8Array(/** @type {ArrayBuffer} */ (await crypto.subtle.exportKey('raw', pair.publicKey))));
  return { privateKey: /** @type {JsonWebKey} */ (await crypto.subtle.exportKey('jwk', pair.privateKey)), publicKey };
}

/**
 * The `Authorization` of a push to `endpoint`. The subject is the relay's own
 * address, so no person's name goes to a push service.
 * @param {{ privateKey: JsonWebKey, publicKey: string }} vapid
 * @param {string} endpoint
 * @param {string} subject  an https address
 * @param {number} now  seconds
 */
export async function authorization(vapid, endpoint, subject, now) {
  const part = (/** @type {object} */ value) => toBase64Url(encoder.encode(JSON.stringify(value)));
  const claims = { aud: new URL(endpoint).origin, exp: now + 12 * 3600, sub: subject };
  const unsigned = `${part({ typ: 'JWT', alg: 'ES256' })}.${part(claims)}`;
  const key = await crypto.subtle.importKey('jwk', vapid.privateKey, { name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign']);
  // WebCrypto signs as r||s, which is what a JWT carries.
  const signature = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, key, encoder.encode(unsigned)));
  return `vapid t=${unsigned}.${toBase64Url(signature)}, k=${vapid.publicKey}`;
}

/**
 * Sends `message` to a subscription.
 * @param {{ endpoint: string, p256dh: string, auth: string }} subscription
 * @param {{ privateKey: JsonWebKey, publicKey: string }} vapid
 * @param {{ kind: string }} message
 * @param {{ fetch: typeof fetch, now: number, subject: string }} how
 * @returns {Promise<number>} the push service's status
 */
export async function send(subscription, vapid, message, how) {
  const body = await encrypt(encoder.encode(JSON.stringify(message)), subscription);
  const response = await how.fetch(subscription.endpoint, {
    method: 'POST',
    headers: {
      Authorization: await authorization(vapid, subscription.endpoint, how.subject, how.now),
      'Content-Encoding': 'aes128gcm',
      'Content-Type': 'application/octet-stream',
      TTL: '600',
      Urgency: 'high',
    },
    body,
  });
  return response.status;
}

/**
 * A subscription as a browser's `PushSubscription.toJSON()` and the kinds the
 * phone wants, if it is one worth keeping.
 * @param {string} text
 * @returns {{ endpoint: string, p256dh: string, auth: string, kinds: string[] } | null}
 */
export function readSubscription(text) {
  try {
    const given = JSON.parse(text);
    const { endpoint, keys, kinds } = given ?? {};
    if (!isPushEndpoint(endpoint)) return null;
    if (fromBase64Url(String(keys?.p256dh)).length !== 65 || fromBase64Url(String(keys?.auth)).length !== 16) return null;
    if (!Array.isArray(kinds) || !kinds.every((kind) => ['ask', 'done'].includes(kind))) return null;
    return { endpoint, p256dh: keys.p256dh, auth: keys.auth, kinds: [...new Set(kinds)] };
  } catch {
    return null;
  }
}
