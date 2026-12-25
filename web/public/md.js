// The small part of Markdown the agent's messages use, read into plain data.
// Nothing here makes markup: views.js turns the result into elements with
// `createElement` and `textContent`, so no text from Vortex is ever parsed as
// HTML.

/**
 * @typedef {{ t: 'text', v: string }
 *   | { t: 'code', v: string }
 *   | { t: 'strong', c: Inline[] }
 *   | { t: 'em', c: Inline[] }
 *   | { t: 'del', c: Inline[] }
 *   | { t: 'link', href: string, c: Inline[] }
 *   | { t: 'named', name: string, c: Inline[] }} Inline  `named` is a link that leads nowhere a browser may go: only its target's name
 * @typedef {{ type: 'paragraph', inline: Inline[] }
 *   | { type: 'heading', level: number, inline: Inline[] }
 *   | { type: 'list', ordered: boolean, items: { inline: Inline[], depth: number, number?: number }[] }
 *   | { type: 'quote', blocks: Block[] }
 *   | { type: 'rule' }
 *   | { type: 'table', align: ('left' | 'center' | 'right' | null)[], header: Inline[][], rows: Inline[][][] }
 *   | { type: 'code', lang: string, text: string }} Block
 */

const FENCE = /^\s*```(.*)$/;
const HEADING = /^(#{1,6})\s+(.*)$/;
const BULLET = /^(\s*)[-*+]\s+(.*)$/;
const NUMBERED = /^(\s*)(\d+)[.)]\s+(.*)$/;
const RULE = /^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/;
const QUOTE = /^\s{0,3}>\s?(.*)$/;
const TABLE_RULE = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
/** A list is nested one level for every two spaces (or a tab) of indent. */
const depthOf = (/** @type {string} */ indent) => Math.min(3, Math.floor(indent.replace(/\t/g, '  ').length / 2));
/** Only https links are ever made clickable. */
const SAFE_LINK = /^https:\/\/[^\s<>"']+$/;

/**
 * @param {string} text
 * @returns {Block[]}
 */
export function parseMarkdown(text) {
  /** @type {Block[]} */
  const blocks = [];
  const lines = text.replace(/\r\n?/g, '\n').split('\n');
  /** @type {string[]} */
  let paragraph = [];
  const endParagraph = () => {
    if (paragraph.length > 0) blocks.push({ type: 'paragraph', inline: parseInline(paragraph.join(' ')) });
    paragraph = [];
  };
  for (let at = 0; at < lines.length; at++) {
    const line = lines[at];
    const fence = FENCE.exec(line);
    if (fence) {
      endParagraph();
      const body = [];
      // An unclosed fence is code to the end, as a message still arriving is.
      for (at += 1; at < lines.length && !FENCE.test(lines[at]); at++) body.push(lines[at]);
      blocks.push({ type: 'code', lang: fence[1].trim(), text: body.join('\n') });
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      endParagraph();
      blocks.push({ type: 'heading', level: heading[1].length, inline: parseInline(heading[2]) });
      continue;
    }
    if (RULE.test(line)) {
      endParagraph();
      blocks.push({ type: 'rule' });
      continue;
    }
    if (QUOTE.test(line)) {
      endParagraph();
      const inner = [];
      for (let match; at < lines.length && (match = QUOTE.exec(lines[at])); at++) inner.push(match[1]);
      at -= 1;
      blocks.push({ type: 'quote', blocks: parseMarkdown(inner.join('\n')) });
      continue;
    }
    if (line.includes('|') && TABLE_RULE.test(lines[at + 1] ?? '') && lines[at + 1].includes('-')) {
      endParagraph();
      const header = splitRow(line);
      const align = splitCells(lines[at + 1]).map(alignOf);
      const rows = [];
      for (at += 2; at < lines.length && lines[at].includes('|') && lines[at].trim() !== ''; at++) rows.push(splitRow(lines[at]));
      at -= 1;
      blocks.push({ type: 'table', align, header, rows });
      continue;
    }
    const item = BULLET.exec(line) ?? NUMBERED.exec(line);
    if (item) {
      endParagraph();
      const numbered = NUMBERED.exec(line);
      const ordered = numbered !== null && !BULLET.test(line);
      const entry = {
        inline: parseInline(numbered ? numbered[3] : item[2]),
        depth: depthOf(item[1]),
        ...(numbered && ordered ? { number: Number(numbered[2]) } : {}),
      };
      const last = blocks[blocks.length - 1];
      if (last?.type === 'list' && last.ordered === ordered) last.items.push(entry);
      else blocks.push({ type: 'list', ordered, items: [entry] });
      continue;
    }
    if (line.trim() === '') {
      endParagraph();
      continue;
    }
    paragraph.push(line.trim());
  }
  endParagraph();
  return blocks;
}

/**
 * The cells of one table row, with the outer pipes dropped. A pipe inside a
 * code span or after a backslash belongs to the cell.
 * @param {string} line
 */
function splitCells(line) {
  const cells = [];
  let cell = '';
  let code = false;
  for (let at = 0; at < line.length; at++) {
    const ch = line[at];
    if (ch === '\\' && line[at + 1] === '|') {
      cell += '|';
      at += 1;
    } else if (ch === '`') {
      code = !code;
      cell += ch;
    } else if (ch === '|' && !code) {
      cells.push(cell);
      cell = '';
    } else {
      cell += ch;
    }
  }
  cells.push(cell);
  const trimmed = cells.map((c) => c.trim());
  if (trimmed[0] === '') trimmed.shift();
  if (trimmed.length > 0 && trimmed[trimmed.length - 1] === '') trimmed.pop();
  return trimmed;
}

/** @param {string} line */
function splitRow(line) {
  return splitCells(line).map(parseInline);
}

/** @param {string} cell */
function alignOf(cell) {
  const left = cell.startsWith(':');
  const right = cell.endsWith(':');
  if (left && right) return 'center';
  return right ? 'right' : left ? 'left' : null;
}

/**
 * @param {string} text
 * @returns {Inline[]}
 */
export function parseInline(text) {
  /** @type {Inline[]} */
  const out = [];
  let plain = '';
  const flush = () => {
    if (plain) out.push({ t: 'text', v: plain });
    plain = '';
  };
  let at = 0;
  while (at < text.length) {
    const rest = text.slice(at);
    let match;
    if ((match = /^`([^`\n]+)`/.exec(rest))) {
      flush();
      out.push({ t: 'code', v: match[1] });
    } else if ((match = /^\*\*([^*\n]+)\*\*/.exec(rest))) {
      flush();
      out.push({ t: 'strong', c: parseInline(match[1]) });
    } else if ((match = /^~~([^~\n]+)~~/.exec(rest))) {
      flush();
      out.push({ t: 'del', c: parseInline(match[1]) });
    } else if ((match = /^(?:\*([^*\s][^*\n]*)\*|_([^_\s][^_\n]*)_)/.exec(rest)) && emphasisStart(text, at)) {
      flush();
      out.push({ t: 'em', c: parseInline(match[1] ?? match[2]) });
    } else if ((match = /^\[([^\]\n]+)\]\((<[^>\n]+>|[^)\s]+)\)/.exec(rest))) {
      flush();
      const label = parseInline(match[1]);
      if (SAFE_LINK.test(match[2])) out.push({ t: 'link', href: match[2], c: label });
      else out.push({ t: 'named', name: match[2], c: label });
    } else {
      plain += text[at];
      at += 1;
      continue;
    }
    at += match[0].length;
  }
  flush();
  return out;
}

/** `_` inside a word (snake_case) is not emphasis. */
function emphasisStart(/** @type {string} */ text, /** @type {number} */ at) {
  return at === 0 || !/[\p{L}\p{N}]/u.test(text[at - 1]);
}

/** @param {Inline[]} inline @returns {string} */
function inlineText(inline) {
  return inline.map((part) => ('v' in part ? part.v : inlineText(part.c))).join('');
}

/**
 * The words of a message without its Markdown marks, as one reads them.
 * @param {string} text
 * @returns {string}
 */
export function plainText(text) {
  return parseMarkdown(text).map(blockText).filter((block) => block !== '').join('\n\n');
}

/** @param {Block} block @returns {string} */
function blockText(block) {
  switch (block.type) {
    case 'code':
      return block.text;
    case 'quote':
      return block.blocks.map(blockText).join('\n\n');
    case 'rule':
      return '';
    case 'table':
      return [block.header, ...block.rows].map((row) => row.map(inlineText).join('\t')).join('\n');
    case 'list':
      return block.items
        .map((item) => `${'  '.repeat(item.depth)}${item.number === undefined ? '-' : `${item.number}.`} ${inlineText(item.inline)}`)
        .join('\n');
    default:
      return inlineText(block.inline);
  }
}
