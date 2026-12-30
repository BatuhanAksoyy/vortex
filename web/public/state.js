// What the phone knows of Vortex, and how a message from it changes that.

/**
 * @typedef {{ id: string, conversation?: string, title: string, project: string, status: 'idle' | 'running' | 'asking', harness?: string, model?: string, account?: string, ended?: 'done' | 'failed' | 'limited' | 'signed_out', said?: string, at?: number, unasked?: boolean, starts_in?: string, starts_on?: StartsOn }} Session
 * @typedef {{ harness: string, account?: string }} StartsOn  what a session started there runs on by itself
 * @typedef {{ id: string, name: string, place: string, starts_on?: StartsOn }} ProjectChoice
 * @typedef {{ id: number, kind: 'user' | 'agent' | 'tool' | 'subagent' | 'thought' | 'notice', text: string, detail?: string, status?: 'pending' | 'ok' | 'error', pictures?: { media_type: string, bytes: number }[], at?: number, cut?: boolean, edit?: boolean, files?: string[], short?: boolean }} Entry  `short` is the phone's own: Vortex sends no more of it
 * @typedef {{ id: string, name: string, description?: string }} Choice
 * @typedef {{ id: string, name: string, description?: string, efforts?: Choice[] }} ModelChoice
 * @typedef {{ id: string, name: string, accounts?: Choice[] }} Harness
 * @typedef {{
 *   session: string, harness?: string, model?: string, models?: ModelChoice[], effort?: string,
 *   mode?: string, mode_name?: string, unasked?: boolean, modes?: Choice[], account?: string, accounts?: Choice[], running?: boolean, working?: string, started_at?: number,
 *   harnesses?: Harness[], limit?: string, limit_opens_at?: number, cut_off?: boolean,
 *   waiting?: Choice[],
 * }} Controls
 * @typedef {{ name: string, title?: string, value: string, percent?: number, notes?: string[], resets_at?: number }} Meter
 * @typedef {{ name: string, description?: string, hint?: string, aliases?: string[] }} Command
 * @typedef {{ id: string, name: string, detail?: string, usual?: boolean, meters?: Meter[], limit?: string }} AccountUsage
 * @typedef {{ id: string, name: string, accounts?: AccountUsage[] }} HarnessAccounts
 * @typedef {{ header: string, text: string, multi_select?: boolean, options?: Choice[] }} Question
 * @typedef {{ session: string, request: string, title: string, detail: string, edit?: boolean, questions?: Question[], yes?: string, no?: string, lasting?: string, allows?: string, note?: boolean }} Permission
 * @typedef {{ path: string, letter: string, added: number, removed: number, conflicted?: boolean }} ChangedFile
 * @typedef {{ session: string, branch: string, files: ChangedFile[], ahead?: number, pushes?: boolean, protected?: boolean }} Changes
 * @typedef {{ entry: number, depth: number, name: string, status: 'pending' | 'ok' | 'error', says: string, stops?: boolean }} AgentRow
 * @typedef {{ number: number, name: string, status?: 'pending' | 'ok' | 'error', says: string, lines: string }} TerminalRow
 * @typedef {
 *   | { type: 'hello', protocol: number, vortex: string, receipts?: boolean }
 *   | { type: 'received', receipt: string, taken: boolean }
 *   | { type: 'theme', name: string, light: Record<string, unknown>, dark: Record<string, unknown> }
 *   | { type: 'sessions', sessions: Session[], harnesses?: Harness[], projects?: ProjectChoice[], closes?: boolean }
 *   | { type: 'entries', session: string, replace: boolean, entries: Entry[], more?: boolean }
 *   | ({ type: 'permission' } & Permission)
 *   | ({ type: 'controls' } & Controls)
 *   | { type: 'meters', session: string, meters: Meter[] }
 *   | { type: 'commands', session: string, commands: Command[] }
 *   | { type: 'accounts', harnesses: HarnessAccounts[] }
 *   | { type: 'themes', themes: { name: string, look: 'light' | 'dark', palette: Record<string, string> }[] }
 *   | { type: 'earlier', session: string, entries: Entry[], done: boolean }
 *   | { type: 'page', session: string, key: string, title: string, text: string, cut?: boolean, picture?: { entry: number, media_type: string, bytes: number } }
 *   | ({ type: 'changes' } & Changes)
 *   | { type: 'agents', session: string, agents: AgentRow[] }
 *   | { type: 'terminals', session: string, terminals: TerminalRow[] }
 *   | { type: 'done', text: string }
 *   | { type: 'history', session: string, commits: { id: string, subject: string, author: string, date: string, refs?: string[] }[] }
 *   | { type: 'processes', session: string, processes: ProcessRow[], more: number }
 *   | { type: 'refused', text: string }
 *   | ({ type: 'picture' } & import('./pictures.js').Piece)
 *   | { type: 'picture_missing', session: string, entry: number, index: number }
 * } ToPhone
 */

/**
 * A process of the session's agent, its figures ready to show; `depth` is
 * how far below the agent it was started.
 * @typedef {{ pid: number, depth: number, name: string, command: string, cpu: string, memory: string, up: string, cwd?: string }} ProcessRow
 */

/** Entries kept per session, so a long run does not fill the phone. */
export const MAX_ENTRIES = 500;

/**
 * Adds or replaces entries, in the order they were first seen.
 * @param {Entry[]} current
 * @param {Entry[]} incoming
 * @param {boolean} replace  `incoming` is the whole transcript
 * @param {number} keep  how many of the latest entries stay; more than `MAX_ENTRIES` once earlier ones were asked for
 * @returns {Entry[]}
 */
export function mergeEntries(current, incoming, replace, keep = MAX_ENTRIES) {
  const merged = replace ? [] : [...current];
  for (const entry of incoming) {
    const at = merged.findIndex((have) => have.id === entry.id);
    if (at >= 0) merged[at] = entry;
    else merged.push(entry);
  }
  return merged.slice(-keep);
}

/**
 * Puts entries older than the ones kept in front of them, those already
 * there left as they are.
 * @param {Entry[]} current
 * @param {Entry[]} earlier  in order, all older than `current`'s first
 * @returns {Entry[]}
 */
export function prependEarlier(current, earlier) {
  const have = new Set(current.map((entry) => entry.id));
  return [...earlier.filter((entry) => !have.has(entry.id)), ...current];
}

/**
 * Whether to ask Vortex for older rows: the reader is at the top of what the
 * phone keeps, it keeps as many as it may (so there may be more), and
 * nothing was asked that has not been answered.
 * @param {{ scrollTop: number, kept: number, keep: number, exhausted: boolean, asking: boolean }} view
 */
export function wantsEarlier(view) {
  return !view.exhausted && !view.asking && view.kept > 0 && view.kept >= view.keep && view.scrollTop < 300;
}

/**
 * Puts together a transcript Vortex sends whole in several messages, so the
 * phone never shows its first part alone (the log would fall back to the
 * oldest rows, then run down to the end). What to merge now, or null while
 * more is to come.
 * @param {Map<string, Entry[]>} incoming  the parts so far, by session
 * @param {{ session: string, replace: boolean, entries: Entry[], more?: boolean }} message
 * @returns {{ entries: Entry[], replace: boolean } | null}
 */
export function gather(incoming, message) {
  const whole = message.replace ? [] : incoming.get(message.session);
  if (!whole) return { entries: message.entries, replace: false };
  whole.push(...message.entries);
  if (message.more) {
    incoming.set(message.session, whole);
    return null;
  }
  incoming.delete(message.session);
  return { entries: whole, replace: true };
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

/**
 * Reads the invitation out of a link's fragment: what a QR code carries.
 * @param {string} fragment
 * @returns {{ room: string, key: string } | null}
 */
export function parseInvite(fragment) {
  const params = new URLSearchParams(fragment.replace(/^#/, ''));
  const room = params.get('i');
  const key = params.get('k');
  if (params.get('v') !== '2' || !room || !key) return null;
  if (!/^[A-Za-z0-9_-]{22}$/.test(room) || !/^[A-Za-z0-9_-]{43}$/.test(key)) return null;
  return { room, key };
}

/** How long the phone waits for Vortex to allow it, a little over an invitation's life. */
export const INVITE_WAIT = 6 * 60 * 1000;

/**
 * What the working row says while a turn runs: the verb Vortex's own row
 * shows for it, with an ellipsis, or a plain "Working" from a Vortex that
 * does not say; nothing while nothing runs.
 * @param {{ running?: boolean, working?: string } | null | undefined} controls
 */
export function workingWords(controls) {
  if (!controls?.running) return '';
  return `${controls.working || 'Working'}\u2026`;
}

/**
 * A running turn's time, as the desktop words a finished one (`12s`, `1m 12s`,
 * `1h 2m`) but in whole seconds, since a clock that ticks says "4.0s, 5.0s".
 * @param {number} ms
 */
export function elapsedWords(ms) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
  return `${Math.floor(seconds / 3600)}h ${Math.floor(seconds / 60) % 60}m`;
}

/** A turn older than this is not believed: the clocks of the two devices disagree. */
const LONGEST_TURN = 24 * 3600 * 1000;

/**
 * How long the turn has run, from when Vortex says it began: nothing while no
 * turn runs or from a Vortex that does not say. A phone clock behind Vortex's
 * reads 0s rather than a negative time.
 * @param {{ running?: boolean, started_at?: number } | null | undefined} controls
 * @param {number} now Milliseconds since the epoch.
 */
export function turnClock(controls, now) {
  if (!controls?.running || !controls.started_at) return '';
  const ran = now - controls.started_at;
  return ran > LONGEST_TURN ? '' : elapsedWords(ran);
}

/** The protocol this app speaks; Vortex says its own in `hello`. */
export const PROTOCOL = 1;

/**
 * What a session is called on a card: its harness, model and account, and
 * its project unless that is the heading the card sits under. Separate
 * words, which are drawn with room between them, never joined by a mark.
 * @param {import('./state.js').Session} session
 * @returns {string[]}
 */
export function describeParts(session, withProject = true) {
  return /** @type {string[]} */ ([withProject ? session.project : '', session.harness, session.model, session.account].filter(Boolean));
}

/**
 * What closing `session` ends on the computer.
 * @param {Pick<Session, 'status'>} session
 */
export function closingNote(session) {
  const ends = session.status === 'idle' ? 'Its terminals end on the computer.' : 'It is still at work: this stops its agent and ends its terminals.';
  return `${ends} It stays in the list of sessions in Vortex.`;
}

/**
 * The sessions of each project, projects in the order they first appear. In
 * a project the ones that wait for the person come first.
 * @param {Session[]} sessions
 * @returns {{ project: string, sessions: Session[] }[]}
 */
export function groupByProject(sessions) {
  /** @type {Map<string, Session[]>} */
  const groups = new Map();
  for (const session of sessions) {
    const group = groups.get(session.project) ?? [];
    group.push(session);
    groups.set(session.project, group);
  }
  const waiting = (/** @type {Session} */ session) => (session.status === 'asking' ? 0 : 1);
  return [...groups].map(([project, list]) => ({ project, sessions: list.toSorted((a, b) => waiting(a) - waiting(b)) }));
}

/**
 * The projects a session may be started in that have none open: of those
 * with the name of an open one the first is that one, as Vortex lists the
 * latest first.
 * @param {ProjectChoice[]} projects
 * @param {Session[]} sessions
 */
export function otherProjects(projects, sessions) {
  const open = new Set(sessions.map((session) => session.project));
  return projects.filter((project) => !open.delete(project.name));
}

/**
 * The mark at the end of a session's row: what it is doing, or how what it
 * did last ended while nobody has looked; its name is for a screen reader.
 * @param {Session} session
 * @returns {{ name: string, icon: string, kind: string } | null}
 */
export function markOf(session) {
  if (session.status === 'asking') return { name: 'Waiting for you', icon: 'circle-alert', kind: 'asking' };
  if (session.status === 'running') return { name: 'Working', icon: 'loader-circle', kind: 'running' };
  switch (session.ended) {
    case 'done': return { name: 'Finished, not opened since', icon: 'circle-check', kind: 'done' };
    case 'failed': return { name: 'Stopped by an error', icon: 'circle-x', kind: 'failed' };
    case 'limited': return { name: 'Stopped at a usage limit', icon: 'hourglass', kind: 'limited' };
    case 'signed_out': return { name: 'Signed out', icon: 'log-in', kind: 'signed_out' };
    default: return null;
  }
}

/**
 * A harness's accounts to choose from, its usual sign-in first: Vortex names
 * it once there is another, and before that it is only called the default.
 * @param {Choice[] | undefined} accounts
 * @returns {Choice[]}
 */
export function withUsual(accounts = []) {
  return accounts.some((account) => account.id === '') ? accounts : [{ id: '', name: 'Default sign-in' }, ...accounts];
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

/**
 * The request to show of those `asks` holds by session, the oldest first:
 * the one `shown` while its sheet is `open` or nothing new came, then the
 * one that just came, then the oldest.
 * @param {ReadonlyMap<string, Permission>} asks
 * @param {Permission | null} shown
 * @param {boolean} open
 * @param {Permission} [fresh]
 * @returns {Permission | null}
 */
export function askToShow(asks, shown, open, fresh) {
  const still = shown !== null && asks.get(shown.session)?.request === shown.request;
  if (still && (open || !fresh)) return shown;
  return fresh ?? asks.values().next().value ?? null;
}

/** Whether a sheet may be opened over the chat now, or must wait as a banner. */
export function mayInterrupt(/** @type {string | null} */ openSheet) {
  return openSheet === null;
}

/**
 * What the notifications switch can be, from what the browser says.
 * - `unsupported`: this browser cannot be woken by the relay.
 * - `install`: an iPhone shows the app in a tab; it can be woken only once added to the Home Screen.
 * - `denied`: the person said no in the browser; only they can undo that.
 * - `off` and `on`.
 * @param {{ supported: boolean, installed: boolean, ios: boolean, permission: string, subscribed: boolean }} browser
 * @returns {'unsupported' | 'install' | 'denied' | 'off' | 'on'}
 */
export function notifyStatus(browser) {
  if (!browser.supported) return browser.ios && !browser.installed ? 'install' : 'unsupported';
  if (browser.permission === 'denied') return 'denied';
  return browser.subscribed && browser.permission === 'granted' ? 'on' : 'off';
}

/** What each state of the switch says under it. */
export const NOTIFY_NOTES = {
  unsupported: 'This browser cannot send notifications from Vortex.',
  install: 'Add Vortex to your Home Screen first (Share, then Add to Home Screen), then open it from there.',
  denied: 'Notifications are blocked for this app. Allow them in your phone’s settings.',
  off: 'Vortex can tell you when an agent waits for you, or a turn ends, even when this app is closed. The notification says only that, never what.',
  on: 'On. The notification says only that something happened, never what.',
};

/**
 * The kinds the person wants to be woken for, as saved; both until they say.
 * @param {string | null} saved
 * @returns {{ ask: boolean, done: boolean }}
 */
export function readKinds(saved) {
  try {
    const kept = JSON.parse(saved ?? 'null');
    return { ask: kept?.ask !== false, done: kept?.done !== false };
  } catch {
    return { ask: true, done: true };
  }
}

/** The names Vortex sends the plan's long limit under, by how long it is; an older page knows it by them. */
const LONG_WINDOWS = ['Weekly', 'Monthly', 'Long'];

/** What the plan's limits are called, for a Vortex that sends no `title`. */
const LIMIT_NAMES = /** @type {Record<string, string>} */ ({ 'Current session': '5-hour limit', Weekly: 'Weekly limit', Monthly: 'Monthly limit', Long: 'Long limit' });

/** What a meter is called. */
export function meterName(/** @type {Meter} */ meter) {
  return meter.title ?? LIMIT_NAMES[meter.name] ?? meter.name;
}

/** How long until something, as the desktop writes it: "48m", "2h 18m", "3d 4h". */
export function waitWords(/** @type {number} */ ms) {
  const minutes = Math.max(1, Math.ceil(ms / 60000));
  const hours = Math.floor(minutes / 60);
  if (hours === 0) return `${minutes}m`;
  if (hours < 24) return `${hours}h ${minutes % 60}m`;
  return `${Math.floor(hours / 24)}d ${hours % 24}h`;
}

/**
 * The lines under a meter. When a limit starts over is counted here: the
 * line Vortex sends holds the time alone, which does not age.
 * @param {Meter} meter
 * @param {number} [now]
 * @returns {string[]}
 */
export function meterNotes(meter, now = Date.now()) {
  const notes = meter.notes ?? [];
  const left = (meter.resets_at ?? 0) - now;
  if (left <= 0) return notes;
  return notes.map((note) => (note.startsWith('Resets ') ? `Resets in ${waitWords(left)} (${note.slice('Resets '.length)})` : note));
}

export const CONTEXT_METER = 'Context window';

/** The context window's fill, which the strip below keeps in sight; `undefined` while it is not known. */
export function contextPercent(/** @type {Meter[] | undefined} */ meters) {
  return meters?.find((meter) => meter.name === CONTEXT_METER)?.percent;
}

/**
 * What the usage chip says, as separate words: the session window's share and how full
 * the long window is, the two the desktop keeps in sight, or only "Usage".
 * `short` leaves the names out for a narrow bar.
 * @param {Meter[] | undefined} meters
 * @returns {string[]}
 */
export function meterParts(meters, short = false) {
  const percent = (/** @type {string} */ name) => meters?.find((meter) => meter.name === name)?.percent;
  const marked = (/** @type {string} */ name) => {
    const value = percent(name);
    if (value === undefined) return '';
    const days = meters?.find((meter) => meter.name === name)?.title?.match(/^(\d+)-day/)?.[1];
    return short ? `${value}%` : `${WINDOW_MARKS[name] ?? (days ? `${days}d` : name)} ${value}%`;
  };
  const parts = ['Current session', ...LONG_WINDOWS].map(marked).filter(Boolean);
  return parts.length ? parts : ['Usage'];
}

/**
 * How long each plan window is, as the chip writes it: the bar of a phone has
 * no room for the names. "Long" is a window of no length the phone is told.
 */
const WINDOW_MARKS = /** @type {Record<string, string>} */ ({ 'Current session': '5h', Weekly: '7d', Monthly: '30d' });

/**
 * The meters that are not the plan's: Vortex sends them in the same list,
 * and an older phone, which knows no better, shows them with the usage.
 */
const DETAIL_METERS = ['Subagents', 'Resources', 'Git', 'Terminals'];

/** The plan's limits, which stand first in the usage sheet. */
export function limitMeters(/** @type {Meter[] | undefined} */ meters) {
  return (meters ?? []).filter((meter) => meter.name in LIMIT_NAMES);
}

/** The meters of the usage sheet: what the plan, the context and the cache say. */
export function usageMeters(/** @type {Meter[] | undefined} */ meters) {
  return (meters ?? []).filter((meter) => !DETAIL_METERS.includes(meter.name));
}

/** The meters of the details sheet: the subagents, the processes, the terminals and the repository. */
export function detailMeters(/** @type {Meter[] | undefined} */ meters) {
  return (meters ?? []).filter((meter) => DETAIL_METERS.includes(meter.name));
}

/**
 * The few words a chip at the end of the chips row says of a detail meter,
 * as the desktop's buttons do: the subagents or the terminals running of
 * all, the processes, the branch.
 * @param {Meter} meter
 */
export function chipWord(meter) {
  if (meter.name === 'Subagents' || meter.name === 'Terminals') {
    const [running, total] = meter.value.match(/\d+/g) ?? [];
    return running !== undefined && total !== undefined ? `${running}/${total}` : meter.value;
  }
  if (meter.name === 'Resources') return meter.notes?.[0]?.match(/^\d+/)?.[0] ?? meter.value;
  return meter.value;
}

/**
 * The usage chip's words for a screen reader: the windows' names, which the
 * chip itself writes as their lengths.
 */
export function meterSummary(/** @type {Meter[] | undefined} */ meters) {
  const parts = limitMeters(meters)
    .filter((meter) => meter.percent !== undefined)
    .map((meter) => `${meterName(meter)} ${meter.percent}%`);
  return parts.length ? parts.join(', ') : 'Usage';
}

/**
 * The command name being typed: what follows a leading `/` up to the cursor,
 * while the cursor is still in the message's first word; as the desktop's
 * menu reads it.
 * @param {string} text
 * @param {number} cursor
 * @returns {string | undefined}
 */
export function typedCommand(text, cursor) {
  const head = text.slice(0, cursor);
  if (!head.startsWith('/') || /\s/.test(head)) return undefined;
  return head.slice(1);
}

/**
 * The commands matching `typed`, best first, as the desktop's menu ranks
 * them: an exact name or alias, then names starting with it, aliases
 * starting with it, and names containing it. Ties go alphabetically.
 * @param {Command[]} commands
 * @param {string} typed
 */
export function matchCommands(commands, typed) {
  const want = typed.toLowerCase();
  /** @param {Command} command */
  const rank = (command) => {
    const name = command.name.toLowerCase();
    const aliases = (command.aliases ?? []).map((alias) => alias.toLowerCase());
    if (name === want || aliases.includes(want)) return 0;
    if (name.startsWith(want)) return 1;
    if (aliases.some((alias) => alias.startsWith(want))) return 2;
    if (name.includes(want)) return 3;
    return -1;
  };
  return commands
    .map((command) => ({ command, rank: rank(command) }))
    .filter((one) => one.rank >= 0)
    .sort((a, b) => a.rank - b.rank || a.command.name.toLowerCase().localeCompare(b.command.name.toLowerCase()))
    .map((one) => one.command);
}

/**
 * The message after picking command `name` while typing `text`: its first
 * word becomes `/name`, the rest stays, and the cursor goes after the name
 * and a space, ready for what follows.
 * @param {string} text
 * @param {string} name
 */
export function completeCommand(text, name) {
  const end = text.search(/\s/);
  const rest = end < 0 ? '' : text.slice(end).trimStart();
  const head = `/${name} `;
  return { text: head + rest, cursor: head.length };
}

/**
 * A command the phone answers itself with a sheet of its own, as the
 * desktop opens a panel for it: the usage, the context, or the model list.
 * The rest, `/clear` and `/model <name>` among them, go to Vortex.
 * @param {string} text
 * @returns {'usage' | 'context' | 'model' | undefined}
 */
export function phoneCommand(text) {
  const [typed, ...rest] = text.trim().split(/\s+/);
  if (rest.length > 0) return undefined;
  // A phone's keyboard writes `/Usage`.
  const name = typed.toLowerCase();
  if (name === '/usage' || name === '/cost' || name === '/stats') return 'usage';
  if (name === '/context') return 'context';
  if (name === '/model') return 'model';
  return undefined;
}

/**
 * Whether trying to reach Vortex again now can help: only once the
 * connection to the relay is closed (or never made). While it is open and
 * Vortex is away, the relay is fine and a new socket would change nothing.
 * @param {number | undefined} readyState The socket's, as `WebSocket.readyState`.
 */
export function mayReconnect(readyState) {
  return readyState === undefined || readyState >= 2;
}

/**
 * Reads a pairing link the person pasted or the camera read: the whole link,
 * or only what follows its `#`. A link of another relay is refused, since
 * this app would pair with a room that relay does not have.
 * @param {string} text
 * @param {string} origin The relay this app was served from.
 * @returns {{ room: string, key: string } | { invite: { room: string, key: string } } | { error: string }}
 */
export function readPairingInput(text, origin) {
  const input = text.trim();
  if (!input) return { error: "Paste the pairing link from Vortex." };
  let fragment = input;
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(input)) {
    /** @type {URL} */
    let url;
    try {
      url = new URL(input);
    } catch {
      return { error: 'That is not a link.' };
    }
    if (url.origin !== origin) return { error: 'That link is for another relay. Use the link of the pairing Vortex made for this one.' };
    fragment = url.hash;
  } else if (input.includes('#')) {
    fragment = input.slice(input.indexOf('#'));
  }
  const hash = fragment.startsWith('#') ? fragment : `#${fragment}`;
  const invite = parseInvite(hash);
  if (invite) return { invite };
  const pairing = parseFragment(hash);
  return pairing ?? { error: "That is not a pairing link from Vortex." };
}

/**
 * Whether a sheet let go after being pulled down `offset` px closes: when it
 * is a third of the way down, or the finger was still moving down quickly.
 * @param {number} offset
 * @param {number} height The sheet's height.
 * @param {number} speed The finger's last speed, px per ms, down being positive.
 */
export function dragCloses(offset, height, speed) {
  if (offset <= 0) return false;
  return offset > height / 3 || (speed > 0.5 && offset > 24);
}

/**
 * Where a sheet with a middle and a top height goes when let go at `height`.
 * Below the middle it is a pull towards closing, as for any sheet; from the
 * top a flick down lands on the middle, not on closing.
 * @param {'mid' | 'top'} from The height the drag began at.
 * @param {number} height Where the sheet's top is, as a height in px.
 * @param {number} speed The finger's last speed, px per ms, down being positive.
 * @param {number} mid
 * @param {number} top The middle itself when the content has no more to show.
 * @returns {'close' | 'mid' | 'top'}
 */
export function sheetSnap(from, height, speed, mid, top) {
  if (height < mid) return dragCloses(mid - height, mid, from === 'top' ? 0 : speed) ? 'close' : 'mid';
  if (top <= mid) return 'mid';
  // A flick decides by its direction; a slower pull by where the sheet would be a moment on.
  if (Math.abs(speed) > 0.5) return speed < 0 ? 'top' : 'mid';
  return height - speed * 120 > (mid + top) / 2 ? 'top' : 'mid';
}

/** How long the relay may be reached with nothing from Vortex before home says Vortex is not answering. */
export const SILENT_AFTER = 4000;

/**
 * Which of home's states to draw. A relay not updated yet says nothing of
 * Vortex to a phone, so the evidence is whether a frame of Vortex's has come.
 * @param {{ known: boolean, count: number, unreachable: boolean, heard: boolean, waited: boolean }} facts
 * @returns {'full' | 'empty' | 'unreachable' | 'silent' | 'loading'}
 */
export function homeState({ known, count, unreachable, heard, waited }) {
  if (known) return count > 0 ? 'full' : 'empty';
  if (unreachable) return 'unreachable';
  if (!heard && waited) return 'silent';
  return 'loading';
}

/**
 * What home says in the place of rows, when it has none to show.
 * @param {ReturnType<typeof homeState>} state
 * @param {boolean} startable  whether a session may be started from here
 */
export function homeWords(state, startable) {
  switch (state) {
    case 'empty':
      return startable ? 'No session is open in Vortex. Start one in a recent project.' : 'No session is open in Vortex. Open one there and it appears here.';
    case 'unreachable':
      return 'Not connected. Your sessions appear here once the connection is back.';
    case 'silent':
      return 'Your sessions appear here once Vortex answers.';
    default:
      return '';
  }
}

/** The way to Vortex has to be bad this long before the strip says so: a reconnect that takes a moment is not news. */
export const LINK_QUIET = 1000;

/**
 * What the phone knows of the way to Vortex, and the one line to say about it.
 * @param {{ paired: boolean, readyState: number | undefined, heard: boolean, waited: boolean, lost?: boolean, away?: boolean }} facts  `lost`: a connection ended or failed, and Vortex was not heard since; `away`: the relay says that Vortex is not there
 * @returns {{ phase: 'unpaired' | 'connecting' | 'offline' | 'silent' | 'waiting' | 'online', text: string, retry: boolean }}
 */
export function linkNote({ paired, readyState, heard, waited, lost = false, away = false }) {
  if (!paired) return { phase: 'unpaired', text: 'Not paired', retry: false };
  if (readyState === undefined || readyState === 0) return { phase: 'connecting', text: lost ? 'Reconnecting' : 'Connecting', retry: false };
  if (readyState >= 2) return { phase: 'offline', text: 'Offline, retrying', retry: true };
  if (heard) return { phase: 'online', text: 'Connected', retry: false };
  if (waited || away) {
    return { phase: 'silent', text: 'Vortex is not answering. Open it on your computer and check that remote control is on.', retry: false };
  }
  return { phase: 'waiting', text: 'Waiting for Vortex', retry: false };
}

/** How far a pull moves the page: half the finger's travel, to a limit, so it feels held back. */
const PULL_LIMIT = 88;
/** The page has been pulled this far when letting go refreshes. */
const PULL_ARMED = 56;
/** How long a refresh may take before it is called failed. */
export const REFRESH_FOR = 6000;

/**
 * Where a pull down from the top has taken the page, and whether letting go now refreshes.
 * @param {number} travel How far the finger has moved down from where it began.
 * @returns {{ offset: number, armed: boolean }}
 */
export function pulled(travel) {
  const offset = Math.min(Math.max(travel, 0) / 2, PULL_LIMIT);
  return { offset, armed: offset >= PULL_ARMED };
}

/**
 * What an account's row says about itself, as words side by side: that it is
 * the default sign-in, then its plan.
 * @param {AccountUsage} account
 */
export function accountParts(account) {
  return [account.usual ? 'Default sign-in' : '', account.detail ?? ''].filter((part) => part !== '');
}

/**
 * Whether the composer may send: not while a message is on its way, nor
 * while Vortex says a usage limit stops it, and only with something to send.
 * @param {{ sending: boolean, limit?: string, text: string, files: number }} now
 */
export function mayWrite(now) {
  return !now.sending && !now.limit && (now.text.trim() !== '' || now.files > 0);
}

/**
 * The words of the button that has Vortex send something once the usage limit
 * opens: what is written, else the turn the limit cut off. None without
 * either, or while Vortex does not say when that is.
 * @param {{ limit?: string, limit_opens_at?: number, cut_off?: boolean } | null | undefined} controls
 * @param {boolean} written
 * @param {number} [now]
 */
export function waitOffer(controls, written, now = Date.now()) {
  if (!controls?.limit || !controls.limit_opens_at) return '';
  const at = stampWords(controls.limit_opens_at, now);
  if (written) return `Send at ${at}`;
  return controls.cut_off ? `Continue at ${at}` : '';
}

/**
 * What the settings say of the way to Vortex when it does not answer: whether
 * the relay does, and whether anything from Vortex arrived and could be read.
 * @param {{ now: number, lastPong: number, read: number, unreadable: number }} facts
 */
export function linkFacts({ now, lastPong, read, unreadable }) {
  const ago = Math.max(0, Math.round((now - lastPong) / 1000));
  return {
    relay: lastPong > 0 ? `Answered ${ago}s ago` : 'Not heard yet',
    frames: `${read} read, ${unreadable} unreadable`,
  };
}

/**
 * Whether the pinned message holds more than the line it shows: more lines,
 * or a first line the width cut off.
 * @param {string} text
 * @param {boolean} clipped
 */
export function pinnedHidesText(text, clipped) {
  return clipped || text.split('\n').filter((line) => line.trim() !== '').length > 1;
}

/** Where a session's unsent message is kept; one key each, so a session never reads another's. */
const DRAFT_PREFIX = 'vortex-remote-draft:';
/** A draft nobody came back to is dropped after this long, so the store does not grow for ever. */
export const DRAFT_LIFE = 30 * 24 * 60 * 60 * 1000;

/**
 * The unsent messages of the sessions, in `localStorage`'s own shape. They
 * live there, not in memory, because the page is reloaded by an update and
 * dropped by the system while the app is in the background.
 * @typedef {{ getItem(key: string): string | null, setItem(key: string, value: string): void, removeItem(key: string): void, key(index: number): string | null, readonly length: number }} KeyStore
 */

/**
 * What a session goes by for as long as there is one: its conversation. Its
 * id is another once Vortex starts again, and all there is until something
 * was said or with a Vortex that does not tell the conversation.
 * @param {{ id: string, conversation?: string }} session
 */
export function lastingId(session) {
  return session.conversation ? `conversation:${session.conversation}` : session.id;
}

/**
 * Where the session called `id` before goes on, once it is not listed any
 * more: under another id after Vortex started again.
 * @param {Session[]} sessions
 * @param {string | undefined} conversation
 */
export function goesOnAs(sessions, conversation) {
  return conversation ? sessions.find((session) => session.conversation === conversation) : undefined;
}

/**
 * Who a draft was written for. A session's id is only Vortex's own count of
 * the chats it has open, so after Vortex restarts the same id can be another
 * chat; the draft is shown only to one that still has the same project,
 * harness and title. A conversation is the same one whatever it is called.
 * @param {{ id: string, conversation?: string, project: string, harness?: string, title: string }} session
 */
export function draftOwner(session) {
  if (session.conversation) return session.conversation;
  return [session.id, session.project, session.harness ?? '', session.title].join('\u0000');
}

/** The draft kept for `session` (see `draftOwner`), or an empty string. */
export function readDraft(/** @type {KeyStore} */ store, /** @type {string} */ session, /** @type {string} */ owner, now = Date.now()) {
  try {
    const kept = JSON.parse(store.getItem(DRAFT_PREFIX + session) ?? 'null');
    return typeof kept?.text === 'string' && kept.owner === owner && now - kept.at < DRAFT_LIFE ? kept.text : '';
  } catch {
    return '';
  }
}

/** Keeps `text` as the draft of `session`; no text means no draft. */
export function writeDraft(/** @type {KeyStore} */ store, /** @type {string} */ session, /** @type {string} */ owner, /** @type {string} */ text, now = Date.now()) {
  try {
    if (text) store.setItem(DRAFT_PREFIX + session, JSON.stringify({ text, owner, at: now }));
    else store.removeItem(DRAFT_PREFIX + session);
  } catch {
    // A full or blocked store only costs the draft.
  }
}

/** Forgets every draft, or with `now` only the ones past their life. */
export function forgetDrafts(/** @type {KeyStore} */ store, /** @type {number | undefined} */ now = undefined) {
  const keys = Array.from({ length: store.length }, (_, index) => store.key(index)).filter((key) => key?.startsWith(DRAFT_PREFIX));
  for (const key of keys) {
    if (key === null) continue;
    if (now !== undefined && readDraftAt(store, key) > now - DRAFT_LIFE) continue;
    store.removeItem(key);
  }
}

function readDraftAt(/** @type {KeyStore} */ store, /** @type {string} */ key) {
  try {
    return Number(JSON.parse(store.getItem(key) ?? 'null')?.at) || 0;
  } catch {
    return 0;
  }
}

/**
 * When a message was sent: the time as Vortex writes every time, in 24 hours,
 * and the day in the reader's words when it is not today.
 * @param {number} at  milliseconds since the epoch
 * @param {number} [now]
 * @param {{ locale?: string, timeZone?: string }} [where]
 */
export function stampWords(at, now = Date.now(), where = {}) {
  const { locale, timeZone } = where;
  const day = (/** @type {number} */ ms) => new Date(ms).toLocaleDateString(locale, { timeZone });
  const time = new Date(at).toLocaleTimeString(locale, { timeZone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
  if (day(at) === day(now)) return time;
  const date = new Date(at).toLocaleDateString(locale, { timeZone, day: 'numeric', month: 'short' });
  return `${date} ${time}`;
}

/**
 * What is copied into the message box as a quotation: each line marked, and
 * a blank line after it to write under.
 * @param {string} draft  what the box holds
 * @param {string} words
 */
export function quoteInto(draft, words) {
  const quoted = words.trim().split('\n').map((line) => (line.trim() === '' ? '>' : `> ${line}`)).join('\n');
  return `${draft.trim() === '' ? '' : `${draft.trimEnd()}\n\n`}${quoted}\n\n`;
}

/** What a file is read as on the phone, by its name. */
export function fileKind(/** @type {string} */ name) {
  return /\.(md|markdown|mdx)$/i.test(name) ? 'markdown' : 'text';
}

/** The last part of a path, as a file is called. */
export function baseName(/** @type {string} */ path) {
  return path.split('/').filter(Boolean).pop() ?? path;
}

/**
 * What the button that pushes says: how many commits go, when they can be
 * counted.
 * @param {Pick<Changes, 'ahead'>} changes
 */
export function pushWords(changes) {
  return changes.ahead ? `Push (${changes.ahead})` : 'Push';
}

/** What a mode the phone cannot choose is, for the top of the mode sheet; nothing for one it can. */
export function modeWarning(/** @type {Controls} */ controls) {
  const offered = controls.modes?.some((mode) => mode.id === controls.mode);
  if (offered || !controls.mode_name) return '';
  return controls.unasked ? `${controls.mode_name}, set in Vortex. Runs everything without asking.` : `${controls.mode_name}, set in Vortex.`;
}
