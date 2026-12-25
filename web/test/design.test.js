// The rules of DESIGN_GUIDELINES.md that a machine can check.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';

const publicDir = new URL('../public/', import.meta.url);
const read = (/** @type {string} */ name) => readFileSync(new URL(name, publicDir), 'utf8');
// jsqr.js is a third party's, copied as it came.
const scripts = readdirSync(publicDir).filter((name) => name.endsWith('.js') && name !== 'sw.js' && name !== 'jsqr.js');

test('a colour is written once, in the style sheet\'s token block', () => {
  const css = read('style.css');
  const outside = css.replace(/\/\* tokens:start \*\/[\s\S]*?\/\* tokens:end \*\//, '');
  const found = outside.match(/#[0-9a-fA-F]{3,8}\b/g);
  assert.equal(found, null, `literal colours outside the tokens: ${found}`);
  assert.ok(!/\brgba?\(|\bhsla?\(/.test(outside), 'rgb() or hsl() outside the tokens');
});

test('nothing from Vortex can be made into markup', () => {
  for (const name of scripts) {
    const source = read(name);
    assert.ok(!/innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function/.test(source), name);
  }
});

test('every button has a type, and an icon-only one has a name', () => {
  const html = read('index.html');
  for (const [tag] of html.matchAll(/<button\b[^>]*>/g)) {
    assert.match(tag, /\btype="(button|submit)"/, tag);
  }
  for (const match of html.matchAll(/<button\b([^>]*)>([\s\S]*?)<\/button>/g)) {
    const [, attributes, inside] = match;
    const text = inside.replace(/<svg[\s\S]*?<\/svg>/g, '').replace(/<[^>]*>/g, '').trim();
    if (text === '') assert.match(attributes, /aria-label="[^"]+"/, `a button without text: ${attributes}`);
  }
  // Buttons made by script come from one place, which sets the type.
  const views = read('views.js');
  assert.ok(!/make\('button'/.test(views.replace(/export function button[\s\S]*?\n}\n/, '')), 'make a button with button()');
});

test('the type of a text field is at least 16 px, or iOS zooms on focus', () => {
  const css = read('style.css');
  const rule = css.match(/\ntextarea \{[\s\S]*?\n\}/)?.[0] ?? '';
  assert.match(rule, /font-size:\s*1rem/);
});

test('no text is smaller than 12 px, and what failed is written in the ink that reads', () => {
  const css = read('style.css');
  for (const [, size] of css.matchAll(/font(?:-size)?:[^;{}]*?(\d*\.?\d+)rem/g)) assert.ok(Number(size) >= 0.75, `${size}rem`);
  assert.ok(!/[^-]color: var\(--(danger|success|accent)\)/.test(css.replace(/background-color:[^;]*;/g, '').replace(/\.(icon|glyph)[^{}]*\{[^}]*\}/g, '')), 'a word in a colour made for fills');
});

test('the icons in use are in the sprite', () => {
  const sprite = read('icons.svg');
  const used = new Set();
  for (const name of ['index.html', 'views.js', 'pages.js', 'git.js', 'app.js']) {
    for (const [, id] of read(name).matchAll(/icons\.svg#([a-z-]+)/g)) used.add(id);
    for (const [, id] of read(name).matchAll(/icon\('([a-z-]+)'\)/g)) used.add(id);
  }
  for (const id of used) assert.ok(sprite.includes(`id="${id}"`), `icon ${id}`);
  assert.ok(sprite.includes('Lucide'), 'the licence notice stays with the icons');
});

// Hallmark's Floor (github.com/nutlope/hallmark), the parts a machine can see: no label in tracked capitals, and
// words are separate elements the style spaces, never one string joined by a middle dot.
test('no label is set in capitals or tracked', () => {
  const css = read('style.css');
  assert.ok(!/text-transform:\s*uppercase|font-variant(-caps)?:\s*small-caps|letter-spacing/.test(css), 'tracked or capital labels');
});

test('words are not joined by a middle dot', () => {
  for (const name of [...scripts, 'index.html']) {
    assert.ok(!read(name).includes(' \u00b7 '), `${name} joins words with a middle dot`);
  }
});

test('nothing transitions or animates everything, or a box size', () => {
  const css = read('style.css');
  assert.ok(!/transition:\s*all\b|transition-property:\s*all\b/.test(css), 'transition: all');
  assert.ok(!/@keyframes[^{]*\{[^}]*\b(width|height|top|left)\s*:/s.test(css), 'an animated box size');
});

test('the page takes the system text size, so the root font size is left alone', () => {
  assert.match(read('index.html'), /<meta name="text-scale" content="scale">/);
  const css = read('style.css');
  const blocks = [...css.matchAll(/(?:^|\n)(?:html|:root)\s*\{[^}]*\}/g)];
  assert.ok(blocks.length >= 2, 'the root rules are found');
  for (const [block] of blocks) {
    assert.ok(!/font-size\s*:/.test(block), `a font size on the root: ${block.trim().slice(0, 60)}`);
  }
});

test('the manifest paints with the app\'s own dark colour, as the theme-color meta does', () => {
  const manifest = JSON.parse(read('manifest.webmanifest'));
  const dark = read('style.css').match(/--bg-dark:\s*(#[0-9a-fA-F]{6})/)?.[1];
  assert.ok(dark, 'the dark background token');
  assert.equal(manifest.background_color, dark);
  assert.equal(manifest.theme_color, dark);
  assert.match(read('index.html'), new RegExp(`name="theme-color" content="${dark}"`));
});
