// The small part of Markdown the agent's messages use, read into plain data.
// Nothing here makes markup: views.js turns the result into elements with
// `createElement` and `textContent`, so no text from Vortex is ever parsed as
// HTML.

/**
 * @typedef {{ t: 'text', v: string }
 *   | { t: 'code', v: string }
 *   | { t: 'strong', c: Inline[] }
 *   | { t: 'em', c: Inline[] }
 *   | { t: 'link', href: string, c: Inline[] }} Inline
 * @typedef {{ type: 'paragraph', inline: Inline[] }
 *   | { type: 'heading', level: number, inline: Inline[] }
 *   | { type: 'list', ordered: boolean, items: Inline[][] }
 *   | { type: 'code', lang: string, text: string }} Block
 */

const FENCE = /^\s*```(.*)$/;
const HEADING = /^(#{1,6})\s+(.*)$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const NUMBERED = /^\s*\d+[.)]\s+(.*)$/;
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
    const item = BULLET.exec(line) ?? NUMBERED.exec(line);
    if (item) {
      endParagraph();
      const ordered = !BULLET.test(line);
      const last = blocks[blocks.length - 1];
      if (last?.type === 'list' && last.ordered === ordered) last.items.push(parseInline(item[1]));
      else blocks.push({ type: 'list', ordered, items: [parseInline(item[1])] });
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
    } else if ((match = /^(?:\*([^*\s][^*\n]*)\*|_([^_\s][^_\n]*)_)/.exec(rest)) && emphasisStart(text, at)) {
      flush();
      out.push({ t: 'em', c: parseInline(match[1] ?? match[2]) });
    } else if ((match = /^\[([^\]\n]+)\]\(([^)\s]+)\)/.exec(rest))) {
      flush();
      const label = parseInline(match[1]);
      if (SAFE_LINK.test(match[2])) out.push({ t: 'link', href: match[2], c: label });
      else out.push(...label);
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
