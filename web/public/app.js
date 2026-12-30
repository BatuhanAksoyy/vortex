// The phone app: pairs from the link in the QR code, then follows Vortex's
// sessions through the relay, in Vortex's own colors. Everything the relay
// carries is encrypted.

import { Channel, fromBase64Url } from './channel.js';
import { claimText, deviceName, newNonce, openGrant, pairCode } from './invite.js';
import {
  PROTOCOL,
  MAX_ENTRIES,
  answerOf,
  closingNote,
  describeParts,
  groupByProject,
  mayInterrupt,
  gather,
  mergeEntries,
  prependEarlier,
  wantsEarlier,
  homeState,
  homeWords,
  pulled,
  REFRESH_FOR,
  linkFacts,
  linkNote,
  LINK_QUIET,
  mayReconnect,
  SILENT_AFTER,
  askToShow,
  accountParts,
  limitMeters,
  mayWrite,
  draftOwner,
  goesOnAs,
  lastingId,
  forgetDrafts,
  detailMeters,
  chipWord,
  completeCommand,
  matchCommands,
  phoneCommand,
  typedCommand,
  CONTEXT_METER,
  contextPercent,
  meterParts,
  meterSummary,
  usageMeters,
  waitOffer,
  NOTIFY_NOTES,
  newSessionIn,
  otherProjects,
  modeWarning,
  quoteInto,
  fileKind,
  baseName,
  withUsual,
  notifyStatus,
  INVITE_WAIT,
  parseFragment,
  parseInvite,
  pinnedHidesText,
  readPairingInput,
  readDraft,
  readKinds,
  shown,
  stampWords,
  turnClock,
  workingWords,
  writeDraft,
} from './state.js';
import * as notify from './notify.js';
import { canScan, scan } from './scan.js';
import { dragToClose, resetDetent } from './sheet-drag.js';
import { applyVars, CHOICE_KEY, keepVars, readChoice, readScheme, setScheme, SCHEME_KEY, themeVars, wornVars } from './theme.js';
import { Pictures, MAX_PICTURE, keyOf } from './pictures.js';
import { piecesOf, prepare, refusal, uploadId } from './uploads.js';
import { GitPage } from './git.js';
import { plainText } from './md.js';
import { TerminalList, agentList, commitList, processList, subagentList } from './pages.js';
import { Log, button, choiceGroup, copyButton, diffLines, fillMeta, icon, make, markdown, meterView, projectCard, sessionCard } from './views.js';

/** @typedef {import('./state.js').Session} Session */
/** @typedef {import('./state.js').Entry} Entry */
/** @typedef {import('./state.js').Permission} Permission */
/** @typedef {import('./state.js').Controls} Controls */
/** @typedef {import('./state.js').Choice} Choice */
/** The detail meters the details sheet shows, one at a time. @typedef {'Subagents' | 'Resources' | 'Terminals' | 'Git'} DetailTopic */
/** The chat's settings, each with a chip and a sheet of its own. @typedef {'model' | 'effort' | 'mode' | 'account'} ControlKind */

const STORAGE = 'vortex-remote-pairing';
const KINDS_KEY = 'vortex-remote-notify';
const RETRY_FIRST = 1000;
const RETRY_LAST = 30000;
const PHONE_PING_EVERY = 15000;
const PHONE_SILENCE_LIMIT = 45000;
/** Within this many pixels of the end counts as following it. Small: a reader who has moved up is not pulled back. */
const NEAR_END = 24;
/** After the reader's last scroll, the app does not move the log for this long (ms): setting it ends a phone's momentum. */
const SETTLE = 200;
/** How often a running terminal's lines are asked for while its sheet is open (ms): each answer costs the relay a message. */
const TERMINALS_EVERY = 3000;
/** From this share of the context window on (%), the usage sheet offers to compact it, as the desktop does. */
const NEARLY_FULL = 70;
/** From here the sessions stand beside the chat, and a sheet at its side; style.css has the same width. */
const WIDE = window.matchMedia('(min-width: 56.25rem)');
const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** @template {HTMLElement} T @param {string} id @param {new () => T} type @returns {T} */
function find(id, type) {
  const element = document.getElementById(id);
  if (!(element instanceof type)) throw new Error(`#${id} is missing`);
  return element;
}

const ui = {
  title: find('title', HTMLElement),
  subtitle: find('subtitle', HTMLElement),
  status: find('status', HTMLElement),
  top: find('top', HTMLElement),
  bar: find('bar', HTMLElement),
  link: find('link', HTMLElement),
  linkText: find('link-text', HTMLElement),
  back: find('back', HTMLButtonElement),
  home: find('home', HTMLElement),
  groups: find('groups', HTMLElement),
  settings: find('settings', HTMLElement),
  tabs: find('tabs', HTMLElement),
  accounts: find('accounts', HTMLElement),
  accountsList: find('accounts-list', HTMLElement),
  accountsEmpty: find('accounts-empty', HTMLElement),
  limit: find('limit', HTMLElement),
  limitText: find('limit-text', HTMLElement),
  limitSwitch: find('limit-switch', HTMLButtonElement),
  limitWait: find('limit-wait', HTMLButtonElement),
  side: find('side', HTMLElement),
  nothing: find('nothing', HTMLElement),
  projects: find('projects', HTMLElement),
  waiting: find('waiting', HTMLElement),
  tabAccounts: find('tab-accounts', HTMLButtonElement),
  tabHome: find('tab-home', HTMLButtonElement),
  tabSettings: find('tab-settings', HTMLButtonElement),
  tabDot: find('tab-dot', HTMLElement),
  pair: find('pair', HTMLElement),
  invite: find('invite', HTMLElement),
  inviteTitle: find('invite-title', HTMLElement),
  inviteText: find('invite-text', HTMLElement),
  inviteCode: find('invite-code', HTMLElement),
  inviteNote: find('invite-note', HTMLElement),
  inviteGo: find('invite-go', HTMLButtonElement),
  inviteCancel: find('invite-cancel', HTMLButtonElement),
  reconnect: find('reconnect', HTMLButtonElement),
  scan: find('scan', HTMLButtonElement),
  enter: find('enter', HTMLButtonElement),
  manual: find('manual', HTMLFormElement),
  manualLink: find('manual-link', HTMLTextAreaElement),
  pairError: find('pair-error', HTMLElement),
  scanSheet: find('scan-sheet', HTMLDialogElement),
  scanVideo: find('scan-video', HTMLVideoElement),
  usageChip: find('usage-chip', HTMLButtonElement),
  chipRow: find('chip-row', HTMLElement),
  agentsChip: find('agents-chip', HTMLButtonElement),
  processesChip: find('processes-chip', HTMLButtonElement),
  terminalsChip: find('terminals-chip', HTMLButtonElement),
  gitChip: find('git-chip', HTMLButtonElement),
  contextChip: find('context-chip', HTMLButtonElement),
  empty: find('empty', HTMLElement),
  loading: find('loading', HTMLElement),
  pull: find('pull', HTMLElement),
  refresh: find('refresh', HTMLButtonElement),
  chat: find('chat', HTMLElement),
  banner: find('ask-banner', HTMLButtonElement),
  bannerText: find('ask-banner-text', HTMLElement),
  log: find('log', HTMLElement),
  jump: find('jump', HTMLButtonElement),
  pinnedBox: find('pinned-box', HTMLElement),
  pinned: find('pinned', HTMLButtonElement),
  earlier: find('earlier', HTMLElement),
  pinnedFull: find('pinned-full', HTMLElement),
  pinnedMore: find('pinned-more', HTMLButtonElement),
  stop: find('stop', HTMLButtonElement),
  working: find('working', HTMLElement),
  workingText: find('working-text', HTMLElement),
  workingClock: find('working-clock', HTMLElement),
  pictureSheet: find('picture-sheet', HTMLDialogElement),
  pictureView: find('picture-view', HTMLImageElement),
  scroll: find('scroll', HTMLElement),
  dock: find('dock', HTMLElement),
  chips: find('chips', HTMLElement),
  commands: find('commands', HTMLElement),
  toast: find('toast', HTMLElement),
  composer: find('composer', HTMLFormElement),
  message: find('message', HTMLTextAreaElement),
  send: find('send', HTMLButtonElement),
  attach: find('attach', HTMLButtonElement),
  attachInput: find('attach-input', HTMLInputElement),
  attachments: find('attachments', HTMLElement),
  detailSheet: find('detail-sheet', HTMLDialogElement),
  detailTitle: find('detail-title', HTMLElement),
  detailStatus: find('detail-status', HTMLElement),
  detailBody: find('detail-body', HTMLElement),
  detailActions: find('detail-actions', HTMLElement),
  detailNote: find('detail-note', HTMLElement),
  messageSheet: find('message-sheet', HTMLDialogElement),
  messageActions: find('message-actions', HTMLElement),
  permissionSheet: find('permission-sheet', HTMLDialogElement),
  permissionTitle: find('permission-title', HTMLElement),
  permissionSession: find('permission-session', HTMLElement),
  permissionDetail: find('permission-detail', HTMLElement),
  permissionConfirm: find('permission-confirm', HTMLElement),
  permissionUnsent: find('permission-unsent', HTMLElement),
  permissionBlind: find('permission-blind', HTMLElement),
  permissionNote: find('permission-note', HTMLElement),
  permissionNoteText: find('permission-note-text', HTMLInputElement),
  permissionAllows: find('permission-allows', HTMLElement),
  allowSession: find('allow-session', HTMLButtonElement),
  allow: find('allow', HTMLButtonElement),
  deny: find('deny', HTMLButtonElement),
  questionsSheet: find('questions-sheet', HTMLDialogElement),
  questionsSession: find('questions-session', HTMLElement),
  questionsForm: find('questions-form', HTMLFormElement),
  questionsUnsent: find('questions-unsent', HTMLElement),
  sendAnswers: find('send-answers', HTMLButtonElement),
  controlsSheet: find('controls-sheet', HTMLDialogElement),
  controlsBody: find('controls-body', HTMLElement),
  controlsTitle: find('controls-sheet-title', HTMLElement),
  usageSheet: find('usage-sheet', HTMLDialogElement),
  usageBody: find('usage-body', HTMLElement),
  detailsSheet: find('details-sheet', HTMLDialogElement),
  detailsTitle: find('details-sheet-title', HTMLElement),
  detailsBody: find('details-body', HTMLElement),
  sessionMore: find('session-more', HTMLButtonElement),
  sessionSheet: find('session-sheet', HTMLDialogElement),
  sessionTitle: find('session-sheet-title', HTMLElement),
  sessionCloseNote: find('session-close-note', HTMLElement),
  sessionClose: find('session-close', HTMLButtonElement),
  newSheet: find('new-sheet', HTMLDialogElement),
  newWhere: find('new-where', HTMLElement),
  newBody: find('new-body', HTMLElement),
  startSession: find('start-session', HTMLButtonElement),
  themeNote: find('theme-note', HTMLElement),
  themesSetting: find('themes-setting', HTMLElement),
  themesLight: find('themes-light', HTMLElement),
  themesDark: find('themes-dark', HTMLElement),
  factConnection: find('fact-connection', HTMLElement),
  factVortex: find('fact-vortex', HTMLElement),
  factApp: find('fact-app', HTMLElement),
  factRelay: find('fact-relay', HTMLElement),
  factFrames: find('fact-frames', HTMLElement),
  factPush: find('fact-push', HTMLElement),
  update: find('update', HTMLButtonElement),
  unpair: find('unpair', HTMLButtonElement),
  notifyOn: find('notify-on', HTMLInputElement),
  notifyKinds: find('notify-kinds', HTMLElement),
  notifyAsk: find('notify-ask', HTMLInputElement),
  notifyDone: find('notify-done', HTMLInputElement),
  notifyNote: find('notify-note', HTMLElement),
};

const state = {
  /** Which screen is shown: the sessions, the accounts, the settings, or a chat over the sessions. */
  /** @type {'home' | 'accounts' | 'settings' | 'chat'} */ view: 'home',
  /** Every harness's accounts with their usage, from Vortex's `accounts`. */
  /** @type {import('./state.js').HarnessAccounts[] | null} */ accounts: null,
  /** @type {Session[]} */ sessions: [],
  /** Whether Vortex has said what sessions there are, as against none yet. */
  sessionsKnown: false,
  /** How many times Vortex has told the sessions; a refresh is done when it counts one more. */
  sessionsSeq: 0,
  refreshing: false,
  /** Whether a frame of Vortex's has come over this connection. */
  heard: false,
  /** Whether a connection ended, or could not be made, and Vortex has not been heard since. */
  lost: false,
  /** Whether the relay said that Vortex is not there, and nothing came from it since. */
  away: false,
  /** Whether this Vortex says when it got a message. */
  receipts: false,
  /** The message Vortex has yet to say it got. */
  /** @type {{ receipt: string, settle: (came: 'taken' | 'refused' | 'unknown') => void } | null} */ unanswered: null,
  /** A message that may have come all the same: sent again, it goes under the same receipt. */
  /** @type {{ receipt: string, what: string } | null} */ unsure: null,
  /** When this connection to the relay opened. */
  openedAt: 0,
  /** What a new session may be started on, from Vortex's `sessions`. */
  /** @type {import('./state.js').Harness[]} */ harnesses: [],
  /** Whether this Vortex closes a session when asked to. */
  closes: false,
  /** Where a new session starts: beside a session, in its project and as it is set, or in a recent project. */
  /** @type {{ from: string, project: string, mode: string, on?: import('./state.js').StartsOn } | null} */ newIn: null,
  /** The projects Vortex lets a phone start a session in, the latest first. */
  /** @type {import('./state.js').ProjectChoice[]} */ projects: [],
  /** @type {Map<string, Entry[]>} */ entries: new Map(),
  /** The parts of a whole transcript still arriving, by session. */
  /** @type {Map<string, Entry[]>} */ incoming: new Map(),
  /** @type {string | null} */ watching: null,
  /** The conversation of the watched session, by which it is found again once Vortex starts again. */
  /** @type {string | undefined} */ conversation: undefined,
  /** @type {string | null} */ drawn: null,
  /** @type {Permission | null} */ asking: null,
  /** Every session's open request, the oldest first; `asking` is the one shown. */
  /** @type {Map<string, Permission>} */ asks: new Map(),
  /** @type {Controls | null} */ controls: null,
  /** The watched chat's settings are asked for and not here yet: the chips' places show. */
  awaitingControls: false,
  /** The last `controls` and `meters` of each session, shown at once when it is opened again. */
  /** @type {Map<string, Controls>} */ knownControls: new Map(),
  /** @type {Map<string, import('./state.js').Meter[]>} */ knownMeters: new Map(),
  /** The newest commits of each session's repository, once asked for. @type {Map<string, { id: string, subject: string, author: string, date: string, refs?: string[] }[]>} */ history: new Map(),
  /** What the detail sheet waits for a page of, by key. @type {string | null} */ detailKey: null,
  /** The processes of each session's agent, once asked for. @type {Map<string, { processes: import('./state.js').ProcessRow[], more: number }>} */ processes: new Map(),
  /** The subagents of each session, once asked for; an older Vortex sends none. @type {Map<string, import('./state.js').AgentRow[]>} */ agents: new Map(),
  /** The detail meter the details sheet shows. @type {DetailTopic} */ detailsTopic: 'Subagents',
  /** The row the detail sheet shows, whose whole text is asked for. @type {Entry | null} */ detailEntry: null,
  /** The watched session's meters, from Vortex's `meters`. */
  /** @type {import('./state.js').Meter[]} */ meters: [],
  /** The usage sheet was opened for the context window. */ contextFirst: false,
  /** The `/` commands each session's agent offers, from Vortex's `commands`. */
  /** @type {Map<string, import('./state.js').Command[]>} */ commands: new Map(),
  /** Which of the chat's settings the controls sheet shows: each chip opens its own. */
  /** @type {ControlKind} */ controlsKind: 'model',
  /** What the phone chose that Vortex has not confirmed in its next `controls`. */
  /** @type {import('./state.js').Chosen} */ chosen: {},
  /** The sessions there were when a new one was asked for, until it appears. */
  /** @type {Set<string> | null} */ before: null,
  /** @type {{ harness: string, account: string }} */ pick: { harness: '', account: '' },
  /**
   * An invitation being used: asked about, then waiting for Vortex to allow it.
   * @type {{ room: string, secret: Uint8Array<ArrayBuffer>, phase: 'ready' | 'asking' | 'failed', code: string, text: string, socket: WebSocket | null, timer: ReturnType<typeof setTimeout> | undefined } | null}
   */
  invite: null,
  /** @type {WebSocket | null} */ socket: null,
  /** @type {ReturnType<typeof setTimeout> | undefined} */ retryTimer: undefined,
  /** @type {ReturnType<typeof setTimeout> | undefined} */ heartbeatTimer: undefined,
  /** When the relay last answered this phone's heartbeat. */
  lastPong: 0,
  /** What came from Vortex on this connection, for the settings: frames read, and frames that could not be. */
  frames: { read: 0, unreadable: 0 },
  /** @type {Channel | null} */ channel: null,
  /** @type {{ room: string, key: string } | null} */ pairing: null,
  /** What goes with the next message. */
  /** @type {import('./uploads.js').Attached[]} */ attached: [],
  /** Whether a message and its files are on their way. */
  sending: false,
  /** What the person wants to be woken for. */
  kinds: readKinds(localStorage.getItem(KINDS_KEY)),
  retry: RETRY_FIRST,
};

const log = new Log(ui.log, { showDetail, onTile: watchTile, showRest, showMenu });
const gitPage = new GitPage({
  open: showChange,
  commit: (files, message) => ofWatched({ type: 'make_commit', files, message }, () => gitPage.settle(true)),
  push: (sure) => ofWatched({ type: 'push', sure }, () => gitPage.settle(true)),
});
const terminals = new TerminalList((terminal) => ofWatched({ type: 'stop_terminal', number: terminal.number }));
const pictures = new Pictures((message) => send(message), pictureChanged);

/** Whether the way to Vortex was good when last drawn, and since when it is not: the strip speaks only of what has lasted. */
let linkGood = true;
let linkBadSince = 0;

/** What the strip, the settings and the screen reader say about the way to Vortex. */
function drawLink() {
  const note = linkNote({
    paired: state.pairing !== null,
    readyState: state.socket?.readyState,
    heard: state.heard,
    waited: state.openedAt > 0 && Date.now() - state.openedAt >= SILENT_AFTER,
    lost: state.lost,
    away: state.away,
  });
  const good = note.phase === 'online' || note.phase === 'unpaired';
  if (linkGood && !good) {
    linkBadSince = Date.now();
    setTimeout(drawLink, LINK_QUIET + 20);
  }
  linkGood = good;
  // Once it shows it stays until the way is good again: a try that changes only its words must not move the page.
  const stable = good || Date.now() - linkBadSince >= LINK_QUIET;
  ui.factConnection.textContent = note.text;
  drawLinkFacts();
  ui.link.hidden = good || !stable;
  ui.linkText.textContent = note.text;
  ui.reconnect.hidden = !note.retry;
  if (stable) ui.status.textContent = good && note.phase === 'unpaired' ? '' : note.text;
}

/** The settings' two facts about the way to Vortex: whether the relay answers, and what came from Vortex. */
function drawLinkFacts() {
  const facts = linkFacts({ now: Date.now(), ...state.frames, lastPong: state.lastPong });
  ui.factRelay.textContent = facts.relay;
  ui.factFrames.textContent = facts.frames;
}
setInterval(drawLinkFacts, 5000);

/** @param {string | null} id */
function sessionOf(id) {
  return state.sessions.find((session) => session.id === id);
}

const SHEETS = [
  ui.detailSheet,
  ui.messageSheet,
  ui.pictureSheet,
  ui.permissionSheet,
  ui.questionsSheet,
  ui.controlsSheet,
  ui.usageSheet,
  ui.detailsSheet,
  ui.sessionSheet,
  ui.newSheet,
  ui.scanSheet,
];

/** The sheet that is open, if any: there is never more than one. */
function openSheetId() {
  return SHEETS.find((sheet) => sheet.open)?.id ?? null;
}

/** @param {HTMLDialogElement} sheet */
function openSheet(sheet) {
  for (const other of SHEETS) if (other !== sheet && other.open) other.close();
  if (!sheet.open) {
    resetDetent(sheet);
    sheet.showModal();
    // Content left scrolled by the last opening would be clamped by the next one, and read as a scroll.
    sheet.scrollTop = 0;
  }
}

/** The list a page was opened from, and how far it was scrolled, so closing the page goes back to it. @type {{ sheet: HTMLDialogElement, top: number } | null} */
let cameFrom = null;

/** Opens `sheet` over the lists of the details sheet, which it gives way back to. */
function openFrom(/** @type {HTMLDialogElement} */ sheet) {
  // One page after another in the sheet still goes back to the list.
  if (sheet.open) return;
  const from = ui.detailsSheet.open ? ui.detailsSheet : null;
  cameFrom = from ? { sheet: from, top: from.scrollTop } : null;
  openSheet(sheet);
}

ui.detailSheet.addEventListener('close', () => {
  const back = cameFrom;
  cameFrom = null;
  // Closed to look at something else, it does not take the list back.
  if (!back || openSheetId() !== null) return;
  openSheet(back.sheet);
  back.sheet.scrollTop = back.top;
});

function askSheet() {
  return state.asking?.questions?.length ? ui.questionsSheet : ui.permissionSheet;
}

function show() {
  const paired = state.pairing !== null;
  const inviting = state.invite !== null;
  const session = sessionOf(state.watching);
  const chatting = paired && !inviting && state.view === 'chat' && session !== undefined;
  const beside = WIDE.matches && paired && !inviting;
  const home = beside || (paired && !inviting && !chatting && state.view !== 'settings' && state.view !== 'accounts');
  placeHome(beside);
  ui.pair.hidden = paired || inviting;
  ui.invite.hidden = !inviting;
  ui.home.hidden = !home;
  ui.nothing.hidden = !(beside && state.view === 'home');
  ui.accounts.hidden = !(paired && !inviting && !chatting && state.view === 'accounts');
  ui.settings.hidden = !(paired && !inviting && !chatting && state.view === 'settings');
  ui.chat.hidden = !chatting;
  ui.dock.hidden = !chatting;
  ui.tabs.hidden = !paired || inviting || (chatting && !beside);
  ui.bar.hidden = !chatting;
  ui.top.classList.toggle('no-bar', !chatting);
  for (const [view, tab] of /** @type {const} */ ([['home', ui.tabHome], ['accounts', ui.tabAccounts], ['settings', ui.tabSettings]])) {
    if ((state.view === 'chat' ? 'home' : state.view) === view) tab.setAttribute('aria-current', 'page');
    else tab.removeAttribute('aria-current');
  }
  ui.tabDot.hidden = !state.sessions.some((one) => one.status === 'asking');
  if (chatting) ui.title.textContent = session?.title || 'New session';
  ui.sessionMore.hidden = !state.closes;
  ui.subtitle.hidden = !chatting;
  if (chatting && session) fillMeta(ui.subtitle, describeParts(session));
  else ui.subtitle.textContent = '';
  drawUsageChip();
  ui.unpair.hidden = !paired;
  // Home says which of its four states it is in: waiting, unreachable, empty or full.
  const home_ = homeState({
    known: state.sessionsKnown,
    count: state.sessions.length,
    unreachable: state.socket !== null && (mayReconnect(state.socket.readyState) || (state.lost && state.socket.readyState === WebSocket.CONNECTING)),
    heard: state.heard,
    waited: state.away || (state.openedAt > 0 && Date.now() - state.openedAt >= SILENT_AFTER),
  });
  // Waiting shows rows to come; the others say in a line why there are none.
  ui.loading.hidden = home_ !== 'loading';
  ui.empty.textContent = homeWords(home_, state.projects.length > 0);
  ui.empty.hidden = ui.empty.textContent === '';
  drawLink();
  const waiting = state.asking !== null && !askSheet().open;
  ui.banner.hidden = !(chatting && waiting);
  if (!chatting) {
    ui.jump.hidden = true;
    ui.pinnedBox.hidden = true;
  }
  ui.bannerText.textContent =
    state.asking?.session === state.watching ? 'Waiting for your answer' : 'Another session waits for you';
}

/** Light dismiss for browsers whose dialogs do not have `closedby`. */
function lightDismiss(/** @type {HTMLDialogElement} */ dialog) {
  if ('closedBy' in HTMLDialogElement.prototype) return;
  dialog.addEventListener('click', (event) => {
    if (event.target !== dialog) return;
    const box = dialog.getBoundingClientRect();
    const inside =
      event.clientX >= box.left &&
      event.clientX <= box.right &&
      event.clientY >= box.top &&
      event.clientY <= box.bottom;
    if (!inside) dialog.close();
  });
}

/** Puts the sessions beside the chat, or back among the screens. */
function placeHome(/** @type {boolean} */ beside) {
  ui.side.hidden = !beside;
  document.body.classList.toggle('wide', beside);
  if (beside === ui.side.contains(ui.home)) return;
  if (beside) ui.side.append(ui.home, ui.tabs);
  else {
    ui.scroll.insertBefore(ui.home, ui.nothing);
    document.body.append(ui.tabs);
  }
  settlePull(0);
}
WIDE.addEventListener('change', () => {
  floorAt = 0;
  show();
});

/** Opens the sheet that starts a session. */
function askNew(/** @type {{ from: string, project: string, mode: string, on?: import('./state.js').StartsOn }} */ where) {
  state.newIn = where;
  if (where.on) state.pick = { harness: where.on.harness, account: where.on.account ?? '' };
  drawNew();
  openSheet(ui.newSheet);
}

/** The home screen: the sessions of each project, with a way to start another in it, then the recent projects with none. */
function drawHome() {
  const open = state.view === 'chat' ? state.watching : null;
  ui.groups.replaceChildren(
    ...groupByProject(state.sessions).map((group) => {
      const section = make('section', 'group-of-cards');
      const head = make('header', 'project');
      head.append(icon('folder'), make('h2', undefined, group.project));
      const first = group.sessions[0];
      if (first && state.harnesses.length > 0) {
        const add = button('icon-button', '');
        add.setAttribute('aria-label', `New session in ${group.project}`);
        add.append(icon('plus'));
        add.addEventListener('click', () => askNew({ from: first.id, project: group.project, mode: first.starts_in ?? '', on: first.starts_on }));
        head.append(add);
      }
      const list = make('ul', 'cards');
      list.append(...group.sessions.map((session) => sessionCard(session, session.id === open, openChat)));
      section.append(head, list);
      return section;
    }),
  );
  const others = state.harnesses.length > 0 ? otherProjects(state.projects, state.sessions) : [];
  ui.projects.hidden = others.length === 0;
  const list = make('ul', 'cards');
  list.append(...others.map((project) => projectCard(project, (picked) => askNew({ from: picked.id, project: picked.name, mode: '', on: picked.starts_on }))));
  ui.projects.replaceChildren(make('h2', 'section-title', 'Recent projects'), list);
}

/** Whether the reader follows the end of the log. Only the reader's own scrolling changes it. */
let following = true;
/** The `scrollTop` the app itself set, so the scroll event it makes is not taken for the reader's. */
let setTop = -1;
let touching = false;
let lastScroll = 0;
let catchUp = 0;

function distanceFromEnd() {
  const { scrollHeight, scrollTop, clientHeight } = ui.scroll;
  return scrollHeight - scrollTop - clientHeight;
}

const readerBusy = () => touching || performance.now() - lastScroll < SETTLE;

/**
 * Takes the log to its end. Not while the reader is scrolling (that would
 * end a phone's momentum and throw them down), unless they asked for it; it
 * is done once they have stopped.
 * @param {boolean} [asked]  the reader chose to go there
 */
function toEnd(asked = false) {
  clearTimeout(catchUp);
  if (!asked && readerBusy()) {
    catchUp = window.setTimeout(() => following && toEnd(), SETTLE);
    return;
  }
  following = true;
  ui.jump.hidden = true;
  moveTo(ui.scroll.scrollHeight - ui.scroll.clientHeight);
}

/** Scrolls the log to `top` as the app, not the reader. */
function moveTo(/** @type {number} */ top) {
  setTop = Math.max(0, Math.min(top, ui.scroll.scrollHeight - ui.scroll.clientHeight));
  ui.scroll.scrollTop = setTop;
  lookAtTop();
}

/**
 * The first row in view and where it was on screen. When something above it
 * changes height (a tool that finished, a row the transcript dropped), the
 * log is moved back by as much, so the reader stays on what they read.
 * Safari does not anchor scrolling by itself.
 * @type {{ row: Element, top: number } | null}
 */
let mark = null;
/** The message the user sent last above the view, which `#pinned` shows. @type {Element | null} */
let pinnedRow = null;
/** Whether `#pinned` shows its message in full. */
let pinnedOpen = false;

/** @param {string} text */
const firstLine = (text) => text.split('\n').find((line) => line.trim() !== '')?.trim() ?? '';

/** Notes the row at the top of the view, and pins the user's last message above it, as the desktop does. */
function lookAtTop() {
  mark = null;
  pinnedRow = null;
  if (state.view === 'chat') {
    const top = ui.scroll.getBoundingClientRect().top;
    const floor = top + pinnedFloor();
    for (const row of Array.from(ui.log.children)) {
      const box = row.getBoundingClientRect();
      if (!mark && box.bottom > top + 1) mark = { row, top: box.top };
      if (box.top >= floor) break;
      // A message is pinned once its own box has gone up under the pinned one's place: the two are drawn alike, so it seems to stay.
      if (row.classList.contains('user') && (row.querySelector('.box')?.getBoundingClientRect().bottom ?? box.bottom) <= floor + 0.5) pinnedRow = row;
    }
  }
  const text = pinnedRow?.querySelector('.box')?.textContent?.trim() ?? '';
  const line = firstLine(text);
  ui.pinnedBox.hidden = line === '';
  if (pinnedText !== text) {
    pinnedText = text;
    pinnedOpen = false;
    showPinned();
  }
  handOver();
}

/** Where the pinned message's box ends, unpushed and on one line, below the top of the view; 0 until measured. */
let floorAt = 0;

/** `floorAt`, measured with the box shown unseen when it is hidden. */
function pinnedFloor() {
  if (floorAt > 0 || pinnedOpen) return floorAt;
  const box = ui.pinnedBox;
  const [hidden, visibility, words] = [box.hidden, box.style.visibility, ui.pinned.textContent];
  box.style.visibility = 'hidden';
  box.hidden = false;
  if (!words) ui.pinned.textContent = '\u00a0';
  floorAt = box.offsetTop + box.offsetHeight;
  ui.pinned.textContent = words;
  box.hidden = hidden;
  box.style.visibility = visibility;
  return floorAt;
}
addEventListener('resize', () => {
  floorAt = 0;
});

/**
 * The next message's own box pushes the pinned one up as it nears it, and
 * takes its place once under it, as a list's headers do: the pinned box's
 * bottom stays on that box's top, so the two never overlap nor jump.
 */
function handOver() {
  let next = pinnedRow?.nextElementSibling ?? null;
  while (next && !next.classList.contains('user')) next = next.nextElementSibling;
  let offset = 0;
  const travel = floorAt;
  if (next && !ui.pinnedBox.hidden) {
    const natural = ui.scroll.getBoundingClientRect().top + floorAt;
    offset = Math.min(0, (next.querySelector('.box') ?? next).getBoundingClientRect().top - natural);
  }
  ui.pinnedBox.style.transform = offset === 0 ? '' : `translateY(${offset}px)`;
  // Pushed out whole, nothing of it is left to see.
  ui.pinnedBox.style.visibility = offset <= -travel ? 'hidden' : '';
}

/** The message `#pinned` was last drawn for. */
let pinnedText = '';

/** Draws `#pinned` as one line, or in full when opened, with the control for the other. */
function showPinned() {
  const line = firstLine(pinnedText);
  ui.pinned.textContent = line;
  ui.pinned.setAttribute('aria-label', `Your message: ${line}. Go to it`);
  // In full, the text is a box of its own that scrolls, not the button, which a touch scrolls unreliably.
  ui.pinned.hidden = pinnedOpen;
  ui.pinnedFull.hidden = !pinnedOpen;
  ui.pinnedFull.textContent = pinnedOpen ? pinnedText : '';
  ui.pinnedBox.classList.toggle('open', pinnedOpen);
  // The control is measured against the line alone, so it does not take the width its own absence would leave.
  ui.pinnedMore.hidden = true;
  const clipped = !pinnedOpen && ui.pinned.scrollWidth > ui.pinned.clientWidth;
  ui.pinnedMore.hidden = !(pinnedOpen || pinnedHidesText(pinnedText, clipped));
  ui.pinnedMore.textContent = pinnedOpen ? 'Show less' : 'Show more';
  ui.pinnedMore.setAttribute('aria-expanded', String(pinnedOpen));
}

// A tap is not the pinned message's own: it opens or closes it, and the way back to the message stays on the text.
ui.pinnedMore.addEventListener('click', () => {
  pinnedOpen = !pinnedOpen;
  showPinned();
});
// A turned phone changes what the width cuts off.
new ResizeObserver(() => {
  if (pinnedOpen) return;
  floorAt = 0;
  if (!ui.pinnedBox.hidden) showPinned();
}).observe(ui.pinnedBox);

/** Moves the log back by as much as the row at the top of the view moved. */
function keepPlace() {
  if (following || !mark?.row.isConnected) return;
  const moved = mark.row.getBoundingClientRect().top - mark.top;
  if (Math.abs(moved) >= 1) moveTo(ui.scroll.scrollTop + moved);
}

/** How many of a session's latest rows are kept: more than usual once it asked for earlier ones. @type {Map<string, number>} */
const keeps = new Map();
/** The sessions whose first row is known to be in hand. @type {Set<string>} */
const reachedStart = new Set();
/** The session an answer to a request for earlier rows is awaited for, and when to stop waiting. @type {{ session: string, timer: number } | null} */
let askingEarlier = null;
const keepFor = (/** @type {string} */ session) => keeps.get(session) ?? MAX_ENTRIES;

function forgetEarlier(/** @type {string} */ session) {
  keeps.delete(session);
  reachedStart.delete(session);
}

/** Asks Vortex for the rows before the oldest kept, when the reader has reached it. */
function askEarlier() {
  const session = state.watching;
  if (state.view !== 'chat' || !session) return;
  const entries = state.entries.get(session) ?? [];
  const wanted = wantsEarlier({
    scrollTop: ui.scroll.scrollTop,
    kept: entries.length,
    keep: keepFor(session),
    exhausted: reachedStart.has(session),
    asking: askingEarlier !== null,
  });
  if (!wanted) return;
  // An older Vortex does not know the question: the wait ends, and a later scroll asks again.
  const timer = window.setTimeout(stopAskingEarlier, 8000);
  askingEarlier = { session, timer };
  ui.earlier.hidden = false;
  send({ type: 'earlier', session, before: entries[0].id });
}

function stopAskingEarlier() {
  if (askingEarlier) clearTimeout(askingEarlier.timer);
  askingEarlier = null;
  ui.earlier.hidden = true;
}

/** Older rows arrive in front of the ones kept; the reader stays on the row they were reading. */
function takeEarlier(/** @type {Extract<import('./state.js').ToPhone, { type: 'earlier' }>} */ message) {
  const current = state.entries.get(message.session) ?? [];
  const joined = prependEarlier(current, message.entries);
  state.entries.set(message.session, joined);
  keeps.set(message.session, Math.max(keepFor(message.session), joined.length));
  if (message.done) reachedStart.add(message.session);
  // Pieces of one page follow each other; asking again waits until they have.
  if (askingEarlier) {
    clearTimeout(askingEarlier.timer);
    askingEarlier.timer = window.setTimeout(stopAskingEarlier, 400);
  }
  if (message.session === state.watching) drawLog();
}

function drawLog() {
  if (state.drawn !== state.watching) {
    log.clear();
    state.drawn = state.watching;
  }
  const entries = (state.watching && state.entries.get(state.watching)) || [];
  const before = log.rows.size;
  log.update(entries);
  if (following) {
    toEnd();
    return;
  }
  keepPlace();
  lookAtTop();
  if (log.rows.size > before) ui.jump.hidden = false;
  askEarlier();
}

/**
 * What changes size keeps the reader where they are: at the end for one who
 * follows it (a picture, "Show all", the keyboard), on the row they read for
 * one who does not.
 */
const keepEnd = new ResizeObserver(() => {
  if (state.view !== 'chat') return;
  if (following) toEnd();
  else keepPlace();
});
keepEnd.observe(ui.log);
keepEnd.observe(ui.scroll);
// The banner above the log comes and goes without the log changing size.
keepEnd.observe(ui.chat);

// Only the chat's own scrolling counts: a tap on a session's card, or the
// sessions scrolled back into place, must not hold back the chat it opens.
// A tap is no scroll either: momentum after a finger lifts sends scroll events.
ui.scroll.addEventListener('touchstart', () => {
  touching = state.view === 'chat';
}, { passive: true });
for (const end of ['touchend', 'touchcancel']) {
  ui.scroll.addEventListener(end, () => {
    touching = false;
  }, { passive: true });
}
ui.scroll.addEventListener('wheel', () => {
  if (state.view === 'chat') lastScroll = performance.now();
}, { passive: true });
ui.scroll.addEventListener('scroll', () => {
  if (Math.abs(ui.scroll.scrollTop - setTop) < 1) {
    setTop = -1;
    return;
  }
  if (state.view !== 'chat') return;
  lastScroll = performance.now();
  following = distanceFromEnd() < NEAR_END;
  // Away from the end there is always a way back to it.
  ui.jump.hidden = following || state.view !== 'chat';
  lookAtTop();
  askEarlier();
}, { passive: true });

ui.pinned.addEventListener('click', () => {
  if (!pinnedRow?.isConnected) return;
  // Closed first, so the gap below is the one line's, not the open message's.
  if (pinnedOpen) {
    pinnedOpen = false;
    showPinned();
  }
  const view = ui.scroll.getBoundingClientRect().top;
  // Under the pinned message, which by then pins the one before it.
  const gap = ui.pinnedBox.offsetHeight + 16;
  following = false;
  moveTo(ui.scroll.scrollTop + pinnedRow.getBoundingClientRect().top - view - gap);
  following = distanceFromEnd() < NEAR_END;
  ui.jump.hidden = following;
});

/** @param {HTMLElement} tile */
function tileKey(tile) {
  return keyOf(state.watching ?? '', Number(tile.dataset.entry), Number(tile.dataset.index));
}

const tilesSeen = new IntersectionObserver(
  (records) => {
    for (const record of records) {
      if (!record.isIntersecting || !(record.target instanceof HTMLElement)) continue;
      tilesSeen.unobserve(record.target);
      askPicture(record.target);
    }
  },
  { root: ui.scroll, rootMargin: '300px 0px' },
);

/** A picture's tile was made: drawn as it stands, and asked for once it is near the screen. */
function watchTile(/** @type {HTMLElement} */ tile) {
  drawTile(tile);
  tilesSeen.observe(tile);
}

function askPicture(/** @type {HTMLElement} */ tile) {
  if (!state.watching) return;
  pictures.want(state.watching, Number(tile.dataset.entry), Number(tile.dataset.index), Number(tile.dataset.bytes));
}

function drawTile(/** @type {HTMLElement} */ tile) {
  const held = pictures.get(tileKey(tile));
  const kb = Math.max(1, Math.round(Number(tile.dataset.bytes) / 1024));
  tile.classList.toggle('ready', held?.state === 'ready');
  if (held?.state === 'ready' && held.url) {
    const image = document.createElement('img');
    image.src = held.url;
    image.alt = 'Picture';
    tile.setAttribute('aria-label', 'Open the picture');
    tile.replaceChildren(image);
  } else if (held?.state === 'missing') {
    const big = Number(tile.dataset.bytes) > MAX_PICTURE;
    tile.setAttribute('aria-label', big ? 'Picture too large' : 'Picture could not be loaded: try again');
    tile.textContent = big ? 'Too large to show here. Open it in Vortex.' : 'Could not load the picture. Tap to try again.';
  } else {
    tile.setAttribute('aria-label', 'Picture');
    tile.textContent = held?.state === 'loading' ? 'Loading the picture…' : `Picture, ${kb} KB`;
  }
}

/** @param {string} key */
function pictureChanged(key) {
  for (const tile of Array.from(document.querySelectorAll('.picture'))) {
    if (tile instanceof HTMLElement && tileKey(tile) === key) drawTile(tile);
  }
}

for (const box of [ui.log, ui.detailBody]) box.addEventListener('click', openTapped);

/** Opens what was tapped in a message or a file: a file it names, or a picture. */
function openTapped(/** @type {Event} */ event) {
  const at = event.target instanceof Element ? event.target : null;
  const file = at?.closest('[data-file]');
  if (file instanceof HTMLElement && file.dataset.file) {
    showFile(file.dataset.file);
    return;
  }
  const tile = at?.closest('.picture');
  if (!(tile instanceof HTMLElement)) return;
  const held = pictures.get(tileKey(tile));
  if (held?.state === 'ready' && held.url) {
    ui.pictureView.src = held.url;
    openSheet(ui.pictureSheet);
  } else if (held?.state === 'missing' && Number(tile.dataset.bytes) <= MAX_PICTURE) {
    pictures.retry(tileKey(tile));
    askPicture(tile);
  } else if (!held) {
    askPicture(tile);
  }
}
for (const box of [ui.log, ui.detailSheet]) box.addEventListener('copy-failed', () => toast('This browser does not let the page copy.'));

/**
 * Opens the detail sheet under `title`, to be filled now or by the page
 * `key` asks for.
 * @param {string} title
 * @param {string} status
 * @param {string | null} key
 */
function openDetail(title, status, key) {
  ui.detailTitle.textContent = title;
  ui.detailStatus.textContent = status;
  ui.detailStatus.hidden = status === '';
  ui.detailNote.hidden = true;
  ui.detailActions.hidden = true;
  ui.detailActions.replaceChildren();
  state.detailKey = key;
  state.detailEntry = null;
  openFrom(ui.detailSheet);
}

/** What the detail sheet shows. @param {string} text @param {'text' | 'diff' | 'markdown'} [as] */
function fillDetail(text, as = 'text') {
  ui.detailBody.classList.toggle('prose', as === 'markdown');
  if (as === 'diff') ui.detailBody.replaceChildren(...diffLines(text));
  else if (as === 'markdown') ui.detailBody.replaceChildren(markdown(text));
  else ui.detailBody.textContent = text;
}

/** Controls over what the detail sheet shows; `make` them each time, as they belong to it. @param {...HTMLElement} controls */
function offerInDetail(...controls) {
  ui.detailActions.replaceChildren(...controls);
  ui.detailActions.hidden = controls.length === 0;
}

/** @param {Entry} entry */
function showDetail(entry) {
  const how = { pending: 'Running', ok: 'Done', error: 'Failed' }[entry.status ?? 'ok'];
  // A subagent's row holds the latest steps in a line each; its page holds all it did.
  const key = entry.kind === 'subagent' ? `subagent:${entry.id}` : entry.cut ? `row:${entry.id}` : null;
  // A thought has no outcome to report.
  openDetail(entry.text, entry.kind === 'thought' ? '' : (how ?? ''), key);
  state.detailEntry = entry;
  fillDetail(entry.detail || 'Nothing more to show.', entry.edit ? 'diff' : 'text');
  const file = entry.edit ? entry.files?.[0] : undefined;
  if (file) offerInDetail(actionButton('file', 'Open the file', () => showFile(file)));
  if (key && state.watching) send({ type: entry.kind === 'subagent' ? 'subagent' : 'row', session: state.watching, entry: entry.id });
}

/** A button with its icon before its words. */
function actionButton(/** @type {string} */ mark, /** @type {string} */ words, /** @type {() => void} */ act) {
  const element = button('with-icon', '');
  element.append(icon(mark), words);
  element.addEventListener('click', act);
  return element;
}

/** The whole of a message the log shows the start of. */
function showRest(/** @type {Entry} */ entry) {
  ofWatched({ type: 'row', entry: entry.id }, drawLogAgain);
}

/** Draws the rows from nothing, as one shows something that did not come. */
function drawLogAgain() {
  log.clear();
  drawLog();
}

/** The whole of a message, in the place of its start; what is more than a page stays in Vortex. */
function takeWhole(/** @type {Extract<import('./state.js').ToPhone, { type: 'page' }>} */ message) {
  const id = Number(message.key.slice('row:'.length));
  const entries = state.entries.get(message.session) ?? [];
  const whole = entries.map((entry) => (entry.id === id && entry.cut ? { ...entry, text: message.text, cut: false, short: message.cut } : entry));
  state.entries.set(message.session, whole);
  if (message.session === state.watching) drawLog();
}

/** A page Vortex was asked for: it replaces what the detail sheet shows while it waits. */
function takePage(/** @type {Extract<import('./state.js').ToPhone, { type: 'page' }>} */ message) {
  if (state.detailKey !== message.key || !ui.detailSheet.open) {
    if (message.key.startsWith('row:')) takeWhole(message);
    return;
  }
  ui.detailNote.hidden = !message.cut;
  const [kind] = message.key.split(':', 1);
  // A commit keeps its subject for a title, and its changes read as the desktop's diff does.
  if (kind === 'commit' || kind === 'change') fillDetail(message.text || 'Nothing to show.', 'diff');
  else if (kind === 'file') drawFile(message);
  else fillDetail(message.text, state.detailEntry?.edit ? 'diff' : 'text');
  if (message.title && kind === 'subagent') ui.detailTitle.textContent = message.title;
}

/** Opens a file of the project, as the agent named it. */
function showFile(/** @type {string} */ name) {
  if (!state.watching) return;
  openDetail(baseName(name), name === baseName(name) ? '' : name, `file:${name}`);
  fillDetail('Reading the file');
  send({ type: 'file', session: state.watching, path: name });
}

/** @param {Extract<import('./state.js').ToPhone, { type: 'page' }>} message */
function drawFile(message) {
  const name = baseName(message.title);
  if (message.picture) {
    const tile = button('picture whole', '');
    tile.dataset.entry = String(message.picture.entry);
    tile.dataset.index = '0';
    tile.dataset.bytes = String(message.picture.bytes);
    drawTile(tile);
    ui.detailBody.classList.add('prose');
    ui.detailBody.replaceChildren(tile);
    askPicture(tile);
    offerInDetail(actionButton('share', 'Share', () => {
      const held = pictures.get(tileKey(tile));
      if (held?.blob) shareFile(new File([held.blob], name, { type: held.blob.type }));
    }));
    return;
  }
  fillDetail(message.text || 'The file is empty.', fileKind(message.title) === 'markdown' ? 'markdown' : 'text');
  // The start of a file is not the file.
  if (message.cut || !message.text) return;
  offerInDetail(
    actionButton('share', 'Share', () => shareFile(new File([message.text], name, { type: 'text/plain' }))),
    copyButton('Copy the file', () => message.text),
  );
}

/** Hands `file` to the phone's own sheet for sharing and saving, or saves it where there is none. */
async function shareFile(/** @type {File} */ file) {
  if (navigator.canShare?.({ files: [file] })) {
    // Closing the phone's sheet is no failure.
    await navigator.share({ files: [file] }).catch(() => undefined);
    return;
  }
  const link = document.createElement('a');
  link.href = URL.createObjectURL(file);
  link.download = file.name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10000);
}

/** What the reader selected in `row`, if they did: a quotation is then of that alone. */
function selectedIn(/** @type {HTMLElement} */ row) {
  const selection = document.getSelection();
  return selection && !selection.isCollapsed && row.contains(selection.anchorNode) && row.contains(selection.focusNode) ? selection.toString().trim() : '';
}

/** What can be done with a message: copying it, quoting it, and writing one's own again. */
function showMenu(/** @type {Entry} */ entry, /** @type {HTMLElement} */ row) {
  const own = entry.kind === 'user';
  const selected = selectedIn(row);
  const words = own ? entry.text : plainText(entry.text);
  /** @param {string} mark @param {string} name @param {() => void} act */
  const item = (mark, name, act) =>
    actionButton(mark, name, () => {
      ui.messageSheet.close();
      act();
    });
  /** @type {HTMLElement[]} */
  const items = [item('copy', selected ? 'Copy the selection' : 'Copy', () => copy(selected || words))];
  if (!own) items.push(item('file', 'Copy as Markdown', () => copy(entry.text)));
  items.push(item('message-square', selected ? 'Quote the selection' : 'Quote in message', () => write(quoteInto(ui.message.value, selected || words))));
  if (own) items.push(item('pencil', 'Edit and send again', () => write([entry.text, ui.message.value.trim()].filter(Boolean).join('\n\n'))));
  if (entry.cut) items.push(make('p', 'caption', 'Only the start of this message is here. Show the rest first to copy all of it.'));
  ui.messageActions.replaceChildren(...items);
  openSheet(ui.messageSheet);
}

async function copy(/** @type {string} */ text) {
  try {
    await navigator.clipboard.writeText(text);
    toast('Copied.', true);
  } catch {
    toast('This browser does not let the page copy.');
  }
}

/** Puts `text` in the message box, with the cursor after it. */
function write(/** @type {string} */ text) {
  ui.message.value = text;
  saveDraft();
  drawSend();
  growComposer();
  drawCommands();
  ui.message.focus();
  ui.message.setSelectionRange(text.length, text.length);
}

/** The commits of the session's repository. */
function takeHistory(/** @type {Extract<import('./state.js').ToPhone, { type: 'history' }>} */ message) {
  state.history.set(message.session, message.commits);
  if (ui.detailsSheet.open) drawDetails();
}

/** The processes of the session's agent. */
function takeProcesses(/** @type {Extract<import('./state.js').ToPhone, { type: 'processes' }>} */ message) {
  state.processes.set(message.session, { processes: message.processes, more: message.more });
  if (ui.detailsSheet.open) drawDetails();
}

/** @param {{ id: string, subject: string, author: string, date: string }} commit */
function showCommit(commit) {
  if (!state.watching) return;
  openDetail(commit.subject, `${commit.id.slice(0, 7)}, ${commit.author}, ${commit.date}`, `commit:${commit.id}`);
  fillDetail('Reading the changes');
  send({ type: 'commit', session: state.watching, id: commit.id });
}

/** What changed in a file that is not committed. */
function showChange(/** @type {string} */ path) {
  if (!state.watching) return;
  openDetail(baseName(path), path === baseName(path) ? '' : path, `change:${path}`);
  fillDetail('Reading the changes');
  send({ type: 'change', session: state.watching, path });
}

/** Everything a subagent did, whoever started it. */
function showAgent(/** @type {import('./state.js').AgentRow} */ agent) {
  if (!state.watching) return;
  openDetail(agent.name, agent.says, `subagent:${agent.entry}`);
  fillDetail('Reading what it did');
  send({ type: 'subagent', session: state.watching, entry: agent.entry });
}

/** Starts following `id` and shows its chat. */
function enter(/** @type {string} */ id) {
  state.view = 'chat';
  state.watching = id;
  touching = false;
  lastScroll = 0;
  // What the chat was last seen set to, at once, until Vortex says again; a
  // row of chips that comes a moment later moves the whole chat up.
  const known = state.knownControls.get(id);
  const running = sessionOf(id)?.status === 'running';
  state.controls = known ? { ...known, limit: '', waiting: [], running, working: running ? known.working : '', started_at: running ? known.started_at : undefined } : null;
  state.awaitingControls = !known;
  state.meters = state.knownMeters.get(id) ?? [];
  state.chosen = {};
  const knownSession = sessionOf(id);
  state.conversation = knownSession?.conversation;
  ui.message.value = knownSession ? readDraft(localStorage, lastingId(knownSession), draftOwner(knownSession)) : '';
  growComposer();
  drawSend();
  drawCommands();
  send({ type: 'watch', session: id });
  if (WIDE.matches) drawHome();
  show();
  drawChips();
  drawLog();
  toEnd(true);
}

/** Where the sessions were scrolled to, for coming back to them. */
let homeScroll = 0;

/** Opens a chat over the sessions: the back gesture of the phone comes back. Beside them, one takes another's place. */
function openChat(/** @type {string} */ id) {
  if (state.view === 'chat') {
    if (id === state.watching) return;
    putAway();
    enter(id);
    return;
  }
  homeScroll = ui.scroll.scrollTop;
  history.pushState({ chat: id }, '');
  enter(id);
}

/** Lets go of what belongs to the chat that was open. */
function putAway() {
  ui.pictureSheet.close();
  state.awaitingControls = false;
  // What was attached here is not sent in another session.
  state.attached = [];
  ui.message.value = '';
  growComposer();
  drawAttachments();
  pictures.clear();
  stopAskingEarlier();
  gitPage.clear();
  terminals.update([]);
  log.clear();
  state.drawn = null;
}

/** Leaves the chat, and stops Vortex streaming what nobody reads. */
function leave() {
  putAway();
  if (state.watching) send({ type: 'watch', session: '' });
  state.view = 'home';
  state.watching = null;
  state.controls = null;
  state.meters = [];
  state.chosen = {};
  if (WIDE.matches) drawHome();
  show();
  drawChips();
  ui.scroll.scrollTop = homeScroll;
}

/** Goes back as the person would: through the history, so the gesture agrees. */
function closeChat() {
  if (history.state?.chat) history.back();
  else leave();
}

/** @param {'home' | 'accounts' | 'settings'} view */
function goTo(view) {
  // Beside the sessions the tabs are there while a chat is open too.
  if (state.view === 'chat') {
    if (view === 'home') return;
    history.replaceState(null, '');
    leave();
  }
  state.view = view;
  if (view === 'accounts') drawAccounts();
  show();
  ui.scroll.scrollTop = 0;
  if (view === 'settings') drawNotify();
}

/**
 * Sends what is asked of the session that is open, or says that it cannot.
 * @param {object} message
 * @param {() => void} [unsent]
 */
function ofWatched(message, unsent) {
  if (!state.watching || !act({ ...message, session: state.watching })) unsent?.();
}

/** Whether what is sent now has a way to Vortex, as far as this phone knows. */
function reachable() {
  return state.socket?.readyState === WebSocket.OPEN && !state.away;
}

/**
 * Sends what the person asked for, or says that it cannot.
 * @param {object} message
 */
function act(message) {
  if (!reachable()) {
    toast('Not connected to Vortex. Try again once connected.');
    return false;
  }
  send(message);
  return true;
}

/** @param {object} message */
async function send(message) {
  const { socket, channel } = state;
  if (!socket || !channel || socket.readyState !== WebSocket.OPEN) return;
  socket.send(await channel.seal(encoder.encode(JSON.stringify(message))));
}

/** @param {import('./state.js').ToPhone} message */
function receive(message) {
  switch (message.type) {
    case 'hello':
      // Vortex starts afresh: a transcript cut off by a lost connection is not waited for.
      state.incoming.clear();
      state.receipts = message.receipts === true;
      ui.factVortex.textContent = `${message.vortex}, protocol ${message.protocol}`;
      // Vortex starts afresh for a phone that joins: it must be told what is watched.
      if (state.watching) send({ type: 'watch', session: state.watching });
      break;
    case 'received':
      if (state.unanswered?.receipt === message.receipt) state.unanswered?.settle(message.taken ? 'taken' : 'refused');
      break;
    case 'theme':
      takeTheme(message);
      break;
    case 'themes':
      takeThemes(message);
      break;
    case 'sessions':
      state.sessions = message.sessions;
      state.sessionsKnown = true;
      state.sessionsSeq += 1;
      state.harnesses = message.harnesses ?? [];
      state.projects = message.projects ?? [];
      state.closes = message.closes === true;
      closeStaleAsk();
      follow();
      break;
    case 'entries': {
      const now = gather(state.incoming, message);
      if (!now) break;
      const current = state.entries.get(message.session) ?? [];
      // The whole transcript starts the latest rows over; what was asked for before is asked for again.
      if (now.replace) forgetEarlier(message.session);
      state.entries.set(message.session, mergeEntries(current, now.entries, now.replace, keepFor(message.session)));
      if (message.session !== state.watching) break;
      // Vortex sends a chat's settings before its rows: rows with no settings
      // first mean a Vortex that sends none, so the placeholders go.
      if (state.awaitingControls) {
        state.awaitingControls = false;
        drawChips();
      }
      drawLog();
      break;
    }
    case 'earlier':
      takeEarlier(message);
      break;
    case 'page':
      takePage(message);
      break;
    case 'history':
      takeHistory(message);
      break;
    case 'processes':
      takeProcesses(message);
      break;
    case 'changes':
      if (message.session !== state.watching) break;
      gitPage.update(message);
      if (ui.detailsSheet.open) drawDetails();
      break;
    case 'agents':
      state.agents.set(message.session, message.agents);
      if (ui.detailsSheet.open) drawDetails();
      break;
    case 'terminals':
      if (message.session === state.watching) terminals.update(message.terminals);
      break;
    case 'done':
      gitPage.settle(false);
      toast(message.text, true);
      break;
    case 'permission':
      ask(message);
      break;
    case 'controls':
      if (message.session !== state.watching) break;
      state.controls = message;
      state.awaitingControls = false;
      state.knownControls.set(message.session, message);
      state.chosen = {};
      settled();
      break;
    case 'commands':
      state.commands.set(message.session, message.commands);
      if (message.session === state.watching) drawCommands();
      break;
    case 'meters':
      if (message.session !== state.watching) break;
      state.meters = message.meters;
      state.knownMeters.set(message.session, message.meters);
      drawMeters();
      break;
    case 'accounts':
      state.accounts = message.harnesses;
      drawAccounts();
      break;
    case 'picture':
      pictures.receive(message);
      break;
    case 'picture_missing':
      pictures.fail(message.session, message.entry, message.index);
      break;
    case 'refused':
      state.chosen = {};
      state.before = null;
      gitPage.settle(true);
      toast(message.text);
      settled();
      break;
    default:
      // A kind of message this app does not know is for a newer one.
      break;
  }
}

/** The sessions changed: draws them, opens the one just asked for, leaves a chat that is gone. */
function follow() {
  const fresh = state.before && newSessionIn(state.before, state.sessions);
  if (fresh) {
    state.before = null;
    openChat(fresh);
  } else if (state.view === 'chat') {
    stay();
  }
  drawHome();
  show();
}

/** Keeps the open chat with its session, which Vortex calls by another id once it starts again, or leaves it when it is gone. */
function stay() {
  const watched = sessionOf(state.watching);
  const same = watched && (!state.conversation || !watched.conversation || watched.conversation === state.conversation);
  if (same) {
    state.conversation = watched.conversation ?? state.conversation;
    return;
  }
  // One that starts another conversation in its place, as `/clear` does, is the same chat.
  const on = goesOnAs(state.sessions, state.conversation) ?? watched;
  if (!on) {
    closeChat();
    return;
  }
  if (on.id === state.watching) {
    state.conversation = on.conversation;
    return;
  }
  const [written, attached] = [ui.message.value, state.attached];
  history.replaceState({ chat: on.id }, '');
  state.entries.delete(state.watching ?? '');
  enter(on.id);
  state.attached = attached;
  ui.message.value = written;
  growComposer();
  drawAttachments();
}

/** Every harness's accounts, the usual sign-in first, each with its usage and whether a limit stops it. */
function drawAccounts() {
  const harnesses = state.accounts ?? [];
  ui.accountsEmpty.hidden = harnesses.length > 0;
  ui.accountsList.replaceChildren(
    ...harnesses.map((harness) => {
      const section = make('section', 'group-of-cards');
      const head = make('header', 'project');
      head.append(make('h2', undefined, harness.name));
      section.append(head, ...(harness.accounts ?? []).map(accountView));
      return section;
    }),
  );
}

/** @param {import('./state.js').AccountUsage} account */
function accountView(account) {
  const box = make('article', 'account');
  const head = make('div', 'account-head');
  head.append(make('span', 'name', account.name));
  const parts = accountParts(account);
  if (parts.length > 0) {
    const meta = make('span', 'meta');
    fillMeta(meta, parts);
    head.append(meta);
  }
  box.append(head);
  if (account.limit) box.append(make('p', 'limited', account.limit));
  const meters = account.meters ?? [];
  if (meters.length > 0) box.append(...meters.map((meter) => meterView(meter)));
  else if (!account.limit) box.append(make('p', 'caption', 'No usage reported yet'));
  return box;
}

/** What stops the watched session's messages, said above the composer, with the way to an account that is not stopped. */
function drawLimit() {
  const { controls } = state;
  const text = controls?.limit ?? '';
  ui.limit.hidden = text === '';
  ui.limitText.textContent = text;
  ui.limitSwitch.hidden = !controls || !(controls.accounts?.length || otherHarnesses(controls).length);
  drawLimitWait();
}
/** What is written, or the turn the limit cut off, may wait for the limit in Vortex. */
function drawLimitWait() {
  const words = waitOffer(state.controls, ui.message.value.trim() !== '' || state.attached.length > 0);
  ui.limitWait.hidden = words === '';
  ui.limitWait.textContent = words;
  ui.limitWait.disabled = state.sending;
}
ui.limitWait.addEventListener('click', () => sendWritten(true));
ui.limitSwitch.addEventListener('click', () => openControls('account'));

/** The messages that wait for the running turn to end, the next one first, as the desktop shows them over its composer. */
function drawWaiting() {
  const session = state.watching;
  const waiting = (state.controls?.session === session && state.controls?.waiting) || [];
  ui.waiting.hidden = waiting.length === 0;
  ui.waiting.replaceChildren(
    ...waiting.map((message) => {
      const item = make('li', 'waiting-message');
      const drop = button('icon-button', '');
      drop.setAttribute('aria-label', `Do not send: ${message.name}`);
      drop.append(icon('x'));
      drop.addEventListener('click', () => {
        if (session) act({ type: 'unqueue', session, message: message.id });
      });
      item.append(make('span', 'name', message.name), make('span', 'caption', message.description || 'Waiting'), drop);
      return item;
    }),
  );
}

/** What the controls show changed: Vortex confirmed it, or refused it. */
function settled() {
  drawSend();
  drawChips();
  if (ui.controlsSheet.open) drawControls();
  if (ui.usageSheet.open) drawUsage();
  if (ui.detailsSheet.open) drawDetails();
  show();
}

let toastTimer = 0;
/** @param {string} text @param {boolean} [good]  something was done, and not refused */
function toast(text, good = false) {
  ui.toast.textContent = text;
  ui.toast.classList.toggle('good', good);
  ui.toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    ui.toast.hidden = true;
  }, Math.min(9000, 3000 * Math.ceil(text.length / 40)));
}

/** Vortex's own theme, and the ones it offers; what the phone wears is these and what its person picked. */
const look = {
  /** @type {Record<string, string> | null} */ vortex: null,
  /** @type {{ name: string, look: string, palette: unknown }[]} */ themes: [],
  choice: readChoice(localStorage.getItem(CHOICE_KEY)),
};

/** Puts on Vortex's theme with the picked ones over it, and keeps it for the next start. */
function wear() {
  const vars = wornVars(look.vortex, look.choice, look.themes);
  if (Object.keys(vars).length === 0) return;
  applyVars(document.documentElement.style, vars);
  keepVars(vars);
}

/** @param {Extract<import('./state.js').ToPhone, { type: 'theme' }>} message */
function takeTheme(message) {
  const vars = themeVars(message);
  if (!vars) return;
  look.vortex = vars;
  wear();
  ui.themeNote.textContent = 'Colors from your Vortex theme.';
}

/** @param {Extract<import('./state.js').ToPhone, { type: 'themes' }>} message */
function takeThemes(message) {
  look.themes = message.themes;
  drawThemes();
  wear();
}

/** One list of radios for a look: Vortex's own choice first, then each theme made for it. */
function drawThemes() {
  ui.themesSetting.hidden = look.themes.length === 0;
  for (const [which, box] of /** @type {const} */ ([['light', ui.themesLight], ['dark', ui.themesDark]])) {
    const rows = [{ name: '', label: 'Same as Vortex' }, ...look.themes.filter((theme) => theme.look === which).map((theme) => ({ name: theme.name, label: theme.name }))];
    box.replaceChildren(
      ...rows.map((row) => {
        const label = make('label', 'option');
        const radio = document.createElement('input');
        radio.type = 'radio';
        radio.name = `theme-${which}`;
        radio.value = row.name;
        radio.checked = look.choice[which] === row.name;
        radio.addEventListener('change', () => {
          look.choice[which] = row.name;
          try {
            localStorage.setItem(CHOICE_KEY, JSON.stringify(look.choice));
          } catch {
            // The pick holds until the page closes.
          }
          wear();
        });
        label.append(radio, make('span', 'text', row.label));
        return label;
      }),
    );
    // A pick that Vortex no longer offers shows as the default it falls back to.
    if (!rows.some((row) => row.name === look.choice[which])) box.querySelector('input')?.setAttribute('checked', '');
  }
}

/** Drops the requests answered on the desktop, or by another phone, and shows the next if the one shown is gone. */
function closeStaleAsk() {
  for (const session of [...state.asks.keys()]) {
    if (sessionOf(session)?.status !== 'asking') state.asks.delete(session);
  }
  if (state.asking && !state.asks.has(state.asking.session)) turnToAsk();
  else drawAskSession();
}

/** @param {Permission} permission */
function ask(permission) {
  // Set again, it goes behind what other sessions already wait for.
  state.asks.delete(permission.session);
  state.asks.set(permission.session, permission);
  turnToAsk(permission);
}

/**
 * Shows the request to answer now. One whose sheet is open stays until it is
 * answered: another taking its place would be answered by mistake.
 * @param {Permission} [fresh]  one that just came
 */
function turnToAsk(fresh) {
  const open = state.asking !== null && askSheet().open;
  const next = askToShow(state.asks, state.asking, open, fresh);
  const same = next !== null && next.session === state.asking?.session && next.request === state.asking.request;
  if (!same) {
    if (open) askSheet().close();
    state.asking = next;
    if (next) drawAsk(next);
  }
  drawUnsent(false);
  drawAskSession();
  // A sheet that is open is not taken from the person; the banner says it waits.
  if (next && (fresh || !same) && mayInterrupt(openSheetId())) openSheet(askSheet());
  show();
}

/** @param {Permission} permission */
function drawAsk(permission) {
  if (permission.questions?.length) {
    drawQuestions(permission);
    return;
  }
  ui.permissionTitle.textContent = permission.title;
  const detail = permission.detail.trim();
  if (permission.edit) ui.permissionDetail.replaceChildren(...diffLines(permission.detail));
  else ui.permissionDetail.textContent = permission.detail;
  // What cannot be read here is not what the thumb should find first.
  ui.permissionDetail.hidden = detail === '';
  ui.permissionBlind.hidden = detail !== '';
  ui.allow.classList.toggle('primary', detail !== '');
  ui.deny.classList.toggle('primary', detail === '');
  ui.deny.textContent = permission.no || 'Deny';
  ui.permissionNote.hidden = !permission.note;
  ui.permissionNoteText.value = '';
  ui.allowSession.textContent = permission.lasting ?? '';
  ui.permissionAllows.textContent = permission.allows ?? '';
  confirmAllow(false);
}

/** Asks once more before the answer that lets the agent go on, with the ones that also hold for later. */
function confirmAllow(/** @type {boolean} */ asked) {
  const yes = state.asking?.yes || 'Allow';
  ui.permissionConfirm.hidden = !asked;
  ui.allow.textContent = asked ? `Yes, ${yes.charAt(0).toLowerCase()}${yes.slice(1)}` : `${yes}…`;
  ui.allowSession.hidden = !asked || ui.allowSession.textContent === '';
  ui.permissionAllows.hidden = ui.allowSession.hidden || ui.permissionAllows.textContent === '';
}

/** Whose request is shown, and how many more wait behind it. */
function drawAskSession() {
  if (!state.asking) return;
  const session = sessionOf(state.asking.session);
  const parts = session ? [session.title || 'New session', ...describeParts(session)] : [];
  const more = state.asks.size - 1;
  if (more > 0) parts.push(`${more} more waiting`);
  fillMeta(state.asking.questions?.length ? ui.questionsSession : ui.permissionSession, parts);
}

function drawUnsent(/** @type {boolean} */ unsent) {
  ui.permissionUnsent.hidden = !unsent;
  ui.questionsUnsent.hidden = !unsent;
}

/** How long after an answer the next request shows, so a second tap on the last one's button does not answer it. */
const NEXT_ASK_AFTER = 500;

/**
 * Sends the answer to the request shown, or says that it cannot and keeps it.
 * @param {object} message
 */
function sendAnswer(message) {
  const asking = state.asking;
  if (!asking) return;
  if (!reachable()) {
    drawUnsent(true);
    return;
  }
  send({ ...message, session: asking.session, request: asking.request });
  state.asks.delete(asking.session);
  askSheet().close();
  state.asking = null;
  show();
  window.setTimeout(() => {
    if (!state.asking) turnToAsk();
  }, NEXT_ASK_AFTER);
}

/** @param {Permission} permission */
function drawQuestions(permission) {
  const questions = permission.questions ?? [];
  const picks = questions.map(() => new Set());
  const owns = questions.map(() => '');
  const answers = () => questions.map((question, i) => answerOf(question, picks[i], owns[i]));
  const refresh = () => {
    ui.sendAnswers.disabled = answers().some((one) => one === '');
  };
  ui.questionsForm.replaceChildren(
    ...questions.map((question, i) => {
      const legend = question.header ? `${question.header}: ${question.text}` : question.text;
      const group = choiceGroup(legend, question.options ?? [], {
        name: `question-${i}`,
        multiple: question.multi_select,
        selected: picks[i],
        pick: (id, on) => {
          if (!question.multi_select) picks[i].clear();
          if (on) picks[i].add(id);
          else picks[i].delete(id);
          refresh();
        },
      });
      const own = document.createElement('input');
      own.type = 'text';
      own.className = 'own';
      own.placeholder = 'Or write your own answer';
      own.autocomplete = 'off';
      own.setAttribute('aria-label', `Your own answer to: ${question.text}`);
      own.addEventListener('input', () => {
        owns[i] = own.value;
        refresh();
      });
      group.append(own);
      return group;
    }),
  );
  ui.sendAnswers.onclick = () => {
    sendAnswer({ type: 'answer_questions', answers: answers() });
  };
  refresh();
}

/** The row above the composer: what the session is set to, and Stop. */
/** The harnesses a chat may be continued in, other than its own. */
function otherHarnesses(/** @type {Controls} */ controls) {
  return (controls.harnesses ?? []).filter((one) => one.id !== controls.harness);
}

/**
 * Continues the chat in another harness, with one of its accounts. It starts
 * a conversation there, told this one, so it is asked first.
 * @param {import('./state.js').Harness} harness
 * @param {string} account  empty is the harness's usual sign-in
 */
function continueIn(harness, account) {
  const session = state.watching;
  if (!session) return;
  const label = account ? (harness.accounts?.find((one) => one.id === account)?.name ?? account) : 'its usual sign-in';
  if (confirm(`Continue this session in ${harness.name} with ${label}? It starts a new one there, which is told what was said so far.`)) {
    if (act({ type: 'set_account', session, harness: harness.id, account })) ui.controlsSheet.close();
  } else {
    drawControls();
  }
}

/** The widths of the placeholder chips: those of the icon chips of a mode, a model, an effort and an account. */
const SKELETON_WIDTHS = ['2rem', '2rem', '2rem', '2rem'];

/** A chip's place, with nothing in it yet. */
function skeletonChip(/** @type {string} */ width) {
  const element = make('span', 'chip skeleton');
  element.setAttribute('aria-hidden', 'true');
  element.style.inlineSize = width;
  return element;
}

/** @type {ReturnType<typeof setInterval> | null} */
let workingTick = null;

/**
 * The working row: while this chat's turn runs, Vortex's own words for it and
 * the turn's time, which the phone counts by itself from when the turn began:
 * the clock and the glyph move without a frame a second from Vortex.
 */
function drawWorking() {
  const here = state.view === 'chat' && state.controls?.session === state.watching;
  const words = here ? workingWords(state.controls) : '';
  ui.working.hidden = words === '';
  if (words) ui.workingText.textContent = words;
  drawClock();
  if (!words && workingTick !== null) {
    clearInterval(workingTick);
    workingTick = null;
  } else if (words && workingTick === null) {
    workingTick = setInterval(drawClock, 1000);
  }
}

function drawClock() {
  const here = state.view === 'chat' && state.controls?.session === state.watching;
  ui.workingClock.textContent = here ? turnClock(state.controls, Date.now()) : '';
}

function drawChips() {
  const controls = state.controls;
  drawLimit();
  drawWaiting();
  drawWorking();
  // Stop sits by Send: a control that has to be found in a row that scrolls sideways is not one.
  ui.stop.hidden = !(controls?.session === state.watching && controls?.running);
  if (!controls || controls.session !== state.watching) {
    // Until Vortex says what the chat is set to, the row holds its place, so
    // the chips that come do not move the chat up under the reader.
    const waiting = state.view === 'chat' && state.awaitingControls;
    ui.chips.replaceChildren(...(waiting ? SKELETON_WIDTHS.map(skeletonChip) : []));
    if (waiting) ui.chips.setAttribute('aria-busy', 'true');
    else ui.chips.removeAttribute('aria-busy');
    showChipRow();
    return;
  }
  ui.chips.removeAttribute('aria-busy');
  const chips = settingChips(controls);
  const waiting = Object.keys(state.chosen).length > 0;
  for (const one of chips) one.setAttribute('aria-busy', String(waiting));
  ui.chips.replaceChildren(...chips);
  showChipRow();
}

/**
 * The chat's settings as the desktop's composer strip has them in a narrow
 * chat: the mode, the model and the effort, then the account, each its icon
 * alone, its value said to a screen reader and shown in its own sheet.
 * @param {Controls} controls
 */
function settingChips(controls) {
  const now = shown(controls, state.chosen);
  /** @param {Choice[] | undefined} list @param {string} id */
  const nameOf = (list, id) => list?.find((one) => one.id === id)?.name ?? id;
  const model = controls.models?.find((one) => one.id === now.model);
  const chips = [];
  if (controls.modes?.length) chips.push(modeChip(controls, now.mode, nameOf(controls.modes, now.mode)));
  if (controls.models?.length) chips.push(settingChip('model', model?.name ?? now.model));
  if (model?.efforts?.length) chips.push(settingChip('effort', nameOf(model.efforts, now.effort)));
  // A chat on the harness's own sign-in has no account named, and is the one that most needs the way to another.
  if (controls.accounts?.length || otherHarnesses(controls).length) chips.push(settingChip('account', nameOf(withUsual(controls.accounts), now.account)));
  return chips;
}

/** Each setting's name, as its sheet's title, and its icon, as the desktop's strip draws it. */
const CONTROL_HEADS = /** @type {Record<ControlKind, [string, string]>} */ ({ mode: ['Permission mode', 'pencil'], model: ['Model', 'sparkles'], effort: ['Effort', 'brain'], account: ['Account', 'user-round'] });

/**
 * A setting's chip: its icon, which opens its sheet.
 * @param {ControlKind} kind
 * @param {string} value
 */
function settingChip(kind, value) {
  const [name, mark] = CONTROL_HEADS[kind];
  const element = button('chip icon-only', '');
  element.setAttribute('aria-label', `${name}: ${value}`);
  element.append(icon(mark));
  element.addEventListener('click', () => openControls(kind));
  return element;
}

/**
 * The mode's chip: one that runs everything without asking has a mark and an
 * ink of its own, as whoever writes from here would else expect to be asked.
 * @param {Controls} controls
 * @param {string} mode
 * @param {string} name
 */
function modeChip(controls, mode, name) {
  const own = mode === controls.mode;
  const chip = settingChip('mode', (own && controls.mode_name) || name);
  if (own && controls.unasked) {
    chip.classList.add('unasked');
    chip.replaceChildren(icon('shield-alert'));
  }
  return chip;
}

/** The row shows while it holds a chip, at its start or its end. */
function showChipRow() {
  ui.chipRow.hidden = ui.chipRow.querySelector('.chip:not([hidden])') === null;
}

function stopTurn() {
  if (state.watching) act({ type: 'stop', session: state.watching });
}

/** The chips at the end of the row, by the detail meter each opens. */
const DETAIL_CHIPS = /** @type {const} */ ([['Subagents', 'agentsChip'], ['Resources', 'processesChip'], ['Terminals', 'terminalsChip'], ['Git', 'gitChip']]);

/** The usage beside the title, as the desktop shows it beside the session's name; it changes with every request. */
function drawUsageChip() {
  const chatting = state.view === 'chat' && sessionOf(state.watching) !== undefined;
  const usage = usageMeters(state.meters);
  ui.usageChip.hidden = !chatting || usage.length === 0;
  if (!ui.usageChip.hidden) {
    ui.usageChip.setAttribute('aria-label', `Usage: ${meterSummary(usage)}`);
    const long = make('span', 'long');
    const short = make('span', 'short');
    fillMeta(long, meterParts(usage));
    fillMeta(short, meterParts(usage, true));
    ui.usageChip.replaceChildren(long, short);
  }
  // The subagents, processes, terminals and repository each have a chip of their own at the end of the row, as on the desktop.
  for (const [name, key] of DETAIL_CHIPS) {
    const meter = chatting ? detailMeters(state.meters).find((one) => one.name === name) : undefined;
    setChip(ui[key], meter && chipWord(meter), meter && `${name}: ${meter.value}`);
  }
  const context = contextPercent(state.meters);
  setChip(ui.contextChip, chatting && context !== undefined ? `${context}%` : undefined, `Context window ${context}%`);
  showChipRow();
}

/**
 * Shows `chip` with `word`, or hides it when there is none.
 * @param {HTMLButtonElement} chip
 * @param {string | undefined} word
 * @param {string | undefined} label
 */
function setChip(chip, word, label) {
  chip.hidden = word === undefined;
  if (word === undefined) return;
  chip.setAttribute('aria-label', label ?? word);
  const span = chip.querySelector('span');
  if (span) span.textContent = word;
}

/** New meters change the chips' words, and the sheets if they are open; nothing else moves. */
function drawMeters() {
  drawUsageChip();
  if (ui.usageSheet.open) drawUsage();
  if (!ui.detailsSheet.open) return;
  // What the open list is of has changed, so the list may have too.
  const now = topicMeter();
  if (now !== askedAt) askTopic();
  drawDetails();
}

/** The meter of the open list, as last asked by. */
let askedAt = '';
const topicMeter = () => JSON.stringify(detailMeters(state.meters).find((one) => one.name === state.detailsTopic));

/** Asks for what the details sheet lists. @param {boolean} [opening]  the sheet opens: the commits are asked for too */
function askTopic(opening = false) {
  const session = state.watching;
  askedAt = topicMeter();
  if (!session) return;
  switch (state.detailsTopic) {
    case 'Subagents': send({ type: 'agents', session }); break;
    case 'Resources': send({ type: 'processes', session }); break;
    case 'Terminals': send({ type: 'terminals', session }); break;
    case 'Git':
      send({ type: 'changes', session });
      if (opening) send({ type: 'history', session });
      break;
  }
}

// What a terminal writes changes no meter, so its lines are asked for while they are looked at.
setInterval(() => {
  if (ui.detailsSheet.open && state.detailsTopic === 'Terminals' && state.watching && document.visibilityState === 'visible') {
    send({ type: 'terminals', session: state.watching });
  }
}, TERMINALS_EVERY);

/** @param {boolean} context  the sheet is asked for the context window, which it then shows first */
function openUsage(context) {
  state.contextFirst = context;
  drawUsage();
  openSheet(ui.usageSheet);
}

/** The button under a context window that fills up, for an agent that takes `/compact`. */
function compactButton() {
  const session = state.watching;
  const takes = session && (state.commands.get(session) ?? []).some((command) => command.name === 'compact');
  if (!takes || (contextPercent(state.meters) ?? 0) < NEARLY_FULL) return [];
  const compact = button('wide', 'Compact now');
  compact.addEventListener('click', () => {
    if (act({ type: 'send', session, text: '/compact' })) ui.usageSheet.close();
  });
  compact.disabled = state.controls?.running ?? false;
  return [compact, make('p', 'caption', 'Sums the messages up in place. The agent forgets their details.')];
}

/**
 * Opens the details sheet on one of the session's detail meters, and asks
 * for what its page lists.
 * @param {DetailTopic} topic
 */
function openDetails(topic) {
  state.detailsTopic = topic;
  askTopic(true);
  drawDetails();
  openSheet(ui.detailsSheet);
}

/** The session's meters, as the desktop's strip and usage panel show them. */
function drawUsage() {
  const all = usageMeters(state.meters);
  const limits = limitMeters(all);
  const isContext = (/** @type {import('./state.js').Meter} */ meter) => meter.name === CONTEXT_METER;
  const others = all.filter((meter) => !limits.includes(meter));
  const titled = limits.length > 0 && others.length > 0;
  const plan = [...(titled ? [make('h3', 'section-title', 'Plan limits')] : []), ...limits.map((meter) => meterView(meter))];
  const session = [
    ...(titled ? [make('h3', 'section-title', 'This session')] : []),
    ...others.toSorted((a, b) => Number(isContext(b)) - Number(isContext(a)))
      .flatMap((meter) => (isContext(meter) ? [meterView(meter), ...compactButton()] : [meterView(meter)])),
  ];
  ui.usageBody.replaceChildren(...(state.contextFirst ? [...session, ...plan] : [...plan, ...session]));
}
// How long a limit takes to open is counted here, so an open sheet goes on counting.
setInterval(() => {
  if (ui.usageSheet.open) drawUsage();
}, 30000);

/** The details sheet's title and the icon of each detail meter. */
const DETAIL_HEADS = /** @type {Record<DetailTopic, [string, string]>} */ ({ Subagents: ['Subagents', 'bot'], Resources: ['Processes', 'cpu'], Terminals: ['Terminals', 'square-terminal'], Git: ['Git', 'git-branch'] });

/** Makes `box` hold `nodes`, and leaves it alone when it does: a field put in again loses the focus. */
function hold(/** @type {HTMLElement} */ box, /** @type {HTMLElement[]} */ nodes) {
  const now = Array.from(box.children);
  if (now.length !== nodes.length || nodes.some((node, at) => node !== now[at])) box.replaceChildren(...nodes);
}

/** The parts of the details sheet that stay while what is in them changes. */
const detailParts = { meter: make('div'), list: make('div') };

/** What the desktop's subagent, process, terminal or Git page says of the session: its figures, then its list. */
function drawDetails() {
  const topic = state.detailsTopic;
  const [title, mark] = DETAIL_HEADS[topic];
  ui.detailsTitle.textContent = title;
  const meter = detailMeters(state.meters).find((one) => one.name === topic);
  const session = state.watching ?? '';
  const agents = state.agents.get(session);
  // A list says of each one what the meter's notes say of all, but for how far the branch is from its remote.
  const told = (topic === 'Subagents' && agents) || (topic === 'Git' && gitPage.changes) || topic === 'Terminals';
  const distance = (/** @type {string} */ note) => note.startsWith('\u2191');
  const figures = meter && told ? { ...meter, notes: (meter.notes ?? []).filter(distance) } : meter;
  detailParts.meter.replaceChildren(...(figures ? [meterView(figures, mark)] : []));
  /** @type {HTMLElement[]} */
  let lists = [detailParts.list];
  if (topic === 'Subagents') {
    detailParts.list.replaceChildren(
      agents
        ? agentList(agents, { open: showAgent, stop: (agent) => ofWatched({ type: 'stop_agent', entry: agent.entry }) })
        : subagentList(state.entries.get(session), showDetail),
    );
  }
  if (topic === 'Terminals') lists = [terminals.element];
  if (topic === 'Resources') {
    const known = state.processes.get(session);
    detailParts.list.replaceChildren(known ? processList(known.processes, known.more) : make('p', 'caption', 'Reading the processes'));
  }
  if (topic === 'Git') {
    const commits = state.history.get(session);
    detailParts.list.replaceChildren(
      make('h3', 'list-head', 'Commits'),
      !commits ? make('p', 'caption', 'Reading the history') : commits.length === 0 ? make('p', 'caption', 'No commits yet.') : commitList(commits, showCommit),
    );
    lists = [gitPage.element, detailParts.list];
  }
  hold(ui.detailsBody, [detailParts.meter, ...lists]);
}

/**
 * Opens the sheet of the chip tapped: one setting's choices, so each chip
 * has a sheet of its own.
 * @param {ControlKind} kind
 */
function openControls(kind) {
  state.controlsKind = kind;
  drawControls();
  openSheet(ui.controlsSheet);
}

/** The choices of the setting the controls sheet is open on, for what Vortex offered. */
function drawControls() {
  const controls = state.controls;
  if (!controls) return;
  const kind = state.controlsKind;
  const now = shown(controls, state.chosen);
  ui.controlsTitle.textContent = CONTROL_HEADS[kind][0];
  /** @param {string} legend @param {Choice[] | undefined} choices */
  const group = (legend, choices) =>
    choices?.length
      ? [choiceGroup(legend, choices, { name: kind, selected: new Set([now[kind]]), pick: (id, on) => on && choose(kind, id) })]
      : [];
  if (kind !== 'account') {
    const choices = kind === 'model' ? controls.models : kind === 'effort' ? controls.models?.find((one) => one.id === now.model)?.efforts : controls.modes;
    const groups = group(CONTROL_HEADS[kind][0], choices);
    // The sheet's title names the list already.
    for (const one of groups) one.querySelector('legend')?.classList.add('visually-hidden');
    const warning = kind === 'mode' && !state.chosen.mode ? modeWarning(controls) : '';
    ui.controlsBody.replaceChildren(...(warning ? [make('p', controls.unasked ? 'warning' : 'caption', warning)] : []), ...groups);
    return;
  }
  ui.controlsBody.replaceChildren(
    ...group(controls.harnesses?.find((one) => one.id === controls.harness)?.name ?? 'This harness', controls.accounts),
    ...otherHarnesses(controls).map((harness) =>
      choiceGroup(`Continue in ${harness.name}`, withUsual(harness.accounts), {
        name: `harness-${harness.id}`,
        selected: new Set(),
        pick: (id, on) => on && continueIn(harness, id),
      })),
  );
  if (controls.running) {
    ui.controlsBody.append(make('p', 'caption', 'The account can change once the running turn has ended.'));
  }
}

/** @param {ControlKind} kind @param {string} id */
function choose(kind, id) {
  const session = state.watching;
  if (!session) return;
  const asked = {
    model: { type: 'set_model', session, model: id },
    effort: { type: 'set_effort', session, effort: id },
    mode: { type: 'set_mode', session, mode: id },
    account: { type: 'set_account', session, account: id },
  };
  if (!act(asked[kind])) return;
  state.chosen = { ...state.chosen, [kind]: id };
  drawChips();
}

/** Where a new session starts and in which mode, then the harness and its accounts. */
function drawNew() {
  const where = state.newIn;
  fillMeta(ui.newWhere, where ? [where.project, where.mode ? `Starts in ${where.mode}` : ''].filter(Boolean) : []);
  const harnesses = state.harnesses.length > 0 ? state.harnesses : (state.controls?.harnesses ?? []);
  if (!harnesses.some((one) => one.id === state.pick.harness)) {
    state.pick = { harness: harnesses[0]?.id || '', account: '' };
  }
  const accounts = harnesses.find((one) => one.id === state.pick.harness)?.accounts ?? [];
  const redraw = () => drawNew();
  ui.newBody.replaceChildren(
    choiceGroup('Harness', harnesses, {
      name: 'harness',
      selected: new Set([state.pick.harness]),
      pick: (id, on) => {
        if (!on) return;
        state.pick = { harness: id, account: '' };
        redraw();
      },
    }),
    choiceGroup('Account', withUsual(accounts), {
      name: 'new-account',
      selected: new Set([state.pick.account]),
      pick: (id, on) => {
        if (on) state.pick.account = id;
      },
    }),
  );
}

/** Tells the relay whether this app is showing, so it wakes the phone only when it is not. */
function tellVisibility() {
  const { socket } = state;
  if (socket?.readyState === WebSocket.OPEN) socket.send(document.visibilityState === 'visible' ? 'visible' : 'hidden');
}
document.addEventListener('visibilitychange', tellVisibility);

/** The notifications switch, as the browser and the relay stand. */
async function drawNotify() {
  const subscribed = (await notify.current().catch(() => null)) !== null;
  const status = notifyStatus({
    supported: notify.supported(),
    installed: notify.installed(),
    ios: notify.isIos(),
    permission: 'Notification' in window ? Notification.permission : 'denied',
    subscribed,
  });
  ui.notifyOn.checked = status === 'on';
  ui.notifyOn.disabled = status !== 'on' && status !== 'off';
  ui.notifyKinds.hidden = status !== 'on';
  ui.notifyAsk.checked = state.kinds.ask;
  ui.notifyDone.checked = state.kinds.done;
  ui.notifyNote.textContent = NOTIFY_NOTES[status];
  const room = state.pairing?.room;
  const sent = status === 'on' && room ? await notify.lastPush(room).catch(() => null) : null;
  ui.factPush.textContent = sent
    ? `${sent.kind}, ${sent.status === 201 ? 'accepted' : `refused (${sent.status})`}, ${stampWords(sent.at)}`
    : 'None yet';
}

/** @param {() => Promise<void>} change */
async function notifying(change) {
  try {
    await change();
  } catch (error) {
    toast(error instanceof Error ? error.message : 'Notifications could not be changed.');
  }
  drawNotify();
}

ui.notifyOn.addEventListener('change', () => {
  const room = state.pairing?.room;
  if (!room) return;
  const on = ui.notifyOn.checked;
  notifying(async () => {
    // Asking must come from the tap itself, before anything is awaited.
    if (!on) return notify.unsubscribe(room);
    if ((await Notification.requestPermission()) === 'granted') await notify.subscribe(room, state.kinds);
  });
});
for (const [box, kind] of /** @type {const} */ ([[ui.notifyAsk, 'ask'], [ui.notifyDone, 'done']])) {
  box.addEventListener('change', () => {
    state.kinds = { ...state.kinds, [kind]: box.checked };
    localStorage.setItem(KINDS_KEY, JSON.stringify(state.kinds));
    const room = state.pairing?.room;
    if (room) notifying(() => notify.subscribe(room, state.kinds));
  });
}

function connect() {
  const { pairing } = state;
  if (!pairing) return;
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const socket = new WebSocket(`${scheme}://${location.host}/room/${pairing.room}?role=phone`);
  socket.binaryType = 'arraybuffer';
  state.socket = socket;
  socket.addEventListener('open', () => {
    if (state.socket !== socket) return;
    state.retry = RETRY_FIRST;
    state.heard = false;
    state.away = false;
    state.frames = { read: 0, unreadable: 0 };
    state.openedAt = Date.now();
    state.lastPong = Date.now();
    clearTimeout(state.heartbeatTimer);
    state.heartbeatTimer = setTimeout(() => pingRelay(socket), PHONE_PING_EVERY);
    // Home says Vortex is not answering once it has been quiet this long.
    setTimeout(() => {
      if (state.socket === socket) show();
    }, SILENT_AFTER);
    tellVisibility();
    // Always something: Vortex that has just been given this pairing waits for a message of this phone's before it takes it.
    send({ type: 'watch', session: state.watching ?? '' });
  });
  socket.addEventListener('message', async (event) => {
    if (state.socket !== socket) return;
    if (event.data === 'pong') {
      state.lastPong = Date.now();
      return;
    }
    if (event.data === 'desktop-gone') {
      vortexGone();
      return;
    }
    if (!(event.data instanceof ArrayBuffer) || !state.channel) return;
    try {
      const plain = await state.channel.open(new Uint8Array(event.data));
      const first = !state.heard;
      state.heard = true;
      state.lost = false;
      state.away = false;
      state.frames.read += 1;
      if (first) show();
      receive(JSON.parse(decoder.decode(plain)));
    } catch {
      // A frame that is not Vortex's is dropped; the connection stays.
      state.frames.unreadable += 1;
    }
  });
  socket.addEventListener('close', () => {
    if (state.socket !== socket || !state.pairing) return;
    clearTimeout(state.heartbeatTimer);
    state.lost = true;
    // What was asked for last may or may not have been done; Vortex says which once it is there again.
    gitPage.settle(true);
    state.unanswered?.settle('unknown');
    drawReconnect();
    state.retryTimer = setTimeout(connect, state.retry);
    state.retry = Math.min(state.retry * 2, RETRY_LAST);
  });
  drawReconnect();
}

/** The relay says that Vortex is not there: closed, asleep or offline. It is heard again as it comes back. */
function vortexGone() {
  state.heard = false;
  state.away = true;
  gitPage.settle(true);
  state.unanswered?.settle('unknown');
  show();
}

/** A WebSocket can stay open after its network path has gone away. Confirm the relay answers and replace a silent socket. */
function pingRelay(/** @type {WebSocket} */ socket) {
  if (state.socket !== socket || socket.readyState !== WebSocket.OPEN) return;
  if (Date.now() - state.lastPong >= PHONE_SILENCE_LIMIT) {
    reconnect();
    return;
  }
  socket.send('ping');
  state.heartbeatTimer = setTimeout(() => pingRelay(socket), PHONE_PING_EVERY);
}

/** The retry button is there while the connection to the relay is down. */
function drawReconnect() {
  show();
}

/** Tries again now instead of at the end of the wait; the old socket's close is then not its business. */
function reconnect() {
  if (!state.pairing || !state.channel) return;
  clearTimeout(state.retryTimer);
  clearTimeout(state.heartbeatTimer);
  const old = state.socket;
  state.socket = null;
  old?.close();
  state.retry = RETRY_FIRST;
  connect();
}

/**
 * A phone drops its sockets in the background and gets its network back
 * unannounced, and a socket that lost its network is not always seen to be
 * closed: it stays open, hearing nothing and sending into the void. A network
 * that returns, or an app that was away for a while, gets a new one.
 */
function reconnectIfStale(/** @type {boolean} */ netBack) {
  if (netBack || mayReconnect(state.socket?.readyState)) reconnect();
}
/** When the app was last hidden. */
let hiddenAt = 0;
const AWAY_FOR = 20000;
ui.reconnect.addEventListener('click', reconnect);
ui.usageChip.addEventListener('click', () => openUsage(false));
ui.agentsChip.addEventListener('click', () => openDetails('Subagents'));
ui.processesChip.addEventListener('click', () => openDetails('Resources'));
ui.terminalsChip.addEventListener('click', () => openDetails('Terminals'));
ui.gitChip.addEventListener('click', () => openDetails('Git'));
ui.contextChip.addEventListener('click', () => openUsage(true));
window.addEventListener('online', () => reconnectIfStale(true));
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') {
    hiddenAt = Date.now();
    return;
  }
  reconnectIfStale(hiddenAt > 0 && Date.now() - hiddenAt >= AWAY_FOR);
});

/** A subscription can change under the app (a key, a rotated address): the relay is told again. */
async function keepNotifications(/** @type {string} */ room) {
  if (!notify.supported() || Notification.permission !== 'granted') return;
  if ((await notify.current().catch(() => null)) === null) return;
  await notify.subscribe(room, state.kinds).catch(() => undefined);
}

async function start() {
  forgetDrafts(localStorage, Date.now());
  // A reload inside a chat starts on the sessions; the entry the chat left would make back do nothing.
  if (history.state?.chat) history.replaceState(null, '');
  const link = parseFragment(location.hash);
  const invite = parseInvite(location.hash);
  if (link) localStorage.setItem(STORAGE, JSON.stringify(link));
  if (link || invite) history.replaceState(null, '', location.pathname);
  state.pairing = readPairing();
  // A link opened by the camera is not yet the person's choice to pair: it waits for a tap.
  if (invite) openInvite(invite, false);
  show();
  if (!state.pairing) {
    return;
  }
  await begin(state.pairing);
}

/** Follows Vortex through the pairing, which is kept on this phone until it is unpaired. */
async function begin(/** @type {{ room: string, key: string }} */ pairing) {
  state.pairing = pairing;
  show();
  state.channel = await Channel.create(fromBase64Url(pairing.key), 'phone');
  connect();
  keepNotifications(pairing.room);
}

/** Pairs with what was entered or scanned; the text is never kept, shown again or logged. */
async function pairWith(/** @type {string} */ text) {
  const read = readPairingInput(text, location.origin);
  if ('error' in read) {
    ui.pairError.textContent = read.error;
    ui.pairError.hidden = false;
    // A field with something wrong in it says so and points at why; focus goes back to it to be fixed.
    if (!ui.manual.hidden) {
      ui.manualLink.setAttribute('aria-invalid', 'true');
      ui.manualLink.setAttribute('aria-describedby', 'pair-error');
      ui.manualLink.focus();
    }
    return;
  }
  clearLinkError();
  ui.pairError.hidden = true;
  ui.manualLink.value = '';
  ui.manual.hidden = true;
  // Scanned or pasted here, so the person has chosen: the request goes at once.
  if ('invite' in read) {
    openInvite(read.invite, true);
    return;
  }
  localStorage.setItem(STORAGE, JSON.stringify(read));
  await begin(read);
}

/** Starts using an invitation; `claim` sends the request now, else after a tap. */
function openInvite(/** @type {{ room: string, key: string }} */ invite, /** @type {boolean} */ claim) {
  endInvite();
  state.invite = { room: invite.room, secret: fromBase64Url(invite.key), phase: 'ready', code: '', text: '', socket: null, timer: undefined };
  drawInvite();
  show();
  if (claim) claimInvite();
}

/** Drops the invitation, and with it its room and its wait. */
function endInvite() {
  const { invite } = state;
  if (!invite) return;
  state.invite = null;
  clearTimeout(invite.timer);
  invite.socket?.close();
  show();
}

function failInvite(/** @type {NonNullable<typeof state.invite>} */ invite, /** @type {string} */ text) {
  if (state.invite !== invite) return;
  clearTimeout(invite.timer);
  invite.socket?.close();
  invite.phase = 'failed';
  invite.text = text;
  drawInvite();
}

function drawInvite() {
  const { invite } = state;
  if (!invite) return;
  const copy = {
    ready: ['Pair this phone with Vortex?', 'Vortex will ask you to allow it, on your computer.'],
    asking: ['Allow it in Vortex', 'Vortex is asking you to allow this phone. Check that it shows this code:'],
    failed: ['This phone was not paired', invite.text],
  }[invite.phase];
  ui.inviteTitle.textContent = copy[0];
  ui.inviteText.textContent = copy[1];
  ui.inviteCode.hidden = invite.phase !== 'asking';
  ui.inviteCode.textContent = invite.code;
  // A browser outside the Home Screen app on an iPhone keeps a pairing of its own.
  ui.inviteNote.hidden = !(invite.phase === 'ready' && /iPhone|iPad/.test(navigator.userAgent) && /** @type {any} */ (navigator).standalone !== true);
  ui.inviteGo.hidden = invite.phase !== 'ready';
  ui.inviteCancel.textContent = invite.phase === 'failed' ? 'Close' : 'Cancel';
}

/** Asks Vortex, in the invitation's room, to let this phone in. */
async function claimInvite() {
  const invite = state.invite;
  if (!invite || invite.phase !== 'ready') return;
  invite.phase = 'asking';
  const nonce = newNonce();
  invite.code = await pairCode(invite.secret, nonce);
  const channel = await Channel.create(invite.secret, 'phone', undefined, true);
  drawInvite();
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const socket = new WebSocket(`${scheme}://${location.host}/room/${invite.room}?role=phone`);
  socket.binaryType = 'arraybuffer';
  invite.socket = socket;
  invite.timer = setTimeout(() => failInvite(invite, 'Vortex did not allow it in time. Ask Vortex for a new code.'), INVITE_WAIT);
  socket.addEventListener('open', async () => {
    socket.send(await channel.seal(encoder.encode(claimText(deviceName(navigator.userAgent), nonce))));
  });
  socket.addEventListener('message', async (event) => {
    if (!(event.data instanceof ArrayBuffer) || state.invite !== invite) return;
    try {
      const message = JSON.parse(decoder.decode(await channel.open(new Uint8Array(event.data))));
      if (message.type !== 'pair_grant' || typeof message.sealed !== 'string') return;
      const pairing = await openGrant(invite.secret, nonce, message.sealed);
      await adopt(pairing);
    } catch {
      // A frame that is not Vortex's answer is dropped; the wait goes on.
    }
  });
  socket.addEventListener('close', (event) => {
    failInvite(
      invite,
      event.code === 4000
        ? 'Someone else joined this invitation, so it was closed. Ask Vortex for a new code.'
        : 'The invitation ended before Vortex let this phone in. Ask Vortex for a new code.',
    );
  });
}

/** Keeps the pairing Vortex handed over, in the place of any before it, and follows it. */
async function adopt(/** @type {{ room: string, key: string }} */ pairing) {
  if (state.pairing) {
    // The browser's subscription stays: the new room is told of it in `begin`.
    await notify.forget(state.pairing.room);
    forgetSessions();
  }
  localStorage.setItem(STORAGE, JSON.stringify(pairing));
  // The invitation's close must not read as a failure now.
  const invite = state.invite;
  state.invite = null;
  clearTimeout(invite?.timer);
  invite?.socket?.close();
  await begin(pairing);
}

ui.inviteGo.addEventListener('click', claimInvite);
ui.inviteCancel.addEventListener('click', endInvite);

/** The field is valid again once it is edited. */
function clearLinkError() {
  ui.manualLink.removeAttribute('aria-invalid');
  ui.manualLink.removeAttribute('aria-describedby');
}
ui.manualLink.addEventListener('input', () => {
  clearLinkError();
  ui.pairError.hidden = true;
});
ui.enter.addEventListener('click', () => {
  ui.manual.hidden = !ui.manual.hidden;
  ui.pairError.hidden = true;
  if (!ui.manual.hidden) ui.manualLink.focus();
});
ui.manual.addEventListener('submit', (event) => {
  event.preventDefault();
  pairWith(ui.manualLink.value);
});

/** @type {(() => void) | null} */
let stopScan = null;
ui.scan.hidden = !canScan();
ui.scan.addEventListener('click', async () => {
  ui.pairError.hidden = true;
  openSheet(ui.scanSheet);
  const stop = await scan(
    ui.scanVideo,
    (text) => {
      ui.scanSheet.close();
      pairWith(text);
    },
    (message) => {
      ui.scanSheet.close();
      ui.pairError.textContent = message;
      ui.pairError.hidden = false;
    },
  );
  // The sheet may have been closed while the camera was starting.
  if (ui.scanSheet.open) stopScan = stop;
  else stop();
});
ui.scanSheet.addEventListener('close', () => {
  stopScan?.();
  stopScan = null;
});

function readPairing() {
  try {
    const kept = JSON.parse(localStorage.getItem(STORAGE) ?? 'null');
    return parseFragment(`#v=1&room=${kept?.room}&key=${kept?.key}`);
  } catch {
    return null;
  }
}

ui.back.addEventListener('click', closeChat);
ui.stop.addEventListener('click', stopTurn);
ui.tabHome.addEventListener('click', () => goTo('home'));
ui.tabAccounts.addEventListener('click', () => goTo('accounts'));
ui.tabSettings.addEventListener('click', () => goTo('settings'));
window.addEventListener('popstate', () => {
  if (state.view === 'chat') leave();
});
ui.banner.addEventListener('click', () => openSheet(askSheet()));
ui.sessionMore.addEventListener('click', () => {
  const session = sessionOf(state.watching);
  if (!session) return;
  ui.sessionTitle.textContent = session.title || 'New session';
  ui.sessionCloseNote.textContent = closingNote(session);
  openSheet(ui.sessionSheet);
});
ui.sessionClose.addEventListener('click', () => {
  // The chat closes here once Vortex no longer lists it.
  if (state.watching && act({ type: 'close_session', session: state.watching })) ui.sessionSheet.close();
});
ui.startSession.addEventListener('click', () => {
  const from = state.newIn?.from;
  if (!from || !state.pick.harness) return;
  if (!act({ type: 'new_session', from, harness: state.pick.harness, account: state.pick.account })) return;
  state.before = new Set(state.sessions.map((session) => session.id));
  ui.newSheet.close();
  // A session that never appears must not keep the phone waiting to follow it.
  const asked = state.before;
  setTimeout(() => {
    if (state.before === asked) state.before = null;
  }, 20000);
});
ui.jump.addEventListener('click', () => toEnd(true));

/** Where `field-sizing` is not known, the field grows with its text by hand. */
const GROWS_ITSELF = CSS.supports('field-sizing', 'content');
function growComposer() {
  if (GROWS_ITSELF) return;
  ui.message.style.blockSize = 'auto';
  ui.message.style.blockSize = `${Math.min(ui.message.scrollHeight + 2, 144)}px`;
}
/** Send is offered once there is text or a file to send, and not while one is on its way. */
function drawSend() {
  ui.send.disabled = !mayWrite({ sending: state.sending, limit: state.controls?.limit, text: ui.message.value, files: state.attached.length });
  ui.send.setAttribute('aria-busy', String(state.sending));
  ui.attach.disabled = state.sending;
  drawLimitWait();
}

function drawAttachments() {
  ui.attachments.replaceChildren(
    ...state.attached.map((file, index) => {
      const item = make('li', 'attachment');
      const remove = button('icon-button', '');
      remove.setAttribute('aria-label', `Remove ${file.name}`);
      remove.append(icon('x'));
      remove.addEventListener('click', () => {
        state.attached.splice(index, 1);
        drawAttachments();
      });
      remove.toggleAttribute('disabled', state.sending);
      item.append(icon(file.type.startsWith('image/') ? 'image' : 'file'), make('span', 'name', file.name), remove);
      return item;
    }),
  );
  ui.attachments.hidden = state.attached.length === 0;
  drawSend();
}

ui.attach.addEventListener('click', () => ui.attachInput.click());
ui.attachInput.addEventListener('change', async () => {
  const files = Array.from(ui.attachInput.files ?? []);
  ui.attachInput.value = '';
  for (const file of files) {
    const prepared = await prepare(file);
    const refused = refusal(state.attached, prepared);
    if (refused) {
      toast(refused);
      break;
    }
    state.attached.push(prepared);
  }
  drawAttachments();
});

/** Under the relay's 100 frames a second, with room for what else the phone says. */
const PIECE_GAP = 25;
/** The socket's backlog at which the next piece waits. */
const BACKLOG = 512 * 1024;

/**
 * Sends one file in pieces, at a pace the relay takes.
 * @param {string} session
 * @param {import('./uploads.js').Attached} file
 * @returns {Promise<string>} its id
 */
async function upload(session, file) {
  const id = uploadId();
  const pieces = piecesOf(file.bytes);
  for (const [part, data] of pieces.entries()) {
    while ((state.socket?.bufferedAmount ?? 0) > BACKLOG) await new Promise((done) => setTimeout(done, PIECE_GAP));
    await send({ type: 'attach', session, upload: id, name: file.name, media_type: file.type, part, parts: pieces.length, data });
    await new Promise((done) => setTimeout(done, PIECE_GAP));
  }
  return id;
}

ui.message.addEventListener('input', () => {
  saveDraft();
  drawSend();
  growComposer();
  drawCommands();
});
// Moving the cursor out of the first word closes the menu, as on the desktop.
ui.message.addEventListener('keyup', drawCommands);
ui.message.addEventListener('click', drawCommands);

function saveDraft() {
  const watched = sessionOf(state.watching);
  if (watched) writeDraft(localStorage, lastingId(watched), draftOwner(watched), ui.message.value);
}

/**
 * The menu of the agent's commands over the composer, while the first word
 * of the message is a `/name` being typed: those that match it, best first.
 */
function drawCommands() {
  const typed = state.view === 'chat' ? typedCommand(ui.message.value, ui.message.selectionStart ?? 0) : undefined;
  const offered = state.watching ? (state.commands.get(state.watching) ?? []) : [];
  const matches = typed === undefined ? [] : matchCommands(offered, typed);
  ui.commands.hidden = matches.length === 0;
  ui.commands.replaceChildren(...matches.map(commandRow));
  if (matches.length > 0) ui.commands.scrollTop = 0;
}

/** A command in the menu: its name and what may follow it, then what it does. Tapping it completes it. */
function commandRow(/** @type {import('./state.js').Command} */ command) {
  const row = button('command', '');
  const head = make('span', 'head');
  head.append(make('span', 'name', `/${command.name}`));
  if (command.hint) head.append(make('span', 'hint', command.hint));
  row.append(head);
  if (command.description) row.append(make('span', 'meta', command.description));
  // The field keeps the focus, so the keyboard does not drop and the menu move from under the finger.
  row.addEventListener('pointerdown', (event) => event.preventDefault());
  row.addEventListener('click', () => {
    const done = completeCommand(ui.message.value, command.name);
    ui.message.value = done.text;
    ui.message.focus();
    ui.message.setSelectionRange(done.cursor, done.cursor);
    saveDraft();
    drawSend();
    growComposer();
    drawCommands();
  });
  return row;
}

/**
 * Answers a command the phone has a sheet for, as the desktop opens its
 * panel for it; `false` when `text` is no such command.
 * @param {string} text
 */
function runOnPhone(text) {
  const command = phoneCommand(text);
  if (!command || state.attached.length > 0) return false;
  if (command === 'model' && !state.controls?.models?.length) return false;
  ui.message.value = '';
  saveDraft();
  drawSend();
  growComposer();
  drawCommands();
  if (command === 'model') openControls('model');
  else openUsage(command === 'context');
  return true;
}
ui.composer.addEventListener('submit', (event) => {
  event.preventDefault();
  const text = ui.message.value.trim();
  if ((!text && state.attached.length === 0) || !state.watching || state.sending) return;
  if (runOnPhone(text)) return;
  if (state.controls?.limit) {
    toast(`${state.controls.limit}. Switch account or wait for the reset.`);
    return;
  }
  sendWritten(false);
});

/** How long Vortex may take to say that it got a message. */
const RECEIPT_WITHIN = 8000;

/**
 * Sends `message`, and says what became of it once Vortex told, or the way
 * to it was lost. A Vortex that tells nothing is taken to have got it.
 * @param {object} message
 * @param {string} what  tells the message from another one, for one sent again
 * @returns {Promise<'taken' | 'refused' | 'unknown'>}
 */
async function sendForReceipt(message, what) {
  if (!state.receipts) {
    await send(message);
    return 'taken';
  }
  const receipt = state.unsure?.what === what ? state.unsure.receipt : uploadId();
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let timer;
  /** @type {Promise<'taken' | 'refused' | 'unknown'>} */
  const told = new Promise((settle) => {
    state.unanswered = { receipt, settle };
    timer = setTimeout(() => {
      settle('unknown');
      // Open, and leading nowhere.
      reconnect();
    }, RECEIPT_WITHIN);
  });
  await send({ ...message, receipt });
  const came = await told;
  clearTimeout(timer);
  state.unanswered = null;
  state.unsure = came === 'unknown' ? { receipt, what } : null;
  return came;
}

/** Sends what is written with its files; one that `waits` goes to the agent once the usage limit opens. */
async function sendWritten(/** @type {boolean} */ waits) {
  const text = ui.message.value.trim();
  const watched = sessionOf(state.watching);
  if (!watched || state.sending) return;
  const [session, owner, draftOf] = [watched.id, lastingId(watched), draftOwner(watched)];
  if (!reachable()) {
    toast('Not connected to Vortex. Your message is kept; send it again once connected.');
    return;
  }
  state.sending = true;
  drawAttachments();
  try {
    /** @type {string[]} */
    const attachments = [];
    for (const file of state.attached) attachments.push(await upload(session, file));
    if (!reachable()) {
      toast('The connection dropped while sending. Your message is kept; send it again once connected.');
      return;
    }
    const what = JSON.stringify([owner, text, state.attached.map((file) => [file.name, file.bytes.length])]);
    const came = await sendForReceipt({ type: 'send', session, text, ...(attachments.length ? { attachments } : {}), ...(waits ? { waits } : {}) }, what);
    if (came === 'unknown') toast('Vortex has not said that it got your message, so it is kept here. Send it again once connected.');
    if (came !== 'taken') return;
    if (readDraft(localStorage, owner, draftOf).trim() === text) writeDraft(localStorage, owner, '', '');
    // The same chat still, though Vortex may have started again meanwhile.
    const now = sessionOf(state.watching);
    if (now?.id !== session && !(now && lastingId(now) === owner)) return;
    state.attached = [];
    if (ui.message.value.trim() === text) ui.message.value = '';
    saveDraft();
  } finally {
    state.sending = false;
    drawAttachments();
    growComposer();
    drawCommands();
  }
  toEnd(true);
}

ui.deny.addEventListener('click', () => {
  const note = ui.permissionNoteText.value.trim();
  sendAnswer({ type: 'answer', allow: false, ...(note && !ui.permissionNote.hidden ? { note } : {}) });
});
ui.allow.addEventListener('click', () => {
  if (ui.permissionConfirm.hidden) confirmAllow(true);
  else sendAnswer({ type: 'answer', allow: true });
});
ui.allowSession.addEventListener('click', () => sendAnswer({ type: 'answer', allow: true, lasting: true }));

for (const sheet of SHEETS) {
  lightDismiss(sheet);
  dragToClose(sheet);
  // A sheet closed from anywhere may leave a question waiting as the banner.
  sheet.addEventListener('close', show);
}
// `command`/`commandfor` is not in every browser, so a close control closes by script.
for (const control of Array.from(document.querySelectorAll('[data-close]'))) {
  control.addEventListener('click', () => {
    const sheet = document.getElementById(control.getAttribute('data-close') ?? '');
    if (sheet instanceof HTMLDialogElement) sheet.close();
  });
}

/** The shell's height follows the visual viewport, which shrinks for the on-screen keyboard. */
function fitViewport() {
  const viewport = window.visualViewport;
  // Pinch-zoomed, the visual viewport is smaller for a reason that is not the keyboard.
  if (!viewport || Math.abs(viewport.scale - 1) > 0.01) return;
  document.documentElement.style.setProperty('--vh', `${viewport.height}px`);
}
window.visualViewport?.addEventListener('resize', fitViewport);
fitViewport();

for (const radio of Array.from(document.querySelectorAll('input[name="scheme"]'))) {
  if (!(radio instanceof HTMLInputElement)) continue;
  radio.checked = radio.value === readScheme(localStorage.getItem(SCHEME_KEY));
  radio.addEventListener('change', () => setScheme(readScheme(radio.value)));
}

ui.unpair.addEventListener('click', () => {
  if (!confirm('Unpair this phone? Pair it again from Vortex to reconnect.')) return;
  if (state.pairing) notify.unsubscribe(state.pairing.room);
  localStorage.removeItem(STORAGE);
  forgetDrafts(localStorage);
  state.pairing = null;
  forgetSessions();
  drawHome();
  drawChips();
  show();
});

/** What this phone knew of Vortex's sessions, and the connection that told it. */
function forgetSessions() {
  clearTimeout(state.retryTimer);
  clearTimeout(state.heartbeatTimer);
  state.socket?.close();
  state.socket = null;
  state.heard = false;
  state.lost = false;
  state.away = false;
  state.receipts = false;
  state.unanswered?.settle('unknown');
  state.unsure = null;
  drawReconnect();
  state.sessions = [];
  state.projects = [];
  state.agents.clear();
  gitPage.clear();
  state.sessionsKnown = false;
  state.entries.clear();
  state.knownControls.clear();
  state.knownMeters.clear();
  keeps.clear();
  reachedStart.clear();
  stopAskingEarlier();
  state.watching = null;
  state.controls = null;
  state.meters = [];
  state.asking = null;
  state.asks.clear();
  state.chosen = {};
  state.view = 'home';
}

ui.factApp.textContent = `Protocol ${PROTOCOL}`;

/** A new version waits until the user chooses, so a session is not cut off. */
async function watchForUpdates() {
  if (!('serviceWorker' in navigator)) return;
  // The first worker takes the page without a reload; only a newer one, which the person chose, does.
  const updating = navigator.serviceWorker.controller !== null;
  const registration = await navigator.serviceWorker.register('/sw.js');
  /** @param {ServiceWorker | null} worker */
  const offer = (worker) => {
    if (!worker || !navigator.serviceWorker.controller) return;
    ui.update.hidden = false;
    ui.update.addEventListener('click', () => worker.postMessage('skip-waiting'), { once: true });
  };
  offer(registration.waiting);
  registration.addEventListener('updatefound', () => {
    const worker = registration.installing;
    worker?.addEventListener('statechange', () => {
      if (worker.state === 'installed') offer(worker);
    });
  });
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    if (updating) location.reload();
  });
}

start();
watchForUpdates();

/**
 * Fetches the sessions again, as a browser's pull to refresh does: the
 * connection is made anew, and Vortex tells a phone that joins everything.
 */
function refreshSessions() {
  if (state.refreshing || !state.pairing) return;
  state.refreshing = true;
  ui.refresh.setAttribute('aria-busy', 'true');
  const before = state.sessionsSeq;
  reconnect();
  const started = Date.now();
  const wait = setInterval(() => {
    const done = state.sessionsSeq > before;
    if (!done && Date.now() - started < REFRESH_FOR) return;
    clearInterval(wait);
    state.refreshing = false;
    ui.refresh.removeAttribute('aria-busy');
    ui.pull.textContent = done ? '' : 'Could not refresh';
    settlePull(done ? 0 : 56);
    if (!done) setTimeout(() => settlePull(0), 1500);
  }, 100);
}

/** Puts the page back, or holds it down by `offset` px. */
function settlePull(/** @type {number} */ offset) {
  ui.scroll.removeAttribute('data-pulling');
  ui.scroll.style.translate = offset ? `0 ${offset}px` : '';
}

/** Pulling the sessions down from their top refreshes them (the listeners are on home, not on the scroller the chat shares, so the chat's scrolling never waits on them): the shell never scrolls the page, so the browser's own gesture is not there. */
function pullToRefresh() {
  /** @type {number | null} */
  let from = null;
  let armed = false;
  const onHome = () => !ui.home.hidden && !WIDE.matches && !openSheetId() && ui.scroll.scrollTop <= 0;
  ui.home.addEventListener('touchstart', (event) => {
    from = event.touches.length === 1 && onHome() && !state.refreshing ? (event.touches[0]?.clientY ?? null) : null;
    armed = false;
  }, { passive: true });
  ui.home.addEventListener('touchmove', (event) => {
    if (from === null) return;
    const travel = (event.touches[0]?.clientY ?? from) - from;
    if (travel <= 0 || ui.scroll.scrollTop > 0) {
      if (ui.scroll.hasAttribute('data-pulling')) settlePull(0);
      return;
    }
    // Only while pulling is the page held, or it would scroll under the finger.
    if (event.cancelable) event.preventDefault();
    const pull = pulled(travel);
    armed = pull.armed;
    ui.scroll.setAttribute('data-pulling', '');
    ui.scroll.style.translate = `0 ${pull.offset}px`;
    ui.pull.textContent = armed ? 'Release to refresh' : 'Pull to refresh';
  }, { passive: false });
  const release = () => {
    const go = from !== null && armed;
    from = null;
    armed = false;
    if (!go) {
      settlePull(0);
      return;
    }
    ui.pull.textContent = 'Refreshing';
    settlePull(56);
    refreshSessions();
  };
  ui.home.addEventListener('touchend', release);
  ui.home.addEventListener('touchcancel', release);
}
pullToRefresh();
ui.refresh.addEventListener('click', refreshSessions);
