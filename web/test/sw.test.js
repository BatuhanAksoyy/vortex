import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

// What the service worker keeps for offline use must be what the app is made of.
test('the offline list names every file of the app, and only those', () => {
  const source = readFileSync(new URL('../public/sw.js', import.meta.url), 'utf8');
  const listed = [...source.slice(source.indexOf('const FILES'), source.indexOf('];')).matchAll(/'(\/[^']*)'/g)].map((m) => m[1]);
  // `/` is index.html; the worker itself is not kept by itself.
  const present = readdirSync(new URL('../public/', import.meta.url)).filter((name) => name !== 'sw.js' && name !== 'index.html');
  const expected = new Set(['/', ...present.map((name) => `/${name}`)]);
  assert.deepEqual(new Set(listed), expected);
});
