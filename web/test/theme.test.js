import assert from 'node:assert/strict';
import { test } from 'node:test';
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
  assert.equal(Object.keys(vars).length, 18, 'nine colors for each look');
});

test('a color that is not plain hex refuses the whole theme', () => {
  for (const bad of ['red', '#fff', 'url(https://evil.example)', '#12345g', 'expression(1)', 5, null]) {
    assert.equal(themeVars({ light: look, dark: { ...look, accent: /** @type {any} */ (bad) } }), null, String(bad));
  }
  assert.equal(themeVars({ light: look }), null, 'a look is missing');
  assert.equal(themeVars({ light: { ...look, muted: undefined }, dark: look }), null);
});

test('the colors a newer app knows are used when sent and left to a fallback when not', () => {
  const sent = { ...look, fill: '#2B2B2B', field: '#4b4b4b' };
  const vars = themeVars({ light: sent, dark: sent });
  assert.equal(vars?.['--fill-dark'], '#2b2b2b');
  assert.equal(vars?.['--field-light'], '#4b4b4b');
  const older = themeVars({ light: look, dark: look });
  assert.equal(older?.['--fill-dark'], undefined, 'an older Vortex does not send them');
  const odd = themeVars({ light: { ...look, fill: 'url(x)' }, dark: look });
  assert.ok(odd, 'an odd optional color does not refuse the theme');
  assert.equal(odd['--fill-light'], undefined);
});
