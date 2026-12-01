// The phone app: pairs from the link in the QR code, then follows Vortex's
// sessions through the relay, in Vortex's own colors. Everything the relay
// carries is encrypted.

import { Channel, fromBase64Url } from './channel.js';
import {
  PROTOCOL,
  answerOf,
  describe,
  mayInterrupt,
  mergeEntries,
  newSessionIn,
  parseFragment,
  pickSession,
  shown,
} from './state.js';
import { applyVars, keepVars, readScheme, setScheme, SCHEME_KEY, themeVars } from './theme.js';
import { Log, choiceGroup, chip, icon, make, sessionCard } from './views.js';

/** @typedef {import('./state.js').Session} Session */
/** @typedef {import('./state.js').Entry} Entry */
/** @typedef {import('./state.js').Permission} Permission */
/** @typedef {import('./state.js').Controls} Controls */
/** @typedef {import('./state.js').Choice} Choice */

const STORAGE = 'vortex-remote-pairing';
const RETRY_FIRST = 1000;
const RETRY_LAST = 30000;
/** Within this many pixels of the end counts as following it. */
const NEAR_END = 120;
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
  statusText: find('status-text', HTMLElement),
  openSessions: find('open-sessions', HTMLButtonElement),
  openSettings: find('open-settings', HTMLButtonElement),
  pair: find('pair', HTMLElement),
  empty: find('empty', HTMLElement),
  chat: find('chat', HTMLElement),
  banner: find('ask-banner', HTMLButtonElement),
  bannerText: find('ask-banner-text', HTMLElement),
  log: find('log', HTMLElement),
  jump: find('jump', HTMLButtonElement),
  scroll: find('scroll', HTMLElement),
  dock: find('dock', HTMLElement),
  chips: find('chips', HTMLElement),
  toast: find('toast', HTMLElement),
  composer: find('composer', HTMLFormElement),
  message: find('message', HTMLTextAreaElement),
  send: find('send', HTMLButtonElement),
  sessionsSheet: find('sessions-sheet', HTMLDialogElement),
  sheetSessions: find('sheet-sessions', HTMLElement),
  newSession: find('new-session', HTMLButtonElement),
  detailSheet: find('detail-sheet', HTMLDialogElement),
  detailTitle: find('detail-title', HTMLElement),
  detailStatus: find('detail-status', HTMLElement),
  detailBody: find('detail-body', HTMLElement),
  permissionSheet: find('permission-sheet', HTMLDialogElement),
  permissionTitle: find('permission-title', HTMLElement),
  permissionSession: find('permission-session', HTMLElement),
  permissionDetail: find('permission-detail', HTMLElement),
  permissionConfirm: find('permission-confirm', HTMLElement),
  allow: find('allow', HTMLButtonElement),
  deny: find('deny', HTMLButtonElement),
  questionsSheet: find('questions-sheet', HTMLDialogElement),
  questionsSession: find('questions-session', HTMLElement),
  questionsForm: find('questions-form', HTMLFormElement),
  sendAnswers: find('send-answers', HTMLButtonElement),
  controlsSheet: find('controls-sheet', HTMLDialogElement),
  controlsBody: find('controls-body', HTMLElement),
  newSheet: find('new-sheet', HTMLDialogElement),
  newBody: find('new-body', HTMLElement),
  startSession: find('start-session', HTMLButtonElement),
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
  /** @type {string | null} */ drawn: null,
  /** @type {Permission | null} */ asking: null,
  /** @type {Controls | null} */ controls: null,
  /** What the phone chose that Vortex has not confirmed in its next `controls`. */
  /** @type {import('./state.js').Chosen} */ chosen: {},
  /** The sessions there were when a new one was asked for, until it appears. */
  /** @type {Set<string> | null} */ before: null,
  /** @type {{ harness: string, account: string }} */ pick: { harness: '', account: '' },
  /** @type {WebSocket | null} */ socket: null,
  /** @type {Channel | null} */ channel: null,
  /** @type {{ room: string, key: string } | null} */ pairing: null,
  retry: RETRY_FIRST,
};

const log = new Log(ui.log, showDetail);

/** @param {string} text @param {'' | 'online'} [kind] */
function say(text, kind = '') {
  ui.statusText.textContent = text;
  ui.status.className = `state ${kind}`.trim();
  ui.factConnection.textContent = text;
}

/** @param {string | null} id */
function sessionOf(id) {
  return state.sessions.find((session) => session.id === id);
}

const SHEETS = [
  ui.sessionsSheet,
  ui.detailSheet,
  ui.permissionSheet,
  ui.questionsSheet,
  ui.controlsSheet,
  ui.newSheet,
  ui.settingsSheet,
];

/** The sheet that is open, if any: there is never more than one. */
function openSheetId() {
  return SHEETS.find((sheet) => sheet.open)?.id ?? null;
}

/** @param {HTMLDialogElement} sheet */
function openSheet(sheet) {
  for (const other of SHEETS) if (other !== sheet && other.open) other.close();
  if (!sheet.open) sheet.showModal();
}

function askSheet() {
  return state.asking?.questions?.length ? ui.questionsSheet : ui.permissionSheet;
}

function show() {
  const paired = state.pairing !== null;
  const session = sessionOf(state.watching);
  const chatting = paired && session !== undefined;
  ui.pair.hidden = paired;
  ui.empty.hidden = !paired || chatting;
  ui.chat.hidden = !chatting;
  ui.dock.hidden = !chatting;
  ui.openSessions.disabled = !chatting;
  ui.title.textContent = session ? session.title || 'New session' : 'Vortex';
  ui.subtitle.hidden = !session;
  ui.subtitle.textContent = session ? describe(session) : '';
  ui.unpair.hidden = !paired;
  ui.newSession.hidden = !state.controls?.harnesses?.length;
  const waiting = state.asking !== null && !askSheet().open;
  ui.banner.hidden = !(chatting && waiting);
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

function drawSessions() {
  ui.sheetSessions.replaceChildren(
    ...state.sessions.map((session) =>
      sessionCard(session, session.id === state.watching, (id) => {
        ui.sessionsSheet.close();
        if (id !== state.watching) watch(id);
      }),
    ),
  );
}

function nearEnd() {
  const { scrollHeight, scrollTop, clientHeight } = ui.scroll;
  return scrollHeight - scrollTop - clientHeight < NEAR_END;
}

function toEnd() {
  ui.scroll.scrollTop = ui.scroll.scrollHeight;
  ui.jump.hidden = true;
}

function drawLog() {
  if (state.drawn !== state.watching) {
    log.clear();
    state.drawn = state.watching;
  }
  const entries = (state.watching && state.entries.get(state.watching)) || [];
  const following = nearEnd();
  const before = log.rows.size;
  log.update(entries);
  if (following || before === 0) toEnd();
  else if (log.rows.size > before) ui.jump.hidden = false;
}

/** @param {Entry} entry */
function showDetail(entry) {
  ui.detailTitle.textContent = entry.text;
  const how = { pending: 'Running', ok: 'Done', error: 'Failed' }[entry.status ?? 'ok'];
  ui.detailStatus.textContent = how ?? '';
  ui.detailBody.textContent = entry.detail || 'Nothing more to show.';
  openSheet(ui.detailSheet);
}

/** @param {string | null} id */
function watch(id) {
  state.watching = id;
  state.controls = null;
  state.chosen = {};
  if (id) send({ type: 'watch', session: id });
  show();
  drawSessions();
  drawChips();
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
      // Vortex starts afresh for a phone that joins: it must be told what is watched.
      if (state.watching) send({ type: 'watch', session: state.watching });
      break;
    case 'theme':
      takeTheme(message);
      break;
    case 'sessions':
      state.sessions = message.sessions;
      closeStaleAsk();
      follow();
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
    case 'controls':
      if (message.session !== state.watching) break;
      state.controls = message;
      state.chosen = {};
      settled();
      break;
    case 'refused':
      state.chosen = {};
      state.before = null;
      toast(message.text);
      settled();
      break;
    default:
      // A kind of message this app does not know is for a newer one.
      break;
  }
}

/** Shows the session a new one was asked for, else keeps or picks one. */
function follow() {
  const fresh = state.before && newSessionIn(state.before, state.sessions);
  if (fresh) state.before = null;
  const next = fresh || pickSession(state.sessions, state.watching);
  if (next !== state.watching) {
    watch(next);
    return;
  }
  drawSessions();
  show();
}

/** What the controls show changed: Vortex confirmed it, or refused it. */
function settled() {
  drawChips();
  if (ui.controlsSheet.open) drawControls();
  show();
}

let toastTimer = 0;
/** @param {string} text */
function toast(text) {
  ui.toast.textContent = text;
  ui.toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    ui.toast.hidden = true;
  }, Math.min(9000, 3000 * Math.ceil(text.length / 40)));
}

/** @param {Extract<import('./state.js').ToPhone, { type: 'theme' }>} message */
function takeTheme(message) {
  const vars = themeVars(message);
  if (!vars) return;
  applyVars(document.documentElement.style, vars);
  keepVars(vars);
  ui.themeNote.textContent = 'Colors from your Vortex theme.';
}

/** Answered on the desktop, or by another phone: the question is gone. */
function closeStaleAsk() {
  if (state.asking && sessionOf(state.asking.session)?.status !== 'asking') {
    askSheet().close();
    state.asking = null;
  }
}

/** @param {Permission} permission */
function ask(permission) {
  state.asking = permission;
  const session = sessionOf(permission.session);
  const where = session ? `${session.title || 'New session'} · ${describe(session)}` : '';
  if (permission.questions?.length) {
    ui.questionsSession.textContent = where;
    drawQuestions(permission);
  } else {
    ui.permissionTitle.textContent = permission.title;
    ui.permissionSession.textContent = where;
    ui.permissionDetail.textContent = permission.detail || 'No more detail.';
    ui.permissionConfirm.hidden = true;
    ui.allow.textContent = 'Allow…';
  }
  // A sheet that is open is not taken from the person; the banner says it waits.
  if (mayInterrupt(openSheetId())) openSheet(askSheet());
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
    send({ type: 'answer_questions', session: permission.session, request: permission.request, answers: answers() });
    state.asking = null;
    ui.questionsSheet.close();
    show();
  };
  refresh();
}

/** The row above the composer: what the session is set to, and Stop. */
function drawChips() {
  const controls = state.controls;
  if (!controls || controls.session !== state.watching) {
    ui.chips.hidden = true;
    ui.chips.replaceChildren();
    return;
  }
  const now = shown(controls, state.chosen);
  /** @param {Choice[] | undefined} list @param {string} id */
  const nameOf = (list, id) => list?.find((one) => one.id === id)?.name ?? id;
  const model = controls.models?.find((one) => one.id === now.model);
  const chips = [];
  if (controls.models?.length) {
    const effort = model?.efforts?.length ? nameOf(model.efforts, now.effort) : '';
    chips.push(chip([model?.name ?? now.model, effort].filter(Boolean).join(' · '), openControls));
  }
  if (controls.modes?.length) chips.push(chip(nameOf(controls.modes, now.mode), openControls));
  if (controls.accounts?.length && now.account) chips.push(chip(nameOf(controls.accounts, now.account), openControls));
  const waiting = Object.keys(state.chosen).length > 0;
  for (const one of chips) one.setAttribute('aria-busy', String(waiting));
  if (controls.running) {
    const stop = chip('Stop', stopTurn);
    stop.classList.add('stop');
    stop.setAttribute('aria-label', 'Stop the running turn');
    stop.prepend(icon('square'));
    chips.push(stop);
  }
  ui.chips.replaceChildren(...chips);
  ui.chips.hidden = chips.length === 0;
}

function stopTurn() {
  if (state.watching) send({ type: 'stop', session: state.watching });
}

function openControls() {
  drawControls();
  openSheet(ui.controlsSheet);
}

/** The groups of the controls sheet, for what Vortex offered. */
function drawControls() {
  const controls = state.controls;
  if (!controls) return;
  const now = shown(controls, state.chosen);
  /** @param {string} legend @param {Choice[] | undefined} choices @param {'model' | 'effort' | 'mode' | 'account'} kind */
  const group = (legend, choices, kind) =>
    choices?.length
      ? [choiceGroup(legend, choices, { name: kind, selected: new Set([now[kind]]), pick: (id, on) => on && choose(kind, id) })]
      : [];
  const efforts = controls.models?.find((one) => one.id === now.model)?.efforts;
  ui.controlsBody.replaceChildren(
    ...group('Model', controls.models, 'model'),
    ...group('Effort', efforts, 'effort'),
    ...group('Permission mode', controls.modes, 'mode'),
    ...group('Account', controls.accounts, 'account'),
  );
  if (controls.running && controls.accounts?.length) {
    ui.controlsBody.append(make('p', 'caption', 'The account can change once the running turn has ended.'));
  }
}

/** @param {'model' | 'effort' | 'mode' | 'account'} kind @param {string} id */
function choose(kind, id) {
  const session = state.watching;
  if (!session) return;
  state.chosen = { ...state.chosen, [kind]: id };
  switch (kind) {
    case 'model': send({ type: 'set_model', session, model: id }); break;
    case 'effort': send({ type: 'set_effort', session, effort: id }); break;
    case 'mode': send({ type: 'set_mode', session, mode: id }); break;
    case 'account': send({ type: 'set_account', session, account: id }); break;
  }
  drawChips();
}

/** The harness, then its accounts, for a session started from the one watched. */
function drawNew() {
  const harnesses = state.controls?.harnesses ?? [];
  if (!harnesses.some((one) => one.id === state.pick.harness)) {
    state.pick = { harness: state.controls?.harness || harnesses[0]?.id || '', account: '' };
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
    choiceGroup('Account', [{ id: '', name: 'Default account' }, ...accounts], {
      name: 'new-account',
      selected: new Set([state.pick.account]),
      pick: (id, on) => {
        if (on) state.pick.account = id;
      },
    }),
  );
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
    say('Waiting for Vortex');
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
    say('Offline, retrying');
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

ui.openSessions.addEventListener('click', () => {
  drawSessions();
  openSheet(ui.sessionsSheet);
});
ui.openSettings.addEventListener('click', () => openSheet(ui.settingsSheet));
ui.banner.addEventListener('click', () => openSheet(askSheet()));
ui.newSession.addEventListener('click', () => {
  drawNew();
  openSheet(ui.newSheet);
});
ui.startSession.addEventListener('click', () => {
  const from = state.watching;
  if (!from || !state.pick.harness) return;
  state.before = new Set(state.sessions.map((session) => session.id));
  send({ type: 'new_session', from, harness: state.pick.harness, account: state.pick.account });
  ui.newSheet.close();
  // A session that never appears must not keep the phone waiting to follow it.
  const asked = state.before;
  setTimeout(() => {
    if (state.before === asked) state.before = null;
  }, 20000);
});
ui.jump.addEventListener('click', toEnd);
ui.scroll.addEventListener('scroll', () => {
  if (nearEnd()) ui.jump.hidden = true;
}, { passive: true });

/** Where `field-sizing` is not known, the field grows with its text by hand. */
const GROWS_ITSELF = CSS.supports('field-sizing', 'content');
function growComposer() {
  if (GROWS_ITSELF) return;
  ui.message.style.blockSize = 'auto';
  ui.message.style.blockSize = `${Math.min(ui.message.scrollHeight + 2, 144)}px`;
}
ui.message.addEventListener('input', () => {
  ui.send.disabled = ui.message.value.trim() === '';
  growComposer();
});
ui.composer.addEventListener('submit', (event) => {
  event.preventDefault();
  const text = ui.message.value.trim();
  if (!text || !state.watching) return;
  send({ type: 'send', session: state.watching, text });
  ui.message.value = '';
  ui.send.disabled = true;
  growComposer();
  toEnd();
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

for (const sheet of SHEETS) {
  lightDismiss(sheet);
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
  localStorage.removeItem(STORAGE);
  state.pairing = null;
  state.socket?.close();
  state.socket = null;
  state.sessions = [];
  state.entries.clear();
  state.watching = null;
  state.controls = null;
  state.asking = null;
  state.chosen = {};
  ui.settingsSheet.close();
  drawSessions();
  drawChips();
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
