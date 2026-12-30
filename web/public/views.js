// What the app draws from what Vortex sent. Everything that comes from Vortex
// is put in with `textContent`, never as markup, and rows are updated in
// place so a message that is still arriving does not jump or make a screen
// reader read the whole log again.

import { parseMarkdown } from './md.js';
import { describeParts, markOf, meterName, meterNotes, stampWords } from './state.js';

/** @typedef {import('./state.js').Session} Session */
/** @typedef {import('./state.js').Entry} Entry */
/** @typedef {import('./md.js').Inline} Inline */
/** @typedef {import('./md.js').Block} Block */

const SVG = 'http://www.w3.org/2000/svg';
/** How long a copy control shows that it copied (ms). */
const COPIED_FOR = 1500;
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
  const element = /** @type {HTMLButtonElement} */ (make('button', className, label));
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
 * A control that copies what `text` gives, and shows for a moment that it
 * did. Where the browser refuses it says so with a `copy-failed` event.
 * @param {string} label
 * @param {() => string} text
 */
export function copyButton(label, text) {
  const copy = button('icon-button copy', '');
  copy.setAttribute('aria-label', label);
  copy.append(icon('copy'));
  copy.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(text());
    } catch {
      copy.dispatchEvent(new CustomEvent('copy-failed', { bubbles: true }));
      return;
    }
    copy.replaceChildren(icon('check'));
    copy.setAttribute('aria-label', 'Copied');
    setTimeout(() => {
      copy.replaceChildren(icon('copy'));
      copy.setAttribute('aria-label', label);
    }, COPIED_FOR);
  });
  return copy;
}

/** A mark that stands for words, which a screen reader hears. */
function mark(/** @type {string} */ className, /** @type {string} */ name, /** @type {string} */ iconName) {
  const element = make('span', className);
  element.setAttribute('role', 'img');
  element.setAttribute('aria-label', name);
  element.append(icon(iconName));
  return element;
}

/**
 * A row for a session, which opens it: its name and when it last did
 * something, the last words its agent said, what it runs on, then a mark
 * for how it stands when that is something.
 * @param {Session} session
 * @param {boolean} current
 * @param {(id: string) => void} open
 */
export function sessionCard(session, current, open) {
  const card = button('card', '');
  if (current) card.setAttribute('aria-current', 'true');
  const text = make('span', 'text');
  const head = make('span', 'head');
  head.append(make('span', 'name', session.title || 'New session'));
  if (session.at) head.append(make('span', 'when', stampWords(session.at)));
  text.append(head);
  if (session.said) text.append(make('span', 'said', session.said));
  const parts = describeParts(session, false);
  if (parts.length) {
    const meta = make('span', 'meta');
    fillMeta(meta, parts);
    text.append(meta);
  }
  card.append(text);
  if (session.unasked) card.append(mark('state unasked', 'Runs everything without asking', 'shield-alert'));
  const stands = markOf(session);
  if (stands) card.append(mark(`state ${stands.kind}`, stands.name, stands.icon));
  card.append(icon('chevron-right'));
  card.addEventListener('click', () => open(session.id));
  const item = make('li');
  item.append(card);
  return item;
}

/**
 * A project no session is open in, which opens the sheet that starts one.
 * @param {import('./state.js').ProjectChoice} project
 * @param {(project: import('./state.js').ProjectChoice) => void} start
 */
export function projectCard(project, start) {
  const card = button('card', '');
  card.setAttribute('aria-label', `New session in ${project.name}, ${project.place}`);
  const text = make('span', 'text');
  text.append(make('span', 'name', project.name), make('span', 'meta', project.place));
  card.append(icon('folder'), text, icon('plus'));
  card.addEventListener('click', () => start(project));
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
 * What a message's parts are drawn with: which of its code blocks the user
 * showed in full, kept as the message grows, how many were met so far, and
 * the names in it that open a file of the project.
 * @typedef {{ opened: Set<number>, codes: number, files: readonly string[] }} Drawing
 */

/**
 * The file a link or a piece of code names, as Vortex listed it, if any.
 * @param {Inline} part
 * @param {Drawing} how
 */
function fileOf(part, how) {
  if (part.t === 'code') return how.files.includes(part.v) ? part.v : undefined;
  if (part.t !== 'named') return undefined;
  if (how.files.includes(part.name)) return part.name;
  const code = part.c.length === 1 && part.c[0].t === 'code' ? part.c[0].v : undefined;
  return code !== undefined && how.files.includes(code) ? code : undefined;
}

/**
 * @param {Inline[]} inline
 * @param {Drawing} how
 * @returns {Node[]}
 */
function inlineNodes(inline, how) {
  return inline.map((part) => {
    const file = fileOf(part, how);
    if (file !== undefined) {
      const opens = button('file-link', '');
      opens.dataset.file = file;
      opens.append(...(part.t === 'named' ? inlineNodes(part.c, { ...how, files: [] }) : [make('code', undefined, file)]));
      return opens;
    }
    switch (part.t) {
      case 'code':
        return make('code', undefined, part.v);
      case 'named': {
        const words = document.createDocumentFragment();
        words.append(...inlineNodes(part.c, how));
        return words;
      }
      case 'strong': {
        const element = make('strong');
        element.append(...inlineNodes(part.c, how));
        return element;
      }
      case 'em': {
        const element = make('em');
        element.append(...inlineNodes(part.c, how));
        return element;
      }
      case 'del': {
        const element = make('del');
        element.append(...inlineNodes(part.c, how));
        return element;
      }
      case 'link': {
        const element = make('a');
        element.setAttribute('href', part.href);
        element.setAttribute('rel', 'noopener noreferrer');
        element.setAttribute('target', '_blank');
        element.append(...inlineNodes(part.c, how));
        return element;
      }
      default:
        return document.createTextNode(part.v);
    }
  });
}

/**
 * A block of code, cut to its first lines until asked for more, with a
 * control that copies it whole: dragging a selection through a box that
 * scrolls sideways is hard with a finger.
 * @param {string} text
 * @param {Drawing} how
 */
function codeBlock(text, how) {
  const index = how.codes++;
  const lines = text.split('\n');
  const block = make('div', 'code');
  block.append(make('pre', undefined, text), copyButton('Copy the code', () => text));
  if (lines.length > CODE_LINES && !how.opened.has(index)) {
    block.classList.add('cut');
    const more = button('more', `Show all ${lines.length} lines`);
    more.addEventListener('click', () => {
      how.opened.add(index);
      block.classList.remove('cut');
      more.remove();
    });
    block.append(more);
  }
  return block;
}

/**
 * @param {string} text
 * @param {{ opened?: Set<number>, files?: readonly string[] }} [how]
 */
export function markdown(text, { opened = new Set(), files = [] } = {}) {
  const body = make('div', 'md');
  body.append(...blockNodes(parseMarkdown(text), { opened, files, codes: 0 }));
  return body;
}

/**
 * @param {Block[]} blocks
 * @param {Drawing} how
 * @returns {Node[]}
 */
function blockNodes(blocks, how) {
  return blocks.map((block) => {
    switch (block.type) {
      case 'code':
        return codeBlock(block.text, how);
      case 'list':
        return listBlock(block, how);
      case 'table':
        return tableBlock(block, how);
      case 'rule':
        return make('hr');
      case 'quote': {
        const quote = make('blockquote');
        quote.append(...blockNodes(block.blocks, how));
        return quote;
      }
      default: {
        const element = make(block.type === 'heading' ? `h${Math.min(block.level + 2, 6)}` : 'p');
        element.append(...inlineNodes(block.inline, how));
        return element;
      }
    }
  });
}

/**
 * @param {Extract<Block, { type: 'list' }>} block
 * @param {Drawing} how
 */
function listBlock(block, how) {
  const list = make(block.ordered ? 'ol' : 'ul');
  for (const item of block.items) {
    const entry = make('li');
    entry.dataset.depth = String(item.depth);
    if (item.number !== undefined) entry.setAttribute('value', String(item.number));
    if (item.done !== undefined) {
      entry.className = 'task';
      const box = document.createElement('input');
      box.type = 'checkbox';
      box.checked = item.done;
      box.disabled = true;
      box.setAttribute('aria-label', item.done ? 'Done' : 'To do');
      entry.append(box, ' ');
    }
    entry.append(...inlineNodes(item.inline, how));
    list.append(entry);
  }
  return list;
}

/**
 * A table scrolls sideways inside its own box, so a wide one never widens the
 * message or the page.
 * @param {Extract<Block, { type: 'table' }>} block
 * @param {Drawing} how
 */
function tableBlock(block, how) {
  const cell = (/** @type {'th' | 'td'} */ tag, /** @type {Inline[]} */ inline, /** @type {number} */ column) => {
    const element = make(tag);
    const align = block.align[column];
    if (align) element.style.textAlign = align;
    element.append(...inlineNodes(inline, how));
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
 * What the rows ask of the app.
 * @typedef {{
 *   showDetail: (entry: Entry) => void,
 *   onTile: (tile: HTMLElement) => void,
 *   showRest: (entry: Entry) => void,
 *   showMenu: (entry: Entry, row: HTMLElement) => void,
 * }} RowActions  `onTile` is told of each picture's tile, to be drawn and watched
 */

/**
 * Makes `item` show `entry`, keeping the element itself, which a screen
 * reader and an animation would otherwise take for a new row.
 * @param {HTMLElement} item
 * @param {Entry} entry
 * @param {RowActions} actions
 * @param {Set<number>} opened
 */
function fill(item, entry, actions, opened) {
  item.className = `row ${entry.kind}`;
  if (entry.status) item.dataset.status = entry.status;
  else delete item.dataset.status;
  if (entry.kind === 'user') {
    item.replaceChildren(make('div', 'box', entry.text), ...restOf(entry, actions), ...tilesOf(entry, actions.onTile), footOf(entry, item, actions));
  } else if (entry.kind === 'agent') {
    item.replaceChildren(markdown(entry.text, { opened, files: entry.files }), ...restOf(entry, actions), ...tilesOf(entry, actions.onTile), footOf(entry, item, actions));
  } else if (entry.kind === 'tool' || entry.kind === 'subagent') {
    const line = button('tool-line', '');
    line.setAttribute('aria-label', `${entry.text}, ${entry.status ?? 'done'}: show details`);
    line.append(make('span', 'name', entry.text), make('span', 'summary', firstLine(entry.detail ?? '')), icon('chevron-right'));
    line.addEventListener('click', () => actions.showDetail(entry));
    item.replaceChildren(line, ...tilesOf(entry, actions.onTile));
  } else if (entry.kind === 'thought') {
    item.replaceChildren(thoughtLine(entry, actions.showDetail));
  } else {
    item.replaceChildren(entry.text, ...restOf(entry, actions));
  }
}

/**
 * Says that a message goes on past what is shown, with a way to the rest
 * when Vortex has it for the phone.
 * @param {Entry} entry
 * @param {RowActions} actions
 */
function restOf(entry, actions) {
  if (entry.short) return [make('p', 'caption', 'It goes on in Vortex, on your computer.')];
  if (!entry.cut) return [];
  const rest = button('rest', 'Show the rest');
  rest.addEventListener('click', () => {
    rest.textContent = 'Reading the rest';
    rest.setAttribute('aria-busy', 'true');
    actions.showRest(entry);
  });
  return [rest];
}

/**
 * Under a message: when it was sent or written, if it is known, and what
 * can be done with it.
 * @param {Entry} entry
 * @param {HTMLElement} item
 * @param {RowActions} actions
 */
function footOf(entry, item, actions) {
  const foot = make('div', 'foot');
  if (entry.at !== undefined) {
    const stamp = make('time', 'stamp', stampWords(entry.at));
    stamp.setAttribute('datetime', new Date(entry.at).toISOString());
    stamp.title = new Date(entry.at).toLocaleString();
    foot.append(stamp);
  }
  const more = button('icon-button more-of', '');
  more.setAttribute('aria-label', 'Copy, quote and more');
  more.append(icon('ellipsis'));
  more.addEventListener('click', () => actions.showMenu(entry, item));
  foot.append(more);
  return foot;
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
   * @param {RowActions} actions
   */
  constructor(list, actions) {
    this.list = list;
    this.actions = actions;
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
      const signature = JSON.stringify([entry.kind, entry.text, entry.detail, entry.status, entry.pictures, entry.files, entry.cut]);
      let kept = this.rows.get(entry.id);
      if (!kept) {
        const element = make('li');
        kept = { element, signature: '', opened: new Set() };
        this.rows.set(entry.id, kept);
        // Only a row that arrives fades in, not one that grows.
        fill(element, entry, this.actions, kept.opened);
        if (arriving) element.classList.add('enter');
        kept.signature = signature;
      } else if (kept.signature !== signature) {
        fill(kept.element, entry, this.actions, kept.opened);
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
  const called = meterName(meter);
  const name = mark ? make('span', 'name') : make('span', 'name', called);
  if (mark) name.append(icon(mark), make('span', 'visually-hidden', called));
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
    bar.setAttribute('aria-label', called);
    bar.append(fill);
    box.append(bar);
  }
  for (const note of meterNotes(meter)) box.append(make('p', 'caption', note));
  return box;
}
