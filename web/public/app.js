// The phone app: pairs from the link in the QR code, then follows Vortex's
// sessions through the relay, in Vortex's own colors. Everything the relay
// carries is encrypted.

import { Channel, fromBase64Url } from './channel.js';
import { PROTOCOL, describe, mergeEntries, parseFragment } from './state.js';
import { applyVars, keepVars, readScheme, setScheme, SCHEME_KEY, themeVars } from './theme.js';
import { logItem, sessionCard } from './views.js';

/** @typedef {import('./state.js').Session} Session */
/** @typedef {import('./state.js').Entry} Entry */
/** @typedef {import('./state.js').Permission} Permission */

const STORAGE = 'vortex-remote-pairing';
const RETRY_FIRST = 1000;
const RETRY_LAST = 30000;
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
  back: find('back', HTMLButtonElement),
  openSessions: find('open-sessions', HTMLButtonElement),
  openSettings: find('open-settings', HTMLButtonElement),
  pair: find('pair', HTMLElement),
  home: find('home', HTMLElement),
  noSessions: find('no-sessions', HTMLElement),
  sessionList: find('session-list', HTMLElement),
  chat: find('chat', HTMLElement),
  banner: find('ask-banner', HTMLButtonElement),
  log: find('log', HTMLElement),
  composer: find('composer', HTMLFormElement),
  message: find('message', HTMLTextAreaElement),
  sessionsSheet: find('sessions-sheet', HTMLDialogElement),
  sheetSessions: find('sheet-sessions', HTMLElement),
  detailSheet: find('detail-sheet', HTMLDialogElement),
  detailTitle: find('detail-title', HTMLElement),
  detailBody: find('detail-body', HTMLElement),
  permissionSheet: find('permission-sheet', HTMLDialogElement),
  permissionTitle: find('permission-title', HTMLElement),
  permissionSession: find('permission-session', HTMLElement),
  permissionDetail: find('permission-detail', HTMLElement),
  permissionConfirm: find('permission-confirm', HTMLElement),
  allow: find('allow', HTMLButtonElement),
  deny: find('deny', HTMLButtonElement),
  settingsSheet: find('settings-sheet', HTMLDialogElement),
  themeNote: find('theme-note', HTMLElement),
  factConnection: find('fact-connection', HTMLElement),
  factVortex: find('fact-vortex', HTMLElement),
  factApp: find('fact-app', HTMLElement),
  update: find('update', HTMLButtonElement),
  unpair: find('unpair', HTMLButtonElement),
};

const state = {
  /** @type {Session[]} */ sessions: [],
  /** @type {Map<string, Entry[]>} */ entries: new Map(),
  /** @type {string | null} */ watching: null,
  /** @type {Permission | null} */ asking: null,
  /** @type {WebSocket | null} */ socket: null,
  /** @type {Channel | null} */ channel: null,
  /** @type {{ room: string, key: string } | null} */ pairing: null,
  retry: RETRY_FIRST,
};

/** @param {string} text @param {'' | 'online'} [kind] */
function say(text, kind = '') {
  ui.status.textContent = text;
  ui.status.className = `chip ${kind}`.trim();
  ui.factConnection.textContent = text;
}

/** @param {string | null} id */
function sessionOf(id) {
  return state.sessions.find((session) => session.id === id);
}

function show() {
  const paired = state.pairing !== null;
  const session = sessionOf(state.watching);
  const chatting = paired && session !== undefined;
  ui.pair.hidden = paired;
  ui.home.hidden = !paired || chatting;
  ui.chat.hidden = !chatting;
  ui.composer.hidden = !chatting;
  ui.back.hidden = !chatting;
  ui.openSessions.hidden = !paired;
  ui.title.textContent = session ? session.title || 'New session' : 'Vortex';
  ui.subtitle.hidden = !session;
  ui.subtitle.textContent = session ? describe(session) : '';
  ui.unpair.hidden = !paired;
  ui.banner.hidden = !(chatting && state.asking?.session === state.watching);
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

function drawSessions() {
  ui.noSessions.hidden = state.sessions.length > 0;
  const card = (/** @type {Session} */ session) =>
    sessionCard(session, session.id === state.watching, (id) => {
      ui.sessionsSheet.close();
      watch(id);
    });
  ui.sessionList.replaceChildren(...state.sessions.map(card));
  ui.sheetSessions.replaceChildren(...state.sessions.map(card));
}

function drawLog() {
  const entries = (state.watching && state.entries.get(state.watching)) || [];
  const page = document.scrollingElement ?? document.body;
  const stuck = page.scrollHeight - page.scrollTop - page.clientHeight < 120;
  ui.log.replaceChildren(...entries.map((entry) => logItem(entry, showDetail)));
  if (stuck) window.scrollTo({ top: page.scrollHeight });
}

/** @param {Entry} entry */
function showDetail(entry) {
  ui.detailTitle.textContent = entry.text;
  ui.detailBody.textContent = entry.detail || 'Nothing more to show.';
  ui.detailSheet.showModal();
}

/** @param {string} id */
function watch(id) {
  state.watching = id;
  send({ type: 'watch', session: id });
  show();
  drawSessions();
  drawLog();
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
      ui.factVortex.textContent = `${message.vortex}, protocol ${message.protocol}`;
      break;
    case 'theme':
      takeTheme(message);
      break;
    case 'sessions':
      state.sessions = message.sessions;
      if (state.watching && !sessionOf(state.watching)) state.watching = null;
      closeStaleAsk();
      drawSessions();
      show();
      break;
    case 'entries': {
      const current = state.entries.get(message.session) ?? [];
      state.entries.set(message.session, mergeEntries(current, message.entries, message.replace));
      if (message.session === state.watching) drawLog();
      break;
    }
    case 'permission':
      ask(message);
      break;
    default:
      // A kind of message this app does not know is for a newer one.
      break;
  }
}

/** @param {Extract<import('./state.js').ToPhone, { type: 'theme' }>} message */
function takeTheme(message) {
  const vars = themeVars(message);
  if (!vars) return;
  applyVars(document.documentElement.style, vars);
  keepVars(vars);
  ui.themeNote.textContent = `Colors from your Vortex theme (${String(message.name).slice(0, 40)}).`;
}

/** Answered on the desktop, or by another phone: the question is gone. */
function closeStaleAsk() {
  if (state.asking && sessionOf(state.asking.session)?.status !== 'asking') {
    state.asking = null;
    ui.permissionSheet.close();
  }
}

/** @param {Permission} permission */
function ask(permission) {
  state.asking = permission;
  ui.permissionTitle.textContent = permission.title;
  const session = sessionOf(permission.session);
  const where = session ? `${session.title || 'New session'} · ${describe(session)}` : '';
  ui.permissionSession.textContent = where;
  ui.permissionDetail.textContent = permission.detail || 'No more detail.';
  ui.permissionConfirm.hidden = true;
  ui.allow.textContent = 'Allow…';
  if (!ui.permissionSheet.open) ui.permissionSheet.showModal();
  show();
}

/** @param {boolean} allow */
function answer(allow) {
  const asking = state.asking;
  state.asking = null;
  ui.permissionSheet.close();
  if (asking) send({ type: 'answer', session: asking.session, request: asking.request, allow });
  show();
}

function connect() {
  const { pairing } = state;
  if (!pairing) return;
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const socket = new WebSocket(`${scheme}://${location.host}/room/${pairing.room}?role=phone`);
  socket.binaryType = 'arraybuffer';
  state.socket = socket;
  socket.addEventListener('open', () => {
    state.retry = RETRY_FIRST;
    say('Waiting for Vortex…');
    if (state.watching) send({ type: 'watch', session: state.watching });
  });
  socket.addEventListener('message', async (event) => {
    if (!(event.data instanceof ArrayBuffer) || !state.channel) return;
    try {
      const plain = await state.channel.open(new Uint8Array(event.data));
      say('Connected', 'online');
      receive(JSON.parse(decoder.decode(plain)));
    } catch {
      // A frame that is not Vortex's is dropped; the connection stays.
    }
  });
  socket.addEventListener('close', () => {
    if (state.socket !== socket || !state.pairing) return;
    say('Offline. Retrying…');
    setTimeout(connect, state.retry);
    state.retry = Math.min(state.retry * 2, RETRY_LAST);
  });
}

async function start() {
  const link = parseFragment(location.hash);
  if (link) {
    localStorage.setItem(STORAGE, JSON.stringify(link));
    history.replaceState(null, '', location.pathname);
  }
  state.pairing = readPairing();
  show();
  if (!state.pairing) {
    say('Not paired');
    return;
  }
  state.channel = await Channel.create(fromBase64Url(state.pairing.key), 'phone');
  connect();
}

function readPairing() {
  try {
    const kept = JSON.parse(localStorage.getItem(STORAGE) ?? 'null');
    return parseFragment(`#v=1&room=${kept?.room}&key=${kept?.key}`);
  } catch {
    return null;
  }
}

ui.back.addEventListener('click', () => {
  state.watching = null;
  show();
});
ui.openSessions.addEventListener('click', () => ui.sessionsSheet.showModal());
ui.openSettings.addEventListener('click', () => ui.settingsSheet.showModal());
ui.banner.addEventListener('click', () => {
  if (state.asking) ui.permissionSheet.showModal();
});

ui.composer.addEventListener('submit', (event) => {
  event.preventDefault();
  const text = ui.message.value.trim();
  if (!text || !state.watching) return;
  send({ type: 'send', session: state.watching, text });
  ui.message.value = '';
});

ui.deny.addEventListener('click', () => answer(false));
ui.allow.addEventListener('click', () => {
  if (ui.permissionConfirm.hidden) {
    ui.permissionConfirm.hidden = false;
    ui.allow.textContent = 'Yes, allow';
  } else {
    answer(true);
  }
});

for (const sheet of [ui.sessionsSheet, ui.detailSheet, ui.permissionSheet, ui.settingsSheet]) {
  lightDismiss(sheet);
}

for (const radio of Array.from(document.querySelectorAll('input[name="scheme"]'))) {
  if (!(radio instanceof HTMLInputElement)) continue;
  radio.checked = radio.value === readScheme(localStorage.getItem(SCHEME_KEY));
  radio.addEventListener('change', () => setScheme(readScheme(radio.value)));
}

ui.unpair.addEventListener('click', () => {
  if (!confirm('Unpair this phone? Pair it again from Vortex to reconnect.')) return;
  localStorage.removeItem(STORAGE);
  state.pairing = null;
  state.socket?.close();
  state.socket = null;
  state.sessions = [];
  state.entries.clear();
  state.watching = null;
  ui.settingsSheet.close();
  drawSessions();
  show();
  say('Not paired');
});

ui.factApp.textContent = `Protocol ${PROTOCOL}`;

/** A new version waits until the user chooses, so a session is not cut off. */
async function watchForUpdates() {
  if (!('serviceWorker' in navigator)) return;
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
  navigator.serviceWorker.addEventListener('controllerchange', () => location.reload());
}

start();
watchForUpdates();
