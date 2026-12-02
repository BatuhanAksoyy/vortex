import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MAX_FILE, MAX_FILES, MAX_HELD, PIECE, goesAsIs, piecesOf, refusal, uploadId } from '../public/uploads.js';

const file = (/** @type {number} */ size, name = 'a.txt') => ({ name, type: 'text/plain', bytes: new Uint8Array(size) });

test('pieces are base64, each at most a piece, and make the file again', () => {
  const bytes = Uint8Array.from({ length: PIECE * 2 + 5 }, (_, i) => i % 251);
  const pieces = piecesOf(bytes);
  assert.equal(pieces.length, 3);
  const joined = Buffer.concat(pieces.map((piece) => Buffer.from(piece, 'base64')));
  assert.ok(pieces.every((piece) => Buffer.from(piece, 'base64').length <= PIECE));
  assert.deepEqual(new Uint8Array(joined), bytes);
  assert.deepEqual(piecesOf(new Uint8Array(0)), [''], 'an empty file is one empty piece');
});

test('a file over the limits is refused before it is sent', () => {
  assert.equal(refusal([], file(10)), null);
  assert.match(refusal([], file(MAX_FILE + 1)) ?? '', /most a file/);
  assert.match(refusal(Array.from({ length: MAX_FILES }, () => file(1)), file(1)) ?? '', /At most/);
  const near = [file(MAX_FILE), file(MAX_FILE)];
  assert.match(refusal(near, file(MAX_HELD - 2 * MAX_FILE + 1)) ?? '', /together/);
});

test('only a big picture, or one the agent is not shown, is drawn again', () => {
  assert.ok(goesAsIs({ type: 'application/pdf', size: MAX_FILE }));
  assert.ok(goesAsIs({ type: 'image/png', size: 1000 }));
  assert.ok(!goesAsIs({ type: 'image/jpeg', size: 4 * 1024 * 1024 }));
  assert.ok(!goesAsIs({ type: 'image/heic', size: 1000 }));
});

test('an upload id is one Vortex takes as a folder name', () => {
  const id = uploadId();
  assert.match(id, /^[A-Za-z0-9_-]{16}$/);
  assert.notEqual(id, uploadId());
});
