import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MAX_PICTURE, Pictures, assemble, keyOf } from '../public/pictures.js';

const b64 = (/** @type {number[]} */ bytes) => Buffer.from(bytes).toString('base64');
const piece = (/** @type {number} */ part, /** @type {number} */ parts, /** @type {number[]} */ bytes) => ({
  type: /** @type {const} */ ('picture'), session: 'c1', entry: 4, index: 0, media_type: 'image/png', part, parts, data: b64(bytes),
});

test('a picture is made once all its pieces are there, in the order of the pieces', async () => {
  const parts = [Uint8Array.of(1, 2), undefined, Uint8Array.of(5)];
  assert.equal(assemble(parts, 'image/png'), null);
  parts[1] = Uint8Array.of(3, 4);
  const blob = assemble(parts, 'image/png');
  assert.deepEqual([...new Uint8Array(await blob.arrayBuffer())], [1, 2, 3, 4, 5]);
  assert.equal(blob.type, 'image/png');
});

test('pieces that come out of order make the picture, which is asked for once', () => {
  /** @type {object[]} */
  const sent = [];
  /** @type {string[]} */
  const changed = [];
  URL.createObjectURL = () => 'blob:x';
  const pictures = new Pictures((m) => sent.push(m), (k) => changed.push(k));
  pictures.want('c1', 4, 0, 10);
  pictures.want('c1', 4, 0, 10);
  assert.deepEqual(sent, [{ type: 'picture', session: 'c1', entry: 4, index: 0 }]);
  pictures.receive(piece(1, 2, [3, 4]));
  assert.equal(pictures.get(keyOf('c1', 4, 0))?.state, 'loading');
  pictures.receive(piece(0, 2, [1, 2]));
  assert.equal(pictures.get(keyOf('c1', 4, 0))?.state, 'ready');
  assert.equal(pictures.get(keyOf('c1', 4, 0))?.url, 'blob:x');
  pictures.want('c1', 4, 0, 10);
  assert.equal(sent.length, 1, 'a picture that is there is not asked for again');
});

test('two at a time are asked for, and the next when one has come', () => {
  /** @type {any[]} */
  const sent = [];
  URL.createObjectURL = () => 'blob:x';
  const pictures = new Pictures((m) => sent.push(m), () => undefined);
  for (let entry = 1; entry <= 4; entry++) pictures.want('c1', entry, 0, 10);
  assert.equal(sent.length, 2);
  pictures.receive({ ...piece(0, 1, [1]), entry: 1 });
  assert.deepEqual(sent.map((m) => m.entry), [1, 2, 3]);
  pictures.fail('c1', 2, 0);
  assert.deepEqual(sent.map((m) => m.entry), [1, 2, 3, 4]);
  assert.equal(pictures.get(keyOf('c1', 2, 0))?.state, 'missing');
});

test('a picture too big, or a piece that makes no sense, is not asked for or kept', () => {
  /** @type {object[]} */
  const sent = [];
  const pictures = new Pictures((m) => sent.push(m), () => undefined);
  pictures.want('c1', 1, 0, MAX_PICTURE + 1);
  assert.deepEqual(sent, []);
  assert.equal(pictures.get(keyOf('c1', 1, 0))?.state, 'missing');
  pictures.want('c1', 2, 0, 5);
  pictures.receive({ ...piece(0, 1, [1]), entry: 2, parts: 100000 });
  pictures.receive({ ...piece(5, 2, [1]), entry: 2 });
  assert.equal(pictures.get(keyOf('c1', 2, 0))?.state, 'loading');
  pictures.receive({ ...piece(0, 1, [1]), entry: 99 });
  assert.equal(pictures.get(keyOf('c1', 99, 0)), undefined, 'a picture nobody asked for');
});

test('clearing lets go of every picture', () => {
  /** @type {string[]} */
  const revoked = [];
  URL.createObjectURL = () => 'blob:one';
  URL.revokeObjectURL = (url) => revoked.push(url);
  const pictures = new Pictures(() => undefined, () => undefined);
  pictures.want('c1', 4, 0, 1);
  pictures.receive(piece(0, 1, [1]));
  pictures.clear();
  assert.deepEqual(revoked, ['blob:one']);
  assert.equal(pictures.get(keyOf('c1', 4, 0)), undefined);
});
