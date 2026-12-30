import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseInline, parseMarkdown, plainText } from '../public/md.js';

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

test('a fence is closed only by one of its own kind and length', () => {
  const nested = '````markdown\n# Title\n\n```sh\nnpm start\n```\n\nMore text\n````\nAfter';
  const blocks = parseMarkdown(nested);
  assert.deepEqual(blocks.map((b) => b.type), ['code', 'paragraph']);
  assert.deepEqual(blocks[0], { type: 'code', lang: 'markdown', text: '# Title\n\n```sh\nnpm start\n```\n\nMore text' });
  assert.deepEqual(parseMarkdown('~~~py\nx = "```"\n```\n~~~'), [{ type: 'code', lang: 'py', text: 'x = "```"\n```' }]);
  assert.deepEqual(parseMarkdown('  ```\n  a\n    b\n  ```'), [{ type: 'code', lang: '', text: 'a\n  b' }]);
  assert.equal(parseMarkdown('```one``` line')[0].type, 'paragraph');
});

test('a mark in code or after a backslash closes nothing', () => {
  assert.deepEqual(parseInline('**`a*b`**'), [{ t: 'strong', c: [{ t: 'code', v: 'a*b' }] }]);
  assert.deepEqual(parseInline('\\*star\\* and C:\\dir'), [{ t: 'text', v: '*star* and C:\\dir' }]);
  assert.deepEqual(parseInline('`` a`b ``'), [{ t: 'code', v: 'a`b' }]);
  assert.deepEqual(parseInline('**a *b* c**'), [
    { t: 'strong', c: [{ t: 'text', v: 'a ' }, { t: 'em', c: [{ t: 'text', v: 'b' }] }, { t: 'text', v: ' c' }] },
  ]);
  assert.deepEqual(parseInline('***both***'), [{ t: 'strong', c: [{ t: 'em', c: [{ t: 'text', v: 'both' }] }] }]);
  for (const plain of ['2 * 3 * 4', '**open', 'a ** b', '`open', 'a_b_c', '~~', '****']) {
    assert.deepEqual(parseInline(plain), [{ t: 'text', v: plain }]);
  }
});

test('a task says whether it is done', () => {
  const [list] = parseMarkdown('- [x] built\n- [ ] sent\n- [link](https://example.com)');
  assert.ok(list.type === 'list');
  assert.deepEqual(list.items.map((item) => item.done), [true, false, undefined]);
  assert.deepEqual(list.items[0].inline, [{ t: 'text', v: 'built' }]);
  assert.equal(plainText('- [x] built\n- [ ] sent'), '- [x] built\n- [ ] sent');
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

test('a table keeps its header, alignment and rows, and a pipe in code stays', () => {
  const [table] = parseMarkdown('| Name | Qty |\n|:--|--:|\n| `a|b` | 2 |\n| x | 3 |');
  assert.equal(table.type, 'table');
  if (table.type !== 'table') return;
  assert.deepEqual(table.align, ['left', 'right']);
  assert.equal(table.header.length, 2);
  assert.equal(table.rows.length, 2);
  assert.deepEqual(table.rows[0][0], [{ t: 'code', v: 'a|b' }]);
});

test('quotes, rules, strikethrough and nested lists are read', () => {
  const blocks = parseMarkdown('> quoted\n> more\n\n---\n\n- a\n  - b');
  assert.deepEqual(blocks.map((b) => b.type), ['quote', 'rule', 'list']);
  assert.deepEqual(blocks[2].type === 'list' && blocks[2].items.map((i) => i.depth), [0, 1]);
  assert.deepEqual(parseInline('~~gone~~'), [{ t: 'del', c: [{ t: 'text', v: 'gone' }] }]);
});

test('a lone pipe line is not a table', () => {
  assert.deepEqual(parseMarkdown('a | b\nplain').map((b) => b.type), ['paragraph']);
});

test('numbered items keep their own numbers', () => {
  const [list] = parseMarkdown('1. a\n\n```\nx\n```\n\n2. b');
  assert.equal(list.type, 'list');
  const [, , second] = parseMarkdown('1. a\n\n```\nx\n```\n\n2. b');
  assert.equal(second.type === 'list' && second.items[0].number, 2);
});
