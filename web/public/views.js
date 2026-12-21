// What the app draws from what Vortex sent. Everything that comes from Vortex
// is put in with `textContent`, never as markup, and rows are updated in
// place so a message that is still arriving does not jump or make a screen
// reader read the whole log again.

import { parseMarkdown } from './md.js';
import { describeParts, stampWords } from './state.js';

/** @typedef {import('./state.js').Session} Session */
/** @typedef {import('./state.js').Entry} Entry */
/** @typedef {import('./md.js').Inline} Inline */
/** @typedef {import('./md.js').Block} Block */

const SVG = 'http://www.w3.org/2000/svg';
/** What a session is doing, said to a screen reader, and the mark that shows it. */
const STATES = { running: ['Working', 'loader-circle'], asking: ['Waiting for you', 'circle-alert'] };
/** A code block longer than this is cut, with a control to show it all. */
const CODE_LINES = 12;

/**
 * @param {string} tag
 * @param {string} [className]
 * @param {string} [text]
 */
export function make(tag, className, text) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (text !== undefined) element.textContent = text;
  return element;
}

/**
 * Words side by side with room between them: separate elements the style
 * spaces, not one string joined by a mark.
 * @param {HTMLElement} element
 * @param {string[]} parts
 */
export function fillMeta(element, parts) {
  element.classList.add('parts');
  element.replaceChildren(...parts.flatMap((part, at) => (at ? [' ', make('span', undefined, part)] : [make('span', undefined, part)])));
}

/** A button that does not submit anything; every one is made here or has a `type`. */
export function button(/** @type {string} */ className, /** @type {string} */ label) {
  const element = make('button', className, label);
  element.setAttribute('type', 'button');
  return element;
}

/** @param {string} name  an id in icons.svg */
export function icon(name) {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('class', 'icon');
  svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS(SVG, 'use');
  use.setAttribute('href', `/icons.svg#${name}`);
  svg.append(use);
  return svg;
}

/**
 * A row for a session, which opens it: its name and what it runs on, then
 * a mark for what it is doing when that is something.
 * @param {Session} session
 * @param {boolean} current
 * @param {(id: string) => void} open
 */
export function sessionCard(session, current, open) {
  const card = button('card', '');
  if (current) card.setAttribute('aria-current', 'true');
  const text = make('span', 'text');
  text.append(make('span', 'name', session.title || 'New session'));
  const parts = describeParts(session, false);
  if (parts.length) {
    const meta = make('span', 'meta');
    fillMeta(meta, parts);
    text.append(meta);
  }
  card.append(text);
  const doing = STATES[/** @type {'running' | 'asking'} */ (session.status)];
  if (doing) {
    const state = make('span', `state ${session.status}`);
    state.setAttribute('role', 'img');
    state.setAttribute('aria-label', doing[0]);
    state.append(icon(doing[1]));
    card.append(state);
  }
  card.append(icon('chevron-right'));
  card.addEventListener('click', () => open(session.id));
  const item = make('li');
  item.append(card);
  return item;
}

/**
 * A commit's changes a line each, added lines, removed lines and the heads
 * of files and hunks marked apart.
 * @param {string} text
 */
export function diffLines(text) {
  return text.split('\n').map((line) => {
    const kind = /^(\+\+\+|---|diff |index )/.test(line) ? 'file' : line.startsWith('@@') ? 'hunk' : line.startsWith('+') ? 'add' : line.startsWith('-') ? 'del' : '';
    return make('span', kind ? `diff-line ${kind}` : 'diff-line', `${line}\n`);
  });
}

/**
 * A group of choices, as radio buttons or checkboxes, each with its
 * description under its name.
 * @param {string} legend
 * @param {import('./state.js').Choice[]} choices
 * @param {{ name: string, multiple?: boolean, selected: ReadonlySet<string>, pick: (id: string, on: boolean) => void }} how
 */
export function choiceGroup(legend, choices, how) {
  const group = make('fieldset', 'group');
  group.append(make('legend', undefined, legend));
  for (const choice of choices) {
    const label = make('label', 'option');
    const input = document.createElement('input');
    input.type = how.multiple ? 'checkbox' : 'radio';
    input.name = how.name;
    input.value = choice.id;
    input.checked = how.selected.has(choice.id);
    input.addEventListener('change', () => how.pick(choice.id, input.checked));
    const text = make('span', 'text');
    text.append(make('span', 'name', choice.name));
    if (choice.description) text.append(make('span', 'meta', choice.description));
    label.append(input, text);
    group.append(label);
  }
  return group;
}

/**
 * @param {Inline[]} inline
 * @returns {Node[]}
 */
function inlineNodes(inline) {
  return inline.map((part) => {
    switch (part.t) {
      case 'code':
        return make('code', undefined, part.v);
      case 'strong': {
        const element = make('strong');
        element.append(...inlineNodes(part.c));
        return element;
      }
      case 'em': {
        const element = make('em');
        element.append(...inlineNodes(part.c));
        return element;
      }
      case 'del': {
        const element = make('del');
        element.append(...inlineNodes(part.c));
        return element;
      }
      case 'link': {
        const element = make('a');
        element.setAttribute('href', part.href);
        element.setAttribute('rel', 'noopener noreferrer');
        element.setAttribute('target', '_blank');
        element.append(...inlineNodes(part.c));
        return element;
      }
      default:
        return document.createTextNode(part.v);
    }
  });
}

/**
 * @param {string} text
 * @param {number} index  which code block of its message this is
 * @param {Set<number>} opened  the ones the user showed in full, kept as the
 *   message grows
 */
function codeBlock(text, index, opened) {
  const lines = text.split('\n');
  const block = make('div', 'code');
  const pre = make('pre', undefined, text);
  block.append(pre);
  if (lines.length > CODE_LINES && !opened.has(index)) {
    block.classList.add('cut');
    const more = button('more', `Show all ${lines.length} lines`);
    more.addEventListener('click', () => {
      opened.add(index);
      block.classList.remove('cut');
      more.remove();
    });
    block.append(more);
  }
  return block;
}

/**
 * @param {string} text
 * @param {Set<number>} [opened]
 */
export function markdown(text, opened = new Set()) {
  const body = make('div', 'md');
  body.append(...blockNodes(parseMarkdown(text), opened, { codes: 0 }));
  return body;
}

/**
 * @param {Block[]} blocks
 * @param {Set<number>} opened
 * @param {{ codes: number }} count  code blocks seen so far in the message, so each keeps its own "show all"
 */
function blockNodes(blocks, opened, count) {
  return blocks.map((block) => {
    switch (block.type) {
      case 'code':
        return codeBlock(block.text, count.codes++, opened);
      case 'list':
        return listBlock(block);
      case 'table':
        return tableBlock(block);
      case 'rule':
        return make('hr');
      case 'quote': {
        const quote = make('blockquote');
        quote.append(...blockNodes(block.blocks, opened, count));
        return quote;
      }
      default: {
        const element = make(block.type === 'heading' ? `h${Math.min(block.level + 2, 6)}` : 'p');
        element.append(...inlineNodes(block.inline));
        return element;
      }
    }
  });
}

/** @param {Extract<Block, { type: 'list' }>} block */
function listBlock(block) {
  const list = make(block.ordered ? 'ol' : 'ul');
  for (const item of block.items) {
    const entry = make('li');
    entry.dataset.depth = String(item.depth);
    if (item.number !== undefined) entry.setAttribute('value', String(item.number));
    entry.append(...inlineNodes(item.inline));
    list.append(entry);
  }
  return list;
}

/**
 * A table scrolls sideways inside its own box, so a wide one never widens the
 * message or the page.
 * @param {Extract<Block, { type: 'table' }>} block
 */
function tableBlock(block) {
  const cell = (/** @type {'th' | 'td'} */ tag, /** @type {Inline[]} */ inline, /** @type {number} */ column) => {
    const element = make(tag);
    const align = block.align[column];
    if (align) element.style.textAlign = align;
    element.append(...inlineNodes(inline));
    return element;
  };
  const table = make('table');
  const head = make('tr');
  head.append(...block.header.map((inline, column) => cell('th', inline, column)));
  const thead = make('thead');
  thead.append(head);
  const tbody = make('tbody');
  for (const row of block.rows) {
    const line = make('tr');
    line.append(...block.header.map((_, column) => cell('td', row[column] ?? [], column)));
    tbody.append(line);
  }
  table.append(thead, tbody);
  const scroll = make('div', 'table');
  scroll.append(table);
  return scroll;
}

/** @param {string} text */
function firstLine(text) {
  return text.split('\n').find((line) => line.trim() !== '') ?? '';
}

/**
 * Makes `item` show `entry`, keeping the element itself, which a screen
 * reader and an animation would otherwise take for a new row.
 * @param {HTMLElement} item
 * @param {Entry} entry
 * @param {(entry: Entry) => void} showDetail
 * @param {Set<number>} opened
 * @param {(tile: HTMLElement) => void} onTile  told of each picture's tile, to be drawn and watched
 */
function fill(item, entry, showDetail, opened, onTile) {
  item.className = `row ${entry.kind}`;
  if (entry.status) item.dataset.status = entry.status;
  else delete item.dataset.status;
  if (entry.kind === 'user') {
    item.replaceChildren(make('div', 'box', entry.text), ...tilesOf(entry, onTile), ...stampOf(entry));
  } else if (entry.kind === 'agent') {
    item.replaceChildren(markdown(entry.text, opened), ...stampOf(entry));
  } else if (entry.kind === 'tool' || entry.kind === 'subagent') {
    const line = button('tool-line', '');
    line.setAttribute('aria-label', `${entry.text}, ${entry.status ?? 'done'}: show details`);
    line.append(make('span', 'name', entry.text), make('span', 'summary', firstLine(entry.detail ?? '')), icon('chevron-right'));
    line.addEventListener('click', () => showDetail(entry));
    item.replaceChildren(line, ...tilesOf(entry, onTile));
  } else if (entry.kind === 'thought') {
    item.replaceChildren(thoughtLine(entry, showDetail));
  } else {
    item.textContent = entry.text;
  }
}

/**
 * When a message was sent or written, small under it; nothing for one with no time.
 * @param {Entry} entry
 */
function stampOf(entry) {
  if (entry.at === undefined) return [];
  const stamp = make('time', 'stamp', stampWords(entry.at));
  stamp.setAttribute('datetime', new Date(entry.at).toISOString());
  stamp.title = new Date(entry.at).toLocaleString();
  return [stamp];
}

/**
 * A thought: Vortex's line for it, which opens to its summary when there is
 * one. The words are Vortex's; the phone adds none.
 * @param {Entry} entry
 * @param {(entry: Entry) => void} showDetail
 */
function thoughtLine(entry, showDetail) {
  if (!entry.detail) return make('span', 'name', entry.text);
  const line = button('tool-line', '');
  line.setAttribute('aria-label', `${entry.text}: show what it thought`);
  line.append(make('span', 'name', entry.text), icon('chevron-right'));
  line.addEventListener('click', () => showDetail(entry));
  return line;
}

/**
 * A tile for each picture of a row. It says what the picture is until the
 * app has it; what is in it is the app's to draw.
 * @param {Entry} entry
 * @param {(tile: HTMLElement) => void} onTile
 */
function tilesOf(entry, onTile) {
  return (entry.pictures ?? []).map((picture, index) => {
    const tile = button('picture', '');
    tile.dataset.entry = String(entry.id);
    tile.dataset.index = String(index);
    tile.dataset.bytes = String(picture.bytes);
    tile.dataset.type = picture.media_type;
    onTile(tile);
    return tile;
  });
}

/** The kinds of row that sit on the timeline. */
const STEPS = new Set(['agent', 'tool', 'subagent', 'thought']);

/** The conversation's rows, kept in step with the entries they show. */
export class Log {
  /**
   * @param {HTMLElement} list
   * @param {(entry: Entry) => void} showDetail
   * @param {(tile: HTMLElement) => void} onTile
   */
  constructor(list, showDetail, onTile) {
    this.list = list;
    this.showDetail = showDetail;
    this.onTile = onTile;
    /** @type {Map<number, { element: HTMLElement, signature: string, opened: Set<number> }>} */
    this.rows = new Map();
  }

  /** Forgets every row, as for another session. */
  clear() {
    this.rows.clear();
    this.list.replaceChildren();
  }

  /**
   * Makes the rows what `entries` say, touching only those that changed.
   * @param {Entry[]} entries
   */
  update(entries) {
    const wanted = new Set(entries.map((entry) => entry.id));
    for (const [id, kept] of this.rows) {
      if (!wanted.has(id)) {
        kept.element.remove();
        this.rows.delete(id);
      }
    }
    // Rows drawn when a chat opens are there already; only one that arrives later fades in.
    const arriving = this.rows.size > 0;
    /** @type {HTMLElement | null} */
    let after = null;
    entries.forEach((entry, index) => {
      const signature = JSON.stringify([entry.kind, entry.text, entry.detail, entry.status, entry.pictures]);
      let kept = this.rows.get(entry.id);
      if (!kept) {
        const element = make('li');
        kept = { element, signature: '', opened: new Set() };
        this.rows.set(entry.id, kept);
        // Only a row that arrives fades in, not one that grows.
        fill(element, entry, this.showDetail, kept.opened, this.onTile);
        if (arriving) element.classList.add('enter');
        kept.signature = signature;
      } else if (kept.signature !== signature) {
        fill(kept.element, entry, this.showDetail, kept.opened, this.onTile);
        kept.signature = signature;
      }
      const { element } = kept;
      const above = STEPS.has(entry.kind) && STEPS.has(entries[index - 1]?.kind ?? '');
      const below = STEPS.has(entry.kind) && STEPS.has(entries[index + 1]?.kind ?? '');
      element.classList.toggle('up', above);
      element.classList.toggle('down', below);
      const place = after ? after.nextElementSibling : this.list.firstElementChild;
      if (place !== element) this.list.insertBefore(element, place);
      after = element;
    });
  }
}

/**
 * A meter of the usage sheet: its name and figure, a bar when it fills, and
 * what more the desktop says of it.
 * @param {import('./state.js').Meter} meter
 * @param {string} [mark]  an icon for its name, which then is only read aloud, and its notes keep to one line each
 */
export function meterView(meter, mark) {
  const box = make('section', mark ? 'meter compact' : 'meter');
  const head = make('div', 'meter-head');
  const name = mark ? make('span', 'name') : make('span', 'name', meter.name);
  if (mark) name.append(icon(mark), make('span', 'visually-hidden', meter.name));
  head.append(name, make('span', 'value', meter.value));
  box.append(head);
  if (meter.percent !== undefined) {
    const bar = make('div', 'bar-track');
    const fill = make('div', 'bar-fill');
    const percent = Math.max(0, Math.min(100, meter.percent));
    fill.style.inlineSize = `${percent}%`;
    // The desktop's levels: muted, then a warning from 80%, then full.
    fill.dataset.level = percent >= 100 ? 'full' : percent >= 80 ? 'high' : 'low';
    bar.setAttribute('role', 'meter');
    bar.setAttribute('aria-valuenow', String(percent));
    bar.setAttribute('aria-valuemin', '0');
    bar.setAttribute('aria-valuemax', '100');
    bar.setAttribute('aria-label', meter.name);
    bar.append(fill);
    box.append(bar);
  }
  for (const note of meter.notes ?? []) box.append(make('p', 'caption', note));
  return box;
}
