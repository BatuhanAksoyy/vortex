import assert from 'node:assert/strict';
import { test } from 'node:test';
import { authorization, encrypt, fromBase64Url, isPushEndpoint, newVapid, readSubscription, send, toBase64Url } from '../src/push.js';

// RFC 8291, section 5 and appendix A.
const RFC = {
  plaintext: 'When I grow up, I want to be a watermelon',
  auth: 'BTBZMqHH6r4Tts7J_aSIgg',
  receiver: 'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4',
  senderPrivate: 'yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw',
  senderPublic: 'BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8',
  salt: 'DGv6ra1nlYgDCS1FRnbzlw',
  body:
    'DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml' +
    'mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT' +
    'pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN',
};

async function rfcSender() {
  const point = fromBase64Url(RFC.senderPublic);
  const jwk = { kty: 'EC', crv: 'P-256', x: toBase64Url(point.slice(1, 33)), y: toBase64Url(point.slice(33)), ext: true };
  const privateKey = await crypto.subtle.importKey('jwk', { ...jwk, d: RFC.senderPrivate }, { name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveBits']);
  const publicKey = await crypto.subtle.importKey('jwk', jwk, { name: 'ECDH', namedCurve: 'P-256' }, true, []);
  return { privateKey, publicKey };
}

test('a message is encrypted as the example of RFC 8291 is', async () => {
  const body = await encrypt(new TextEncoder().encode(RFC.plaintext), { p256dh: RFC.receiver, auth: RFC.auth }, {
    salt: fromBase64Url(RFC.salt),
    sender: await rfcSender(),
  });
  assert.equal(toBase64Url(body), RFC.body);
});

test('the phone can read what is sent, and each message has its own salt and key', async () => {
  const pair = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits']);
  const auth = crypto.getRandomValues(new Uint8Array(16));
  const subscription = {
    p256dh: toBase64Url(new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey))),
    auth: toBase64Url(auth),
  };
  const [one, two] = await Promise.all([1, 2].map(() => encrypt(new TextEncoder().encode('{"kind":"ask"}'), subscription)));
  assert.notDeepEqual(one, two);
  // Reading it back as a phone does, from the header the body starts with.
  const salt = one.slice(0, 16);
  const sender = one.slice(21, 21 + one[20]);
  const peer = await crypto.subtle.importKey('raw', sender, { name: 'ECDH', namedCurve: 'P-256' }, false, []);
  const shared = new Uint8Array(await crypto.subtle.deriveBits({ name: 'ECDH', public: peer }, pair.privateKey, 256));
  const hkdf = async (/** @type {Uint8Array} */ s, /** @type {Uint8Array} */ ikm, /** @type {Uint8Array} */ info, /** @type {number} */ n) =>
    new Uint8Array(await crypto.subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt: s, info }, await crypto.subtle.importKey('raw', ikm, 'HKDF', false, ['deriveBits']), n * 8));
  const text = (/** @type {string} */ t) => new TextEncoder().encode(t);
  const receiver = fromBase64Url(subscription.p256dh);
  const info = new Uint8Array([...text('WebPush: info\0'), ...receiver, ...sender]);
  const secret = await hkdf(auth, shared, info, 32);
  const key = await crypto.subtle.importKey('raw', await hkdf(salt, secret, text('Content-Encoding: aes128gcm\0'), 16), 'AES-GCM', false, ['decrypt']);
  const iv = await hkdf(salt, secret, text('Content-Encoding: nonce\0'), 12);
  const plain = new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv }, key, one.slice(21 + one[20])));
  assert.equal(new TextDecoder().decode(plain.slice(0, -1)), '{"kind":"ask"}');
  assert.equal(plain.at(-1), 2);
});

test('the signature of a push verifies with the key the phone is told', async () => {
  const vapid = await newVapid();
  const header = await authorization(vapid, 'https://fcm.googleapis.com/fcm/send/abc', 'https://relay.example', 1_000_000);
  const match = /^vapid t=([\w-]+)\.([\w-]+)\.([\w-]+), k=([\w-]+)$/.exec(header);
  assert.ok(match, header);
  const [, head, claims, signature, key] = match;
  assert.equal(key, vapid.publicKey);
  assert.equal(fromBase64Url(key).length, 65);
  assert.equal(fromBase64Url(signature ?? '').length, 64, 'r and s, not DER');
  assert.deepEqual(JSON.parse(new TextDecoder().decode(fromBase64Url(claims ?? ''))), {
    aud: 'https://fcm.googleapis.com',
    exp: 1_000_000 + 12 * 3600,
    sub: 'https://relay.example',
  });
  const verify = await crypto.subtle.importKey('raw', fromBase64Url(key), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
  const ok = await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, verify, fromBase64Url(signature ?? ''), new TextEncoder().encode(`${head}.${claims}`));
  assert.ok(ok);
});

test('only the addresses of push services are posted to', () => {
  for (const good of [
    'https://fcm.googleapis.com/fcm/send/abc',
    'https://updates.push.services.mozilla.com/wpush/v2/abc',
    'https://web.push.apple.com/QAbc',
    'https://wns2-par02p.notify.windows.com/w/?token=abc',
  ]) assert.ok(isPushEndpoint(good), good);
  for (const bad of [
    'http://fcm.googleapis.com/x',
    'https://fcm.googleapis.com.evil.example/x',
    'https://evil.example/web.push.apple.com',
    'https://user:pw@fcm.googleapis.com/x',
    'https://fcm.googleapis.com:8443/x',
    'https://push.apple.com.evil.example/x',
    'https://169.254.169.254/',
    'https://localhost/',
    'javascript:alert(1)',
    42,
    undefined,
    `https://fcm.googleapis.com/${'a'.repeat(3000)}`,
  ]) assert.ok(!isPushEndpoint(bad), String(bad));
});

test('a push is posted with the headers a push service needs and its status comes back', async () => {
  const vapid = await newVapid();
  const pair = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits']);
  const subscription = {
    endpoint: 'https://fcm.googleapis.com/fcm/send/abc',
    p256dh: toBase64Url(new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey))),
    auth: toBase64Url(crypto.getRandomValues(new Uint8Array(16))),
  };
  /** @type {{ url: string, init: RequestInit }[]} */
  const calls = [];
  const status = await send(subscription, vapid, { kind: 'done' }, {
    now: 1000,
    subject: 'https://relay.example',
    fetch: async (url, init) => {
      calls.push({ url: String(url), init: init ?? {} });
      return new Response(null, { status: 410 });
    },
  });
  assert.equal(status, 410);
  assert.equal(calls[0]?.url, subscription.endpoint);
  const headers = /** @type {Record<string, string>} */ (calls[0]?.init.headers);
  assert.equal(headers['Content-Encoding'], 'aes128gcm');
  assert.match(headers.Authorization ?? '', /^vapid t=/);
  assert.ok(headers.TTL);
});

test('a subscription is kept only when it is a push service\'s and its keys are the right size', async () => {
  const keys = {
    p256dh: toBase64Url(crypto.getRandomValues(new Uint8Array(65))),
    auth: toBase64Url(crypto.getRandomValues(new Uint8Array(16))),
  };
  const good = { endpoint: 'https://fcm.googleapis.com/fcm/send/abc', keys, kinds: ['ask', 'done', 'ask'] };
  assert.deepEqual(readSubscription(JSON.stringify(good)), { endpoint: good.endpoint, ...keys, kinds: ['ask', 'done'] });
  for (const bad of [
    { ...good, endpoint: 'https://evil.example/x' },
    { ...good, keys: { ...keys, auth: 'short' } },
    { ...good, keys: { ...keys, p256dh: keys.auth } },
    { ...good, kinds: ['ask', 'everything'] },
    { ...good, kinds: 'ask' },
    { endpoint: good.endpoint },
  ]) assert.equal(readSubscription(JSON.stringify(bad)), null, JSON.stringify(bad).slice(0, 80));
  assert.equal(readSubscription('not json'), null);
  assert.equal(readSubscription('null'), null);
});
