import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Channel, fromBase64Url, toBase64Url } from '../public/channel.js';
import { claimText, deviceName, openGrant, pairCode } from '../public/invite.js';
import { INVITE_WAIT, parseFragment, parseInvite, readPairingInput } from '../public/state.js';

const hex = (/** @type {Uint8Array} */ bytes) => [...bytes].map((byte) => byte.toString(16).padStart(2, '0')).join('');
const secret = Uint8Array.from({ length: 32 }, (_, i) => i);

// The same vectors invite.rs holds: the two ends must agree on the bytes.
test('the comparison code has the digits Vortex shows', async () => {
  assert.equal(await pairCode(secret, new Uint8Array(16).fill(1)), '858 797');
  assert.notEqual(await pairCode(secret, new Uint8Array(16).fill(2)), '858 797');
});

test('an invitation frame has the bytes Vortex seals, and no pairing frame opens it', async () => {
  const frame = '010203040000000000000000cda2e94e1c160b9fc92b7953d50eeef264b2b204ef';
  const desktop = await Channel.create(secret, 'desktop', new Uint8Array([1, 2, 3, 4]), true);
  assert.equal(hex(await desktop.seal(new TextEncoder().encode('hello'))), frame);
  const phone = await Channel.create(secret, 'phone', undefined, true);
  const bytes = Uint8Array.from(frame.match(/../g) ?? [], (pair) => parseInt(pair, 16));
  assert.equal(new TextDecoder().decode(await phone.open(bytes)), 'hello');
  const pairingPhone = await Channel.create(secret, 'phone');
  await assert.rejects(pairingPhone.open(bytes), 'the same secret, other labels');
});

test('a grant Vortex sealed opens with the nonce of the request, and not with another', async () => {
  const sealed =
    'c_RTztz7cv7zsknNU3fbrcYxf9Hn2F1DwrjdEBouhC0QeLlcX9lePSWxdHSW4tlYVFKOP82b14lRmXC7sUM9TxWSA2abmTLAkgTjpgqUg9zn4im77ouNvCpd2oId95fs4ucjYslmfvD7e_eddlN9ScQ';
  const opened = await openGrant(secret, new Uint8Array(16).fill(1), sealed);
  assert.deepEqual(opened, { room: toBase64Url(new Uint8Array(16).fill(3)), key: toBase64Url(new Uint8Array(32).fill(4)) });
  await assert.rejects(openGrant(secret, new Uint8Array(16).fill(2), sealed), 'someone who has the key but not the nonce');
  await assert.rejects(openGrant(secret, new Uint8Array(16).fill(1), 'AAAA'));
});

test('an invitation is read from its link and from nothing a pairing reads', () => {
  const room = 'A'.repeat(22);
  const key = 'B'.repeat(43);
  assert.deepEqual(parseInvite(`#v=2&i=${room}&k=${key}`), { room, key });
  assert.equal(parseInvite(`#v=1&room=${room}&key=${key}`), null);
  assert.equal(parseFragment(`#v=2&i=${room}&k=${key}`), null, 'a pairing is not what an invitation carries');
  assert.equal(parseInvite(`#v=2&i=short&k=${key}`), null);
  assert.deepEqual(readPairingInput(`https://r.dev/#v=2&i=${room}&k=${key}`, 'https://r.dev'), { invite: { room, key } });
  assert.equal(fromBase64Url(toBase64Url(secret)).length, 32);
});

test('the request says who asks in a few words, and the wait outlasts the invitation', () => {
  assert.equal(deviceName('Mozilla/5.0 (iPhone; CPU iPhone OS 17_0)'), 'iPhone');
  assert.equal(deviceName('Mozilla/5.0 (Linux; Android 14; Pixel 8)'), 'Android phone');
  assert.equal(deviceName('Mozilla/5.0 (Macintosh)'), 'A phone');
  const claim = JSON.parse(claimText('iPhone', new Uint8Array(16)));
  assert.deepEqual(claim, { type: 'pair_claim', name: 'iPhone', nonce: 'AAAAAAAAAAAAAAAAAAAAAA' });
  assert.ok(INVITE_WAIT > 5 * 60 * 1000);
});
