import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseInline, parseMarkdown } from '../public/md.js';

test('paragraphs, headings and lists are read as blocks', () => {
  const blocks = parseMarkdown('# Title\n\nSome text\nover two lines.\n\n- one\n- two\n\n1. first\n2. second');
  assert.deepEqual(blocks.map((b) => b.type), ['heading', 'paragraph', 'list', 'list']);
  assert.equal(blocks[0].type === 'heading' && blocks[0].level, 1);
  assert.deepEqual(blocks[1].type === 'paragraph' && blocks[1].inline, [{ t: 'text', v: 'Some text over two lines.' }]);
  assert.equal(blocks[2].type === 'list' && blocks[2].ordered, false);
  assert.equal(blocks[3].type === 'list' && blocks[3].items.length, 2);
});

test('a fence is code, and one still open is code to the end', () => {
  const closed = parseMarkdown('Run:\n```sh\nls -la\n```\nDone.');
  assert.deepEqual(closed.map((b) => b.type), ['paragraph', 'code', 'paragraph']);
  assert.deepEqual(closed[1], { type: 'code', lang: 'sh', text: 'ls -la' });
  const open = parseMarkdown('```rust\nfn main() {');
  assert.deepEqual(open, [{ type: 'code', lang: 'rust', text: 'fn main() {' }]);
});

test('inline code, bold and italic nest as expected', () => {
  assert.deepEqual(parseInline('a `b*c*` **bold _x_** *it*'), [
    { t: 'text', v: 'a ' },
    { t: 'code', v: 'b*c*' },
    { t: 'text', v: ' ' },
    { t: 'strong', c: [{ t: 'text', v: 'bold ' }, { t: 'em', c: [{ t: 'text', v: 'x' }] }] },
    { t: 'text', v: ' ' },
    { t: 'em', c: [{ t: 'text', v: 'it' }] },
  ]);
  assert.deepEqual(parseInline('snake_case_name'), [{ t: 'text', v: 'snake_case_name' }]);
});

test('only https links are links, and markup stays text', () => {
  assert.deepEqual(parseInline('[docs](https://example.com/a)'), [
    { t: 'link', href: 'https://example.com/a', c: [{ t: 'text', v: 'docs' }] },
  ]);
  for (const href of ['javascript:alert(1)', 'http://example.com', 'data:text/html,x', '//evil.example']) {
    const parsed = parseInline(`[x](${href})`);
    assert.ok(parsed.every((part) => part.t !== 'link'), href);
  }
  assert.deepEqual(parseInline('<img src=x onerror=alert(1)>'), [{ t: 'text', v: '<img src=x onerror=alert(1)>' }]);
});
