// What the phone knows of Vortex, and how a message from it changes that.

/**
 * @typedef {{ id: string, title: string, project: string, status: 'idle' | 'running' | 'asking', harness?: string, model?: string, account?: string }} Session
 * @typedef {{ id: number, kind: 'user' | 'agent' | 'tool' | 'notice', text: string, detail?: string, status?: 'pending' | 'ok' | 'error' }} Entry
 * @typedef {{ id: string, name: string, description?: string }} Choice
 * @typedef {{ id: string, name: string, description?: string, efforts?: Choice[] }} ModelChoice
 * @typedef {{ id: string, name: string, accounts?: Choice[] }} Harness
 * @typedef {{
 *   session: string, harness?: string, model?: string, models?: ModelChoice[], effort?: string,
 *   mode?: string, modes?: Choice[], account?: string, accounts?: Choice[], running?: boolean,
 *   harnesses?: Harness[]
 * }} Controls
 * @typedef {{ header: string, text: string, multi_select?: boolean, options?: Choice[] }} Question
 * @typedef {{ session: string, request: string, title: string, detail: string, questions?: Question[] }} Permission
 * @typedef {
 *   | { type: 'hello', protocol: number, vortex: string }
 *   | { type: 'theme', name: string, light: Record<string, unknown>, dark: Record<string, unknown> }
 *   | { type: 'sessions', sessions: Session[] }
 *   | { type: 'entries', session: string, replace: boolean, entries: Entry[] }
 *   | ({ type: 'permission' } & Permission)
 *   | ({ type: 'controls' } & Controls)
 *   | { type: 'refused', text: string }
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

/** What a session is called on a card: its harness, model and account. */
export function describe(/** @type {import('./state.js').Session} */ session) {
  return [session.project, session.harness, session.model, session.account]
    .filter(Boolean)
    .join(' · ');
}

/**
 * The session to show: the one already shown if it is still there, else the
 * one that asks, else the first. The app opens on a chat, not on a list.
 * @param {Session[]} sessions
 * @param {string | null} watching
 * @returns {string | null}
 */
export function pickSession(sessions, watching) {
  if (watching && sessions.some((session) => session.id === watching)) return watching;
  return (sessions.find((session) => session.status === 'asking') ?? sessions[0])?.id ?? null;
}

/** @typedef {{ model?: string, effort?: string, mode?: string, account?: string }} Chosen */

/**
 * What the controls show: Vortex's, with what the phone chose and Vortex has
 * not confirmed on top. Choosing another model drops an effort the new one
 * does not take, as Vortex does.
 * @param {Controls} controls
 * @param {Chosen} chosen
 * @returns {Required<Chosen>}
 */
export function shown(controls, chosen) {
  const model = chosen.model ?? controls.model ?? '';
  const efforts = controls.models?.find((one) => one.id === model)?.efforts ?? [];
  let effort = chosen.effort ?? controls.effort ?? '';
  if (efforts.length > 0 && !efforts.some((one) => one.id === effort)) effort = efforts[0]?.id ?? '';
  return {
    model,
    effort,
    mode: chosen.mode ?? controls.mode ?? '',
    account: chosen.account ?? controls.account ?? '',
  };
}

/**
 * The first session that was not there before a new one was asked for.
 * @param {ReadonlySet<string>} before
 * @param {Session[]} sessions
 * @returns {string | null}
 */
export function newSessionIn(before, sessions) {
  return sessions.find((session) => !before.has(session.id))?.id ?? null;
}

/**
 * What to send for the answers to a question: the person's own words if they
 * wrote any, else the choices joined with ", " in the order they are offered.
 * @param {Question} question
 * @param {ReadonlySet<string>} chosen  option ids
 * @param {string} own
 */
export function answerOf(question, chosen, own) {
  if (own.trim() !== '') return own.trim();
  return (question.options ?? [])
    .filter((option) => chosen.has(option.id))
    .map((option) => option.name)
    .join(', ');
}

/** Whether a sheet may be opened over the chat now, or must wait as a banner. */
export function mayInterrupt(/** @type {string | null} */ openSheet) {
  return openSheet === null;
}
