import assert from 'node:assert/strict';
import { test } from 'node:test';
import { splitBlocks } from '../public/state.js';
import { themeVars } from '../public/theme.js';

const look = {
  background: '#1f1f1f', surface: '#181818', text: '#CCCCCC', muted: '#9d9d9d', border: '#3c3c3c',
  accent: '#d97757', on_accent: '#ffffff', danger: '#f97066', success: '#4cc38a',
};

test('a theme from Vortex becomes style variables for both looks', () => {
  const vars = themeVars({ light: look, dark: look });
  assert.ok(vars);
  assert.equal(vars['--bg-dark'], '#1f1f1f');
  assert.equal(vars['--text-light'], '#cccccc', 'lower case');
  assert.equal(vars['--on-accent-light'], '#ffffff');
  assert.equal(Object.keys(vars).length, 18);
});

test('a color that is not plain hex refuses the whole theme', () => {
  for (const bad of ['red', '#fff', 'url(https://evil.example)', '#12345g', 'expression(1)', 5, null]) {
    assert.equal(themeVars({ light: look, dark: { ...look, accent: /** @type {any} */ (bad) } }), null, String(bad));
  }
  assert.equal(themeVars({ light: look }), null, 'a look is missing');
  assert.equal(themeVars({ light: { ...look, muted: undefined }, dark: look }), null);
});

test('code in a message is set apart, and an unclosed fence stays as typed', () => {
  assert.deepEqual(splitBlocks('Run this:\n```sh\nls -la\n```\nThen stop.'), [
    { code: false, text: 'Run this:' },
    { code: true, text: 'ls -la' },
    { code: false, text: 'Then stop.' },
  ]);
  assert.deepEqual(splitBlocks('half ```open'), [{ code: false, text: 'half ```open' }]);
  assert.deepEqual(splitBlocks('  '), []);
});
