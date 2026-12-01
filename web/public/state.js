// What the phone knows of Vortex, and how a message from it changes that.

/**
 * @typedef {{ id: string, title: string, project: string, status: 'idle' | 'running' | 'asking', harness?: string, model?: string, account?: string }} Session
 * @typedef {{ id: number, kind: 'user' | 'agent' | 'tool' | 'notice', text: string, detail?: string }} Entry
 * @typedef {{ session: string, request: string, title: string, detail: string }} Permission
 * @typedef {
 *   | { type: 'hello', protocol: number, vortex: string }
 *   | { type: 'theme', name: string, light: Record<string, unknown>, dark: Record<string, unknown> }
 *   | { type: 'sessions', sessions: Session[] }
 *   | { type: 'entries', session: string, replace: boolean, entries: Entry[] }
 *   | ({ type: 'permission' } & Permission)
 * } ToPhone
 */

/** Entries kept per session, so a long run does not fill the phone. */
export const MAX_ENTRIES = 500;

/**
 * Adds or replaces entries, in the order they were first seen.
 * @param {Entry[]} current
 * @param {Entry[]} incoming
 * @param {boolean} replace  `incoming` is the whole transcript
 * @returns {Entry[]}
 */
export function mergeEntries(current, incoming, replace) {
  const merged = replace ? [] : [...current];
  for (const entry of incoming) {
    const at = merged.findIndex((have) => have.id === entry.id);
    if (at >= 0) merged[at] = entry;
    else merged.push(entry);
  }
  return merged.slice(-MAX_ENTRIES);
}

/**
 * Reads the pairing out of a link's fragment.
 * @param {string} fragment  `location.hash`
 * @returns {{ room: string, key: string } | null}
 */
export function parseFragment(fragment) {
  const params = new URLSearchParams(fragment.replace(/^#/, ''));
  const room = params.get('room');
  const key = params.get('key');
  if (params.get('v') !== '1' || !room || !key) return null;
  if (!/^[A-Za-z0-9_-]{22}$/.test(room) || !/^[A-Za-z0-9_-]{43}$/.test(key)) return null;
  return { room, key };
}

/** The protocol this app speaks; Vortex says its own in `hello`. */
export const PROTOCOL = 1;

/**
 * The parts of a message that are plain text and the parts that are code, so
 * code is shown apart. Nothing here makes markup.
 * @param {string} text
 * @returns {{ code: boolean, text: string }[]}
 */
export function splitBlocks(text) {
  /** @type {{ code: boolean, text: string }[]} */
  const blocks = [];
  const parts = text.split('```');
  parts.forEach((part, index) => {
    // An odd part is code only if its fence closes; an unclosed one stays as typed.
    const closed = index % 2 === 1 && index < parts.length - 1;
    if (closed) {
      blocks.push({ code: true, text: part.replace(/^[^\n]*\n/, '').replace(/\n$/, '') });
      return;
    }
    const plain = index % 2 === 1 ? '```' + part : part;
    const last = blocks[blocks.length - 1];
    if (last && !last.code) last.text += plain;
    else blocks.push({ code: false, text: plain });
  });
  return blocks
    .map((block) => (block.code ? block : { ...block, text: block.text.trim() }))
    .filter((block) => block.code || block.text !== '');
}

/** What a session is called on a card: its harness, model and account. */
export function describe(/** @type {import('./state.js').Session} */ session) {
  return [session.project, session.harness, session.model, session.account]
    .filter(Boolean)
    .join(' · ');
}
