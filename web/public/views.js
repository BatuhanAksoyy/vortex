// What the app draws from what Vortex sent. Everything that comes from Vortex
// is put in with `textContent`, never as markup.

import { describe, splitBlocks } from './state.js';

/** @typedef {import('./state.js').Session} Session */
/** @typedef {import('./state.js').Entry} Entry */

const STATES = { running: 'Working…', asking: 'Waiting for you' };

/**
 * @param {string} tag
 * @param {string} [className]
 * @param {string} [text]
 */
function make(tag, className, text) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (text !== undefined) element.textContent = text;
  return element;
}

/**
 * A card for a session, which opens it.
 * @param {Session} session
 * @param {boolean} current
 * @param {(id: string) => void} open
 */
export function sessionCard(session, current, open) {
  const card = make('button', 'card');
  card.setAttribute('type', 'button');
  if (current) card.setAttribute('aria-current', 'true');
  card.append(make('span', 'name', session.title || 'New session'));
  const meta = describe(session);
  if (meta) card.append(make('span', 'meta', meta));
  const state = STATES[/** @type {'running' | 'asking'} */ (session.status)];
  if (state) card.append(make('span', 'state', state));
  card.addEventListener('click', () => open(session.id));
  const item = make('li');
  item.append(card);
  return item;
}

/**
 * One row of the conversation. A tool call is a chip that shows its detail.
 * @param {Entry} entry
 * @param {(entry: Entry) => void} showDetail
 */
export function logItem(entry, showDetail) {
  const item = make('li', entry.kind);
  if (entry.kind === 'tool') {
    const chip = make('button', 'chip', entry.text);
    chip.setAttribute('type', 'button');
    chip.setAttribute('aria-label', `${entry.text}: show details`);
    chip.addEventListener('click', () => showDetail(entry));
    item.append(chip);
    return item;
  }
  if (entry.kind !== 'agent') {
    item.textContent = entry.text;
    return item;
  }
  for (const block of splitBlocks(entry.text)) {
    if (block.code) {
      item.append(make('pre', undefined, block.text));
    } else {
      item.append(make('div', undefined, block.text));
    }
  }
  return item;
}
