import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Channel, fromBase64Url } from '../public/channel.js';

const secret = Uint8Array.from({ length: 32 }, (_, i) => i);
const text = new TextEncoder();
/** @param {string} hex */
const bytes = (hex) => Uint8Array.from(hex.match(/../g) ?? [], (h) => parseInt(h, 16));
/** @param {Uint8Array} data */
const hex = (data) => Buffer.from(data).toString('hex');

// The frame vortex-remote's channel.rs produces for the same key, prefix and text.
const VECTOR = '010203040000000000000000cc33bc1508c6349d11bfee148f4b2a7dbf7defbd7d';

test('a desktop frame made in Rust opens, and the same frame is made here', async () => {
  const phone = await Channel.create(secret, 'phone');
  assert.deepEqual(await phone.open(bytes(VECTOR)), text.encode('hello'));
  const desktop = await Channel.create(secret, 'desktop', Uint8Array.from([1, 2, 3, 4]));
  assert.equal(hex(await desktop.seal(text.encode('hello'))), VECTOR);
});

test('a frame is not taken twice, nor an older one after a later one', async () => {
  const desktop = await Channel.create(secret, 'desktop');
  const phone = await Channel.create(secret, 'phone');
  const first = await desktop.seal(text.encode('a'));
  const second = await desktop.seal(text.encode('b'));
  await phone.open(second);
  await assert.rejects(phone.open(first));
  await assert.rejects(phone.open(second));
});

test('a restarted desktop is heard again, its old frames are not, and strangers never', async () => {
  const phone = await Channel.create(secret, 'phone');
  const old = await (await Channel.create(secret, 'desktop')).seal(text.encode('one'));
  await phone.open(old);
  const fresh = await (await Channel.create(secret, 'desktop')).seal(text.encode('two'));
  assert.deepEqual(await phone.open(fresh), text.encode('two'));
  await assert.rejects(phone.open(old));
  const stranger = await Channel.create(new Uint8Array(32), 'desktop');
  await assert.rejects(phone.open(await stranger.seal(text.encode('x'))));
  await assert.rejects(phone.open(new Uint8Array(3)));
});

test('a phone frame cannot be read by a phone', async () => {
  const phone = await Channel.create(secret, 'phone');
  const other = await Channel.create(secret, 'phone');
  await assert.rejects(other.open(await phone.seal(text.encode('x'))));
});

test('base64url is read without padding', () => {
  assert.deepEqual(fromBase64Url('AQEBAQEBAQEBAQEBAQEBAQ'), new Uint8Array(16).fill(1));
});
